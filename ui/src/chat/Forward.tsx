// "Encaminhar mensagem para": aberto pelo menu da mensagem, pelo ícone ao lado da bolha e pela
// barra de seleção. Como no WhatsApp: busca por nome ou número, "Conversas recentes" com caixas
// de marcar (até 5), a própria conta como "Mensagens para mim" e os participantes na legenda
// dos grupos; a barra de baixo lista os escolhidos e envia.
import { useEffect, useMemo, useRef, useState } from "react";
import { create } from "zustand";
import { toast } from "sonner";
import { IconAddContact, IconCheck, IconClose, IconSearch, IconSend } from "@/icons";
import { normalizeText } from "@/lib/format";
import { errorMessage } from "@/lib/ipc";
import type { Chat, Contact, Jid, Message } from "@/lib/types";
import { useProfile } from "@/stores/profile";
import { backend } from "./backend";
import { phoneFromJid } from "./labels";
import { bareJid, stopSelecting, useChatStore } from "./store";
import { Avatar, IconButton, Modal, Spinner } from "@/components";
import { cx } from "./ui";

/** Limite do WhatsApp por encaminhamento. */
const MAX_CHATS = 5;

const useForward = create<{ messages: Message[] | null }>(() => ({ messages: null }));

export function openForward(messages: Message[]) {
  if (messages.length) useForward.setState({ messages });
}

const close = () => useForward.setState({ messages: null });

/** Pode ir para outra conversa: já enviada/recebida e com conteúdo. */
export function canForward(m: Message): boolean {
  const t = m.content.type;
  return t !== "revoked" && t !== "system" && t !== "unsupported" && m.status !== "pending" && m.status !== "failed";
}

/** Participantes por grupo: uma consulta por sessão (o servidor manda todos de uma vez). */
let membersCache: Promise<Map<Jid, string[]>> | null = null;
function groupMembers(): Promise<Map<Jid, string[]>> {
  membersCache ??= backend.api
    .listGroupMembers()
    .then((list) => new Map(list.map((g) => [g.chat, g.names])))
    .catch(() => {
      membersCache = null;
      return new Map();
    });
  return membersCache;
}

interface Target {
  jid: Jid;
  name: string;
  subtitle: string | null;
  avatarUrl: string | null;
  kind: Chat["kind"];
}

export function ForwardDialog() {
  const messages = useForward((s) => s.messages);
  return <Modal open={!!messages} onClose={close} bare width={460} height={640}>{messages && <ForwardBody messages={messages} />}</Modal>;
}

function ForwardBody({ messages }: { messages: Message[] }) {
  const ownJid = useChatStore((s) => s.ownJid);
  const profile = useProfile((s) => s.profile);
  const [chats, setChats] = useState<Chat[] | null>(null);
  const [contacts, setContacts] = useState<Contact[]>([]);
  const [members, setMembers] = useState<Map<Jid, string[]>>(new Map());
  const [showContacts, setShowContacts] = useState(false);
  const [q, setQ] = useState("");
  const [to, setTo] = useState<Target[]>([]);
  const [busy, setBusy] = useState(false);
  const search = useRef<HTMLInputElement>(null);

  useEffect(() => {
    let alive = true;
    backend.api
      .listChats()
      .then((l) => alive && setChats(l ?? []))
      .catch(() => alive && setChats([]));
    backend.api
      .listContacts()
      .then((l) => alive && setContacts(l ?? []))
      .catch(() => undefined);
    void groupMembers().then((m) => alive && setMembers(m));
    return () => {
      alive = false;
    };
  }, []);

  const me = ownJid ? bareJid(ownJid) : profile?.jid ? bareJid(profile.jid) : null;
  const pushName = profile?.pushName?.trim();
  const selfName = pushName ? `${pushName} (você)` : "Você";

  const { recent, others } = useMemo(() => {
    const toTarget = (c: Chat): Target => {
      if (c.jid === me) return { jid: c.jid, name: selfName, subtitle: "Mensagens para mim", avatarUrl: profile?.avatarUrl ?? c.avatarUrl, kind: c.kind };
      const names = c.kind === "group" ? members.get(c.jid) : undefined;
      return { jid: c.jid, name: c.displayName, subtitle: names?.length ? [...names, "Você"].join(", ") : null, avatarUrl: c.avatarUrl, kind: c.kind };
    };
    const usable = (chats ?? []).filter((c) => c.kind === "direct" || c.kind === "group");
    const sorted = [...usable].sort((a, b) => b.lastTs - a.lastTs);
    let list = sorted.map(toTarget);
    // A própria conta sempre aparece, primeiro, mesmo sem conversa ainda.
    if (me) {
      const self = list.find((t) => t.jid === me);
      list = [self ?? { jid: me, name: selfName, subtitle: "Mensagens para mim", avatarUrl: profile?.avatarUrl ?? null, kind: "direct" as const }, ...list.filter((t) => t.jid !== me)];
    }
    const inChats = new Set(list.map((t) => t.jid));
    const saved = contacts
      .filter((c) => c.name && !inChats.has(c.jid) && c.jid.endsWith("@s.whatsapp.net"))
      .sort((a, b) => a.displayName.localeCompare(b.displayName, "pt-BR"))
      .map((c): Target => ({ jid: c.jid, name: c.displayName, subtitle: null, avatarUrl: c.avatarUrl, kind: "direct" }));

    const n = normalizeText(q.trim().replace(/^@/, ""));
    const digits = q.replace(/\D/g, "");
    if (!n) return { recent: list, others: showContacts ? saved : [] };
    const match = (t: Target) => normalizeText(`${t.name} ${t.subtitle ?? ""}`).includes(n) || (digits.length >= 3 && t.jid.split("@")[0]!.includes(digits));
    const found = [...list.filter(match), ...saved.filter(match)];
    // Número completo que não está em nenhuma conversa: dá para encaminhar direto para ele.
    const raw = digits.length >= 12 ? digits : digits.length === 10 || digits.length === 11 ? `55${digits}` : null;
    const numberJid = raw ? `${raw}@s.whatsapp.net` : null;
    const extra: Target[] = numberJid && !found.some((t) => t.jid === numberJid) ? [{ jid: numberJid, name: phoneFromJid(numberJid), subtitle: "Número no WhatsApp", avatarUrl: null, kind: "direct" }] : [];
    return { recent: [...extra, ...found], others: [] };
  }, [chats, contacts, members, q, me, selfName, profile?.avatarUrl, showContacts]);

  const chosen = new Set(to.map((t) => t.jid));
  const toggle = (t: Target) => {
    if (chosen.has(t.jid)) setTo((list) => list.filter((x) => x.jid !== t.jid));
    else if (to.length >= MAX_CHATS) toast.error(`Você só pode encaminhar para até ${MAX_CHATS} conversas.`);
    else setTo((list) => [...list, t]);
  };

  const send = async () => {
    if (!to.length || busy) return;
    setBusy(true);
    try {
      await backend.api.forwardMessages(
        messages.map((m) => m.key),
        to.map((t) => t.jid),
      );
      toast.success(messages.length === 1 ? "Mensagem encaminhada" : `${messages.length} mensagens encaminhadas`);
      close();
      stopSelecting();
    } catch (e) {
      toast.error("Não deu para encaminhar", { description: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };

  const rows = (list: Target[]) =>
    list.map((t) => {
      const on = chosen.has(t.jid);
      return (
        <button key={t.jid} type="button" role="option" aria-selected={on} className={cx("fz-fwd-row", on && "is-on")} onClick={() => toggle(t)}>
          <span className={cx("fz-checkbox", on && "is-on")} aria-hidden>
            {on && <IconCheck size={14} strokeWidth={3} />}
          </span>
          <Avatar url={t.avatarUrl} name={t.name} jid={t.jid} size={44} kind={t.kind} />
          <span className="min-w-0 flex-1 text-left">
            <span className="block truncate text-[16px] text-fg">{t.name}</span>
            {t.subtitle && <span className="block truncate text-[13.5px] text-muted">{t.subtitle}</span>}
          </span>
        </button>
      );
    });

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="fz-fwd-head">
        <IconButton icon={IconClose} label="Fechar" size={36} onClick={close} />
        <h2 className="min-w-0 flex-1 truncate text-[17px] font-medium text-fg">Encaminhar mensagem para</h2>
        <IconButton
          icon={IconAddContact}
          label={showContacts ? "Mostrar só conversas recentes" : "Mostrar todos os contatos"}
          size={36}
          className={showContacts ? "text-accent" : undefined}
          onClick={() => {
            setShowContacts((v) => !v);
            search.current?.focus();
          }}
        />
      </div>
      <label className="fz-fwd-search">
        <IconSearch size={18} className="shrink-0 text-muted" />
        <input
          ref={search}
          value={q}
          onChange={(e) => setQ(e.target.value)}
          placeholder="Pesquisar nome, número ou @nomedeusuário"
          aria-label="Pesquisar nome, número ou nome de usuário"
          data-autofocus
          spellCheck={false}
        />
        {q && <IconButton icon={IconClose} label="Limpar" size={26} onClick={() => setQ("")} />}
      </label>
      <div className="fz-fwd-list" role="listbox" aria-multiselectable="true" aria-label="Conversas">
        {chats === null ? (
          <div className="flex justify-center py-8">
            <Spinner size={26} />
          </div>
        ) : (
          <>
            <div className="fz-fwd-section">{q.trim() ? "Resultados" : "Conversas recentes"}</div>
            {rows(recent)}
            {!recent.length && <div className="px-6 py-6 text-center text-[14px] text-muted">Nenhuma conversa, contato ou número encontrado.</div>}
            {others.length > 0 && (
              <>
                <div className="fz-fwd-section">Contatos</div>
                {rows(others)}
              </>
            )}
          </>
        )}
      </div>
      {to.length > 0 && (
        <div className="fz-fwd-foot">
          <span className="min-w-0 flex-1 truncate text-[14.5px] text-fg">{to.map((t) => t.name).join(", ")}</span>
          <button type="button" className="fz-fwd-send" aria-label="Encaminhar" title="Encaminhar" disabled={busy} onClick={() => void send()}>
            {busy ? <Spinner size={20} /> : <IconSend size={22} />}
          </button>
        </div>
      )}
    </div>
  );
}
