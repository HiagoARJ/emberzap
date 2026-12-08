import { motion } from "motion/react";
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { IconChevronRight, IconClose, IconCopy, IconDocument, IconDownload, IconImage, IconLink, IconMuted, IconPin, IconArchive, IconStar } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import { ChatAutoDownload } from "@/settings/AutoDownload";
import type { ChatKind, Jid, Message } from "@/lib/types";
import { backend } from "./backend";
import { dateTime } from "./labels";
import { summaryOf } from "./messages";
import { PreviewLine } from "./Preview";
import { openViewer } from "./ImageViewer";
import { openPhoto } from "./PhotoViewer";
import { isLoadableSrc, SafeImg } from "./Media";
import { phoneFromJid } from "./labels";
import { bareJid, jumpTo, requestAvatar, setPanel, useChatStore } from "./store";
import { overlayOpen } from "./ui";
import { Avatar, IconButton, Modal, Spinner } from "@/components";

const KIND_LABEL: Record<ChatKind, string> = {
  direct: "Conversa individual",
  group: "Grupo",
  newsletter: "Canal",
  broadcast: "Lista de transmissão",
};

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** Mensagens favoritadas desta conversa (`api.listStarred`); clicar leva até a mensagem. */
function StarredDialog({ open, jid, onClose }: { open: boolean; jid: string; onClose: () => void }) {
  const [list, setList] = useState<Message[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!open) return;
    setList(null);
    setError(null);
    backend.api
      .listStarred(jid)
      .then((l) => setList([...(l ?? [])].sort((a, b) => b.timestamp - a.timestamp)))
      .catch((e) => setError(errorMessage(e)));
  }, [open, jid]);
  return (
    <Modal open={open} onClose={onClose} icon={IconStar} title="Mensagens favoritas" width={480}>
      {error ? (
        <div className="py-4 text-[14px] text-danger">{error}</div>
      ) : list === null ? (
        <div className="flex justify-center py-6">
          <Spinner size={22} className="text-accent" />
        </div>
      ) : !list.length ? (
        <div className="py-6 text-center text-[14px] leading-relaxed text-muted">
          Nenhuma mensagem favoritada nesta conversa.
          <br />
          Para favoritar, use o menu da mensagem ou “Selecionar mensagens”.
        </div>
      ) : (
        <div className="-mx-2 flex max-h-[60vh] flex-col overflow-y-auto">
          {list.map((m) => (
            <button
              key={m.key.id}
              type="button"
              className="fz-starred-row"
              onClick={() => {
                onClose();
                void jumpTo(m.key.id);
              }}
            >
              <span className="flex items-baseline justify-between gap-3">
                <span className="truncate text-[13.5px] font-medium text-fg">{m.key.fromMe ? "Você" : m.senderName}</span>
                <span className="shrink-0 text-[12px] text-muted">{dateTime(m.timestamp)}</span>
              </span>
              <PreviewLine summary={summaryOf(m)} className="fz-starred-text" iconSize={15} />
            </button>
          ))}
        </div>
      )}
    </Modal>
  );
}

/** Painel lateral simples com os dados da conversa. */
export function InfoPanel({ jid }: { jid: string }) {
  const chat = useChatStore((s) => s.chat);
  const messages = useChatStore((s) => s.messages);
  const kind = chat?.kind ?? (jid.endsWith("@g.us") ? "group" : "direct");
  const title = chat?.displayName || phoneFromJid(jid);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !overlayOpen()) setPanel("none");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const stats = useMemo(() => {
    let media = 0;
    let docs = 0;
    let links = 0;
    const participants = new Map<string, string>();
    const images: { id: string; src: string }[] = [];
    for (const m of messages) {
      if (!m.key.fromMe && m.content.type !== "system") participants.set(m.sender, m.senderName);
      if (m.content.type === "media") {
        const k = m.content.media.kind;
        if (k === "document") docs++;
        else if (k !== "voice" && k !== "audio") media++;
        const src = isLoadableSrc(m.content.media.localUrl) ? m.content.media.localUrl : m.content.media.thumbnail;
        if (k === "image" && isLoadableSrc(src)) images.push({ id: m.key.id, src });
      }
      if (m.content.type === "text" && /https?:\/\/|www\./i.test(m.content.text)) links++;
    }
    return { media, docs, links, participants: [...participants.entries()], images: images.slice(-9).reverse() };
  }, [messages]);

  const [starredOpen, setStarredOpen] = useState(false);
  const starredHere = useMemo(() => messages.filter((m) => m.starred).length, [messages]);

  const copyJid = () =>
    navigator.clipboard.writeText(jid).then(
      () => toast.success("JID copiado"),
      () => toast.error("Não deu para copiar"),
    );

  const muted = chat?.mutedUntil != null && chat.mutedUntil * 1000 > Date.now();

  return (
    <motion.aside
      className="fz-info"
      aria-label="Dados da conversa"
      initial={{ x: 40, opacity: 0 }}
      animate={{ x: 0, opacity: 1 }}
      exit={{ x: 40, opacity: 0 }}
      transition={{ type: "spring", stiffness: 420, damping: 38 }}
    >
      <div className="fz-info-head">
        <IconButton icon={IconClose} label="Fechar" size={40} onClick={() => setPanel("none")} />
        <span className="text-[16px] text-fg">{kind === "group" ? "Dados do grupo" : "Dados do contato"}</span>
      </div>
      <div className="fz-info-scroll">
        <section className="fz-info-card flex flex-col items-center gap-1 pt-7 pb-5 text-center">
          <button
            type="button"
            className="fz-info-photo"
            aria-label={kind === "group" ? "Ver a foto do grupo" : "Ver a foto do perfil"}
            title="Ver a foto"
            onClick={() => openPhoto({ jid, title, url: chat?.avatarUrl ?? null })}
          >
            <Avatar url={chat?.avatarUrl} name={title} jid={jid} size={180} kind={kind} />
          </button>
          <div className="mt-3 text-[22px] text-fg select-text">{title}</div>
          <div className="text-[15px] text-muted">{kind === "direct" ? phoneFromJid(jid) : `${KIND_LABEL[kind]}${stats.participants.length ? ` · ${stats.participants.length + 1} participantes vistos` : ""}`}</div>
        </section>

        <section className="fz-info-card">
          <div className="fz-info-label">Identificador (JID)</div>
          <div className="flex items-center gap-2">
            <code className="min-w-0 flex-1 truncate text-[13.5px] text-fg select-text" title={jid}>
              {jid}
            </code>
            <IconButton icon={IconCopy} label="Copiar JID" size={32} iconSize={16} onClick={() => void copyJid()} />
          </div>
          <div className="fz-info-label mt-3">Tipo</div>
          <div className="text-[14.5px] text-fg">{KIND_LABEL[kind]}</div>
          {(chat?.pinned || chat?.archived || muted) && (
            <div className="mt-3 flex flex-wrap gap-2 text-[13px] text-muted">
              {chat?.pinned && (
                <span className="fz-info-tag">
                  <IconPin size={14} /> Fixada
                </span>
              )}
              {chat?.archived && (
                <span className="fz-info-tag">
                  <IconArchive size={14} /> Arquivada
                </span>
              )}
              {muted && (
                <span className="fz-info-tag">
                  <IconMuted size={14} /> Silenciada
                </span>
              )}
            </div>
          )}
        </section>

        <section className="fz-info-card">
          <div className="fz-info-label">Nesta conversa (mensagens carregadas: {messages.length})</div>
          <div className="mt-1 flex gap-4 text-[14px] text-fg">
            <span className="inline-flex items-center gap-1.5">
              <IconImage size={16} className="text-muted" /> {plural(stats.media, "mídia", "mídias")}
            </span>
            <span className="inline-flex items-center gap-1.5">
              <IconDocument size={16} className="text-muted" /> {plural(stats.docs, "documento", "documentos")}
            </span>
            <span className="inline-flex items-center gap-1.5">
              <IconLink size={16} className="text-muted" /> {plural(stats.links, "link", "links")}
            </span>
          </div>
          {stats.images.length > 0 && (
            <div className="mt-3 grid grid-cols-3 gap-1.5">
              {stats.images.map((im) => (
                <button key={im.id} type="button" className="fz-info-thumb" onClick={() => openViewer(im.id)} aria-label="Abrir imagem">
                  <SafeImg src={im.src} alt="" fallback={<IconImage size={22} className="m-auto text-muted" />} />
                </button>
              ))}
            </div>
          )}
        </section>

        <section className="fz-info-card py-1.5!">
          <button type="button" className="fz-info-row" onClick={() => setStarredOpen(true)}>
            <IconStar size={20} className="text-muted" />
            <span className="min-w-0 flex-1 text-left text-[15px] text-fg">Mensagens favoritas</span>
            {starredHere > 0 && <span className="text-[13.5px] text-muted">{starredHere}</span>}
            <IconChevronRight size={18} className="text-muted" />
          </button>
        </section>
        <StarredDialog open={starredOpen} jid={jid} onClose={() => setStarredOpen(false)} />

        <section className="fz-info-card" aria-labelledby="fz-info-autodl">
          <div id="fz-info-autodl" className="fz-info-label flex items-center gap-1.5">
            <IconDownload size={15} /> Download automático de mídia
          </div>
          <ChatAutoDownload jid={jid} />
        </section>

        {kind === "group" && stats.participants.length > 0 && (
          <section className="fz-info-card">
            <div className="fz-info-label">Participantes que falaram aqui</div>
            <ul className="mt-1">
              {stats.participants.map(([who, name]) => (
                <Participant key={who} jid={who} name={name} group={jid} />
              ))}
            </ul>
          </section>
        )}
      </div>
    </motion.aside>
  );
}

/** Participante com a foto (pedida citando o grupo, para quem não está na agenda); clique amplia. */
function Participant({ jid, name, group }: { jid: Jid; name: string; group: Jid }) {
  const who = bareJid(jid);
  const url = useChatStore((s) => s.avatars.get(who) ?? null);
  useEffect(() => {
    if (!url) requestAvatar(who, group);
  }, [who, url, group]);
  return (
    <li className="flex items-center gap-3 py-2">
      <button type="button" className="fz-info-photo" aria-label={`Ver a foto de ${name}`} onClick={() => openPhoto({ jid: who, title: name, url, group })}>
        <Avatar name={name} jid={who} url={url} size={36} />
      </button>
      <span className="min-w-0">
        <span className="block truncate text-[14.5px] text-fg">{name}</span>
        <span className="block truncate text-[12.5px] text-muted">{phoneFromJid(who)}</span>
      </span>
    </li>
  );
}
