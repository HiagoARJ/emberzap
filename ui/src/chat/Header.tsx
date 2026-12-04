import { useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { IconCall, IconMenu, IconSearch, IconVideoCall } from "@/icons";
import { api, errorMessage } from "@/lib/ipc";
import type { Chat, Jid, Message } from "@/lib/types";
import { ChatMenu } from "./ChatMenu";
import { activityLabel, phoneFromJid, presenceLabel } from "./labels";
import { nameOf, namesFrom } from "./messages";
import { isSystem } from "./rows";
import { setPanel, setSearchOpen, useChatStore } from "./store";
import { Avatar, IconButton } from "@/components";

/** Grupo parado: os últimos que falaram, em ordem alfabética, e "Você" no fim. */
function groupMembers(messages: Message[]): string {
  const seen = new Set<Jid>();
  const names: string[] = [];
  for (let i = messages.length - 1; i >= 0 && names.length < 6; i--) {
    const m = messages[i]!;
    if (m.key.fromMe || isSystem(m) || seen.has(m.sender)) continue;
    seen.add(m.sender);
    names.push(m.senderName || phoneFromJid(m.sender));
  }
  if (!names.length) return "";
  return [...names.sort((a, b) => a.localeCompare(b, "pt-BR")), "Você"].join(", ");
}

const KIND_SUBTITLE: Partial<Record<Chat["kind"], string>> = { newsletter: "Canal", broadcast: "Lista de transmissão" };

/** Só voz 1:1 existe (experimental); vídeo e grupo ficam no lugar de sempre, avisando. */
const videoUnavailable = () =>
  toast("Chamadas de vídeo ainda não são suportadas no EmberZap", { description: "Use o WhatsApp no celular para chamadas de vídeo." });
const groupCallUnavailable = () =>
  toast("Ligações em grupo ainda não são suportadas no EmberZap", { description: "Use o WhatsApp no celular para ligar para o grupo." });

function startVoiceCall(jid: Jid) {
  // A janela da ligação (CallOverlay) aparece pelo evento `call`; aqui só falta avisar se o backend recusar.
  api.startCall(jid).catch((e: unknown) => toast.error("Não foi possível ligar", { description: errorMessage(e) }));
}

export function Header({ jid }: { jid: Jid }) {
  const chat = useChatStore((s) => s.chat);
  const messages = useChatStore((s) => s.messages);
  const ownJid = useChatStore((s) => s.ownJid);
  const activity = useChatStore((s) => s.activity);
  const presence = useChatStore((s) => s.presence);
  const panel = useChatStore((s) => s.panel);
  const searchOpen = useChatStore((s) => s.searchOpen);
  const [menu, setMenu] = useState(false);
  const menuBtn = useRef<HTMLButtonElement>(null);

  const kind = chat?.kind ?? (jid.endsWith("@g.us") ? "group" : "direct");
  const title = chat?.displayName || phoneFromJid(jid);
  const contacts = useChatStore((s) => s.contacts);
  const names = useMemo(() => namesFrom(messages, ownJid, contacts), [messages, ownJid, contacts]);
  const members = useMemo(() => (kind === "group" ? groupMembers(messages) : ""), [kind, messages]);

  const active = activityLabel(
    kind,
    Object.entries(activity).map(([who, a]) => ({ jid: who, activity: a.activity })),
    (j) => nameOf(names, j),
  );
  const subtitle =
    active ??
    (kind === "direct" ? (presence ? presenceLabel(presence.online, presence.lastSeen, new Date()) : null) : kind === "group" ? members || "Toque para ver os dados do grupo" : (KIND_SUBTITLE[kind] ?? null));

  const toggleInfo = () => setPanel(panel === "info" ? "none" : "info");

  const calls = kind === "direct" || kind === "group";

  return (
    <header className="fz-header">
      <button type="button" className="fz-header-id" onClick={toggleInfo} title="Dados da conversa" aria-label={`Dados da conversa com ${title}`}>
        <Avatar url={chat?.avatarUrl} name={title} jid={jid} size={40} kind={kind} />
        <span className="min-w-0 flex-1 text-left">
          <span className="fz-header-title">{title}</span>
          {subtitle && (
            <span className={active ? "fz-header-sub is-active" : "fz-header-sub"} aria-live="polite">
              {subtitle}
            </span>
          )}
        </span>
      </button>
      <div className="fz-header-actions">
        {calls && (
          <span className="fz-call-pill" role="group" aria-label="Chamadas">
            <button type="button" className="fz-call-btn" aria-disabled="true" title="Chamada de vídeo: use o celular" onClick={videoUnavailable}>
              <IconVideoCall size={20} />
            </button>
            {kind === "direct" ? (
              <button type="button" className="fz-call-btn" title="Ligação de voz (experimental)" onClick={() => startVoiceCall(jid)}>
                <IconCall size={19} />
              </button>
            ) : (
              <button type="button" className="fz-call-btn" aria-disabled="true" title="Ligação em grupo: use o celular" onClick={groupCallUnavailable}>
                <IconCall size={19} />
              </button>
            )}
          </span>
        )}
        <IconButton icon={IconSearch} label="Buscar na conversa" size={40} iconSize={20} active={searchOpen} onClick={() => setSearchOpen(!useChatStore.getState().searchOpen)} />
        <IconButton ref={menuBtn} icon={IconMenu} label="Mais opções" size={40} iconSize={20} aria-haspopup="menu" aria-expanded={menu} active={menu} onClick={() => setMenu((v) => !v)} />
      </div>
      <ChatMenu jid={jid} anchor={menuBtn.current} open={menu} onClose={() => setMenu(false)} />
    </header>
  );
}
