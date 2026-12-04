/**
 * Privacidade (guardada no servidor do WhatsApp, vale em todos os aparelhos): visto por último,
 * online, foto, recado, grupos, confirmação de leitura, mensagens temporárias padrão e bloqueados.
 * Cada mudança grava na hora; se falhar, volta ao valor anterior e mostra o erro.
 */
import { useEffect, useMemo, useState } from "react";
import { Avatar } from "@/components/Avatar";
import { Button } from "@/components/Button";
import { Spinner } from "@/components/Spinner";
import { IconBlocked, IconDisappearing, IconSearch } from "@/icons";
import { normalizeText, phoneFromJid } from "@/lib/format";
import { api } from "@/lib/ipc";
import type { Contact, Jid, PrivacySettings, PrivacyValue } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { reportError } from "@/stores/notify";
import { ChoiceRow, Divider, Group, Note, ToggleRow, type Choice } from "./parts";

type PrivacyKey = Exclude<keyof PrivacySettings, "defaultDisappearingSecs">;

const AUDIENCE: Choice<PrivacyValue>[] = [
  { value: "all", label: "Todos" },
  { value: "contacts", label: "Meus contatos" },
  { value: "contactBlacklist", label: "Meus contatos, exceto…" },
  { value: "none", label: "Ninguém" },
];

const ONLINE: Choice<PrivacyValue>[] = [
  { value: "all", label: "Todos" },
  { value: "matchLastSeen", label: "O mesmo que “visto por último”" },
];

const GROUPS: Choice<PrivacyValue>[] = AUDIENCE.slice(0, 3);

export const DISAPPEARING: Choice<number | null>[] = [
  { value: 86_400, label: "24 horas" },
  { value: 7 * 86_400, label: "7 dias" },
  { value: 90 * 86_400, label: "90 dias" },
  { value: null, label: "Desativadas" },
];

function BlockedList() {
  const [list, setList] = useState<Contact[] | null>(null);
  const [adding, setAdding] = useState(false);
  const [q, setQ] = useState("");
  const contacts = useChats((s) => s.contacts);
  const load = () =>
    api
      .getBlocklist()
      .then(setList)
      .catch((e) => {
        setList([]);
        reportError("blocklist", e);
      });
  useEffect(() => {
    void load();
  }, []);

  const blocked = useMemo(() => new Set((list ?? []).map((c) => c.jid)), [list]);
  const suggestions = useMemo(() => {
    const n = normalizeText(q);
    if (!n) return [];
    const out: Contact[] = [];
    for (const c of contacts.values()) {
      if (blocked.has(c.jid) || !c.jid.endsWith("@s.whatsapp.net")) continue;
      if (normalizeText(c.displayName).includes(n)) out.push(c);
      if (out.length >= 6) break;
    }
    return out;
  }, [q, contacts, blocked]);

  const act = async (jid: Jid, block: boolean) => {
    try {
      await (block ? api.block(jid) : api.unblock(jid));
      await load();
      if (block) {
        setQ("");
        setAdding(false);
      }
    } catch (e) {
      reportError("blocklist", e);
    }
  };

  return (
    <Group title={`Contatos bloqueados${list ? ` (${list.length})` : ""}`}>
      {!list ? (
        <div className="px-6 py-3">
          <Spinner size={16} />
        </div>
      ) : (
        <>
          {list.length === 0 && <Note>Ninguém bloqueado.</Note>}
          {list.map((c) => (
            <div key={c.jid} className="flex items-center gap-3 px-6 py-2">
              <Avatar jid={c.jid} name={c.displayName} url={c.avatarUrl} size={36} />
              <div className="min-w-0 flex-1">
                <div className="truncate text-[15px] text-fg">{c.displayName}</div>
                <div className="truncate text-[12.5px] text-muted">{phoneFromJid(c.jid) ?? c.jid}</div>
              </div>
              <Button size="sm" variant="ghost" onClick={() => void act(c.jid, false)}>
                Desbloquear
              </Button>
            </div>
          ))}
          {adding ? (
            <div className="px-6 pt-1 pb-2">
              <div className="flex h-9 items-center gap-2 rounded-full bg-surface px-3">
                <IconSearch size={16} className="text-muted" />
                <input
                  autoFocus
                  value={q}
                  onChange={(e) => setQ(e.target.value)}
                  onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), setAdding(false))}
                  placeholder="Nome do contato"
                  className="min-w-0 flex-1 bg-transparent text-[14px] text-fg outline-none placeholder:text-muted"
                />
              </div>
              {suggestions.map((c) => (
                <button key={c.jid} type="button" onClick={() => void act(c.jid, true)} className="mt-1 flex w-full items-center gap-3 rounded-lg px-2 py-1.5 text-left hover:bg-row-hover">
                  <Avatar jid={c.jid} name={c.displayName} url={c.avatarUrl} size={30} />
                  <span className="min-w-0 flex-1 truncate text-[14px] text-fg">{c.displayName}</span>
                  <span className="text-[12.5px] text-danger">Bloquear</span>
                </button>
              ))}
            </div>
          ) : (
            <div className="px-6 pt-1 pb-2">
              <Button size="sm" variant="secondary" icon={IconBlocked} onClick={() => setAdding(true)}>
                Bloquear contato…
              </Button>
            </div>
          )}
        </>
      )}
    </Group>
  );
}

export function PrivacyPage() {
  const [p, setP] = useState<PrivacySettings | null>(null);
  useEffect(() => {
    api
      .getPrivacy()
      .then(setP)
      .catch((e) => reportError("privacy", e));
  }, []);

  const set = async (key: PrivacyKey, value: PrivacyValue) => {
    if (!p) return;
    const prev = p;
    setP({ ...p, [key]: value });
    try {
      await api.setPrivacy(key, value);
    } catch (e) {
      setP(prev);
      reportError("privacy", e);
    }
  };
  const setDisappearing = async (secs: number | null) => {
    if (!p) return;
    const prev = p;
    setP({ ...p, defaultDisappearingSecs: secs });
    try {
      await api.setDefaultDisappearing(secs);
    } catch (e) {
      setP(prev);
      reportError("privacy", e);
    }
  };

  if (!p)
    return (
      <div className="flex justify-center pt-10">
        <Spinner size={20} className="text-accent" />
      </div>
    );

  return (
    <div className="pb-6">
      <Group title="Quem pode ver minhas informações pessoais">
        <ChoiceRow title="Visto por último" value={p.lastSeen} options={AUDIENCE} onChange={(v) => void set("lastSeen", v)} />
        <ChoiceRow title="Online" value={p.online} options={ONLINE} onChange={(v) => void set("online", v)} />
        <ChoiceRow title="Foto do perfil" value={p.profilePhoto} options={AUDIENCE} onChange={(v) => void set("profilePhoto", v)} />
        <ChoiceRow title="Recado" value={p.about} options={AUDIENCE} onChange={(v) => void set("about", v)} />
        <ChoiceRow title="Grupos" description="Quem pode adicionar você a grupos." value={p.groups} options={GROUPS} onChange={(v) => void set("groups", v)} />
      </Group>
      <Divider />
      <ToggleRow
        title="Confirmações de leitura"
        description="Desligado, você não envia nem recebe confirmações de leitura. Elas continuam valendo em grupos."
        checked={p.readReceipts !== "none"}
        onChange={(on) => void set("readReceipts", on ? "all" : "none")}
      />
      <Divider />
      <Group title="Mensagens temporárias">
        <ChoiceRow
          title="Duração padrão"
          description="Vale para as conversas novas que você começar."
          value={p.defaultDisappearingSecs}
          options={DISAPPEARING}
          onChange={(v) => void setDisappearing(v)}
        />
        <Note icon={IconDisappearing}>Conversas com mensagens temporárias mostram um relógio no avatar.</Note>
      </Group>
      <Divider />
      <BlockedList />
    </div>
  );
}
