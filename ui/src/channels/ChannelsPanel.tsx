/**
 * Painel esquerdo "Canais": canais seguidos (conversas `kind: "newsletter"` da store da casca),
 * busca (seguidos + diretório a partir de 3 letras), recomendados e os diálogos de descobrir/criar.
 *
 *   <ChannelsPanel onOpenChat={(jid) => …} />
 *
 * Lê `useChats` (não relê a lista por conta própria; se a store ainda não carregou, pede um `reload`).
 * Seguir/deixar de seguir chega pela casca como `chatsChanged`.
 */
import { memo, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { Avatar } from "@/components/Avatar";
import { IconButton } from "@/components/Button";
import { Menu, type MenuEntry } from "@/components/Menu";
import { ConfirmModal } from "@/components/Modal";
import { TextField } from "@/components/controls";
import {
  IconAdd,
  IconAudio,
  IconCamera,
  IconChannel,
  IconContactCard,
  IconCopy,
  IconDocument,
  IconGif,
  IconLeaveGroup,
  IconLocation,
  IconMic,
  IconMuted,
  IconPoll,
  IconRevoked,
  IconSearch,
  IconSticker,
  IconUnmuted,
  IconVideo,
  type IconComponent,
} from "@/icons";
import { cn } from "@/lib/cn";
import { formatChatTime, formatDuration, formatUnread, matchesQuery } from "@/lib/format";
import { errorMessage } from "@/lib/ipc";
import type { ChannelInfo, Chat, Jid, LastMessage } from "@/lib/types";
import { isMuted, useChats } from "@/stores/chats";
import { section } from "@/status/backend";
import { CreateChannelDialog, DiscoverDialog, SearchResults, useDirectorySearch } from "./Dialogs";
import { ChannelInfoModal, DirectoryRow } from "./parts";
import "@/status/status.css";

const MUTE_FOREVER = Number.MAX_SAFE_INTEGER;
const RECOMMENDED_SHOWN = 5;

export interface ChannelsPanelProps {
  onOpenChat: (jid: Jid) => void;
  /** Só para o laboratório/capturas: busca e diálogo já abertos ao montar. */
  initialQuery?: string;
  initialDialog?: "create" | "discover" | null;
}

const KIND: Partial<Record<LastMessage["kind"], { icon: IconComponent; label: string }>> = {
  image: { icon: IconCamera, label: "Foto" },
  video: { icon: IconVideo, label: "Vídeo" },
  gif: { icon: IconGif, label: "GIF" },
  audio: { icon: IconAudio, label: "Áudio" },
  voice: { icon: IconMic, label: "Mensagem de voz" },
  document: { icon: IconDocument, label: "Documento" },
  sticker: { icon: IconSticker, label: "Figurinha" },
  location: { icon: IconLocation, label: "Localização" },
  contactCard: { icon: IconContactCard, label: "Contato" },
  revoked: { icon: IconRevoked, label: "Mensagem apagada" },
};

/** Prévia da linha: ícone vetorial do tipo + texto (ou o rótulo do tipo). */
export function previewParts(chat: Pick<Chat, "lastMessage" | "lastPreview">): { icon: IconComponent | null; text: string } {
  const m = chat.lastMessage;
  if (!m) return { icon: null, text: chat.lastPreview ?? "" };
  const k = KIND[m.kind];
  if (!k) return { icon: m.kind === "unsupported" ? IconPoll : null, text: m.text ?? chat.lastPreview ?? "" };
  const dur = (m.kind === "voice" || m.kind === "audio" || m.kind === "video") && m.durationSecs ? formatDuration(m.durationSecs) : null;
  return { icon: k.icon, text: m.text ?? (m.kind === "voice" && dur ? dur : k.label) };
}

function useMinute(): number {
  const [m, setM] = useState(() => Math.floor(Date.now() / 60_000));
  useEffect(() => {
    const t = setInterval(() => setM(Math.floor(Date.now() / 60_000)), 30_000);
    return () => clearInterval(t);
  }, []);
  return m;
}

export function ChannelsPanel({ onOpenChat, initialQuery = "", initialDialog = null }: ChannelsPanelProps) {
  const chats = useChats((s) => s.chats);
  const loaded = useChats((s) => s.loaded);
  const channels = useMemo(() => chats.filter((c) => c.kind === "newsletter"), [chats]);
  const followed = useMemo(() => new Set(channels.map((c) => c.jid)), [channels]);
  const minute = useMinute();
  const [query, setQuery] = useState(initialQuery);
  const deferred = useDeferredValue(query);
  const search = useDirectorySearch(query);
  const [recommended, setRecommended] = useState<ChannelInfo[] | null>(null);
  const [recError, setRecError] = useState(false);
  const [addAnchor, setAddAnchor] = useState<HTMLElement | null>(null);
  const [discover, setDiscover] = useState(initialDialog === "discover");
  const [creating, setCreating] = useState(initialDialog === "create");
  const [infoOf, setInfoOf] = useState<ChannelInfo | null>(null);
  const [menu, setMenu] = useState<{ chat: Chat; at: { x: number; y: number } } | null>(null);
  const [leaving, setLeaving] = useState<Chat | null>(null);
  const [leaveBusy, setLeaveBusy] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!useChats.getState().loaded) void useChats.getState().reload();
    let alive = true;
    section()
      .api.recommendedChannels()
      .then((list) => alive && setRecommended(list))
      .catch(() => alive && setRecError(true));
    return () => {
      alive = false;
    };
  }, []);

  const shown = useMemo(() => (deferred.trim() ? channels.filter((c) => matchesQuery(c.displayName, c.jid, deferred)) : channels), [channels, deferred]);
  const recs = useMemo(() => (recommended ?? []).filter((r) => !followed.has(r.jid)).slice(0, RECOMMENDED_SHOWN), [recommended, followed]);
  const searching = query.trim().length > 0;

  const toggleMute = async (chat: Chat) => {
    const muted = isMuted(chat, Date.now() / 1000);
    try {
      await section().api.setMuted(chat.jid, muted ? null : MUTE_FOREVER);
      toast(muted ? "Notificações do canal reativadas" : "Canal silenciado");
    } catch (e) {
      toast.error("Não foi possível alterar", { description: errorMessage(e) });
    }
  };

  const copyLink = async (chat: Chat) => {
    try {
      const info = await section().api.channelInfo(chat.jid);
      if (!info.inviteCode) throw new Error("Este canal não tem link de convite.");
      await navigator.clipboard.writeText(`https://whatsapp.com/channel/${info.inviteCode}`);
      toast.success("Link copiado");
    } catch (e) {
      toast.error("Não foi possível copiar o link", { description: errorMessage(e) });
    }
  };

  const leave = async () => {
    if (!leaving) return;
    setLeaveBusy(true);
    try {
      await section().api.unfollowChannel(leaving.jid);
      toast(`Você deixou de seguir ${leaving.displayName}`);
      setLeaving(null);
    } catch (e) {
      toast.error("Não foi possível deixar de seguir", { description: errorMessage(e) });
    } finally {
      setLeaveBusy(false);
    }
  };

  const addItems: MenuEntry[] = [
    { label: "Criar canal", icon: IconAdd, onSelect: () => setCreating(true) },
    { label: "Encontrar canais", icon: IconSearch, onSelect: () => setDiscover(true) },
  ];

  const menuItems: MenuEntry[] = menu
    ? [
        isMuted(menu.chat, Date.now() / 1000)
          ? { label: "Reativar notificações", icon: IconUnmuted, onSelect: () => void toggleMute(menu.chat) }
          : { label: "Silenciar", icon: IconMuted, onSelect: () => void toggleMute(menu.chat) },
        { label: "Copiar link", icon: IconCopy, onSelect: () => void copyLink(menu.chat) },
        "sep",
        { label: "Deixar de seguir", icon: IconLeaveGroup, danger: true, onSelect: () => setLeaving(menu.chat) },
      ]
    : [];

  return (
    <section className="flex h-full w-full min-w-0 flex-col" aria-label="Canais">
      <header className="flex h-[60px] shrink-0 items-center gap-1 pr-3 pl-5">
        <h1 className="min-w-0 flex-1 truncate text-[22px] font-semibold text-fg">Canais</h1>
        <IconButton icon={IconAdd} label="Novo canal" active={!!addAnchor} aria-haspopup="menu" onClick={(e) => setAddAnchor(addAnchor ? null : e.currentTarget)} size={38} />
      </header>
      <div className="shrink-0 px-4 pb-2">
        <TextField
          inputRef={searchRef}
          value={query}
          onChange={setQuery}
          onClear={() => setQuery("")}
          icon={IconSearch}
          placeholder="Pesquisar"
          aria-label="Pesquisar canais"
          onKeyDown={(e) => {
            if (e.key === "Escape" && query) {
              e.preventDefault();
              setQuery("");
            }
          }}
        />
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto pb-5">
        {!loaded ? null : shown.length > 0 ? (
          <div role="list" aria-label="Canais seguidos">
            {shown.map((c) => (
              <ChannelRow key={c.jid} chat={c} minute={minute} onOpen={onOpenChat} onMenu={(chat, at) => setMenu({ chat, at })} />
            ))}
          </div>
        ) : searching ? (
          <div className="px-5 py-4 text-center text-[13.5px] text-muted">Nenhum canal seguido corresponde a “{query.trim()}”.</div>
        ) : (
          <div className="mx-6 mt-4 mb-2 flex flex-col items-center gap-2 text-center text-muted">
            <IconChannel size={36} strokeWidth={1.4} />
            <div className="text-[15px] text-fg">Fique por dentro dos seus assuntos favoritos</div>
            <div className="text-[13px]">Encontre canais para seguir abaixo.</div>
          </div>
        )}

        {searching ? (
          query.trim().length >= 3 && (
            <>
              <SectionTitle>Diretório de canais</SectionTitle>
              <SearchResults state={search} followed={followed} onOpen={setInfoOf} />
            </>
          )
        ) : (
          <>
            {(recs.length > 0 || recError) && <SectionTitle>Encontrar canais para seguir</SectionTitle>}
            {recError && <div className="px-5 pb-2 text-[13px] text-muted">Não foi possível carregar as sugestões.</div>}
            <div role="list" aria-label="Canais recomendados">
              {recs.map((info) => (
                <DirectoryRow key={info.jid} info={info} followed={false} onOpen={setInfoOf} />
              ))}
            </div>
            <div className="mx-5 mt-4 flex flex-col gap-2.5">
              <button type="button" className="fz-ch-outline flex h-10 w-full items-center justify-center rounded-full text-[14.5px] font-medium transition-colors" onClick={() => setDiscover(true)}>
                Descobrir mais
              </button>
              <button type="button" className="fz-ch-outline flex h-10 w-full items-center justify-center gap-1.5 rounded-full text-[14.5px] font-medium transition-colors" onClick={() => setCreating(true)}>
                <IconAdd size={18} /> Criar canal
              </button>
            </div>
          </>
        )}
      </div>

      <Menu open={!!addAnchor} anchor={addAnchor} onClose={() => setAddAnchor(null)} items={addItems} label="Novo canal" width={210} />
      <Menu open={!!menu} at={menu?.at} onClose={() => setMenu(null)} items={menuItems} label="Opções do canal" width={230} />
      <ConfirmModal
        open={!!leaving}
        onClose={() => !leaveBusy && setLeaving(null)}
        onConfirm={() => void leave()}
        title={leaving ? `Deixar de seguir ${leaving.displayName}?` : ""}
        description="Você não vai mais receber as atualizações deste canal."
        confirmLabel="Deixar de seguir"
        danger
        loading={leaveBusy}
      />
      <DiscoverDialog
        open={discover}
        onClose={() => setDiscover(false)}
        followed={followed}
        featured={recommended ?? []}
        onOpenInfo={(info) => {
          if (followed.has(info.jid)) {
            setDiscover(false);
            onOpenChat(info.jid);
          } else setInfoOf(info);
        }}
      />
      <CreateChannelDialog
        open={creating}
        onClose={() => setCreating(false)}
        onCreated={(info) => {
          setCreating(false);
          onOpenChat(info.jid);
        }}
      />
      <ChannelInfoModal
        info={infoOf}
        followed={!!infoOf && followed.has(infoOf.jid)}
        onClose={() => setInfoOf(null)}
        onOpenChat={(jid) => {
          setDiscover(false);
          onOpenChat(jid);
        }}
      />
    </section>
  );
}

function SectionTitle({ children }: { children: React.ReactNode }) {
  return <div className="mt-4 px-5 pt-1 pb-2 text-[15px] font-medium text-fg">{children}</div>;
}

const ChannelRow = memo(function ChannelRow({
  chat,
  minute,
  onOpen,
  onMenu,
}: {
  chat: Chat;
  minute: number;
  onOpen: (jid: Jid) => void;
  onMenu: (chat: Chat, at: { x: number; y: number }) => void;
}) {
  const unread = chat.unread > 0;
  const muted = isMuted(chat, minute * 60);
  const { icon: Icon, text } = previewParts(chat);
  return (
    <div
      role="listitem"
      tabIndex={0}
      onClick={() => onOpen(chat.jid)}
      onKeyDown={(e) => {
        if (e.key === "Enter") onOpen(chat.jid);
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(chat, { x: e.clientX, y: e.clientY });
      }}
      className="mx-2 flex h-[72px] cursor-pointer items-center gap-3 rounded-xl px-2.5 transition-colors outline-none hover:bg-surface-hover focus-visible:bg-surface-hover"
    >
      <Avatar jid={chat.jid} name={chat.displayName} url={chat.avatarUrl} kind="newsletter" size={49} />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <div className="flex items-baseline gap-2">
          <span className="min-w-0 flex-1 truncate text-[16px] leading-tight text-fg">{chat.displayName}</span>
          <span className={cn("shrink-0 text-xs tabular-nums", unread && !muted ? "font-medium text-unread" : "text-muted")}>{formatChatTime(chat.lastTs, new Date(minute * 60_000))}</span>
        </div>
        <div className="flex min-h-5 items-center gap-1.5">
          <span className={cn("flex min-w-0 flex-1 items-center gap-1 text-[13.5px]", unread ? "text-fg/80" : "text-muted")}>
            {Icon && <Icon size={15} className="shrink-0 text-muted" />}
            <span className="truncate">{text}</span>
          </span>
          {muted && (
            <span title="Silenciado" className="flex shrink-0 text-muted">
              <IconMuted size={16} />
            </span>
          )}
          {unread && (
            <span
              className={cn(
                "flex h-5 min-w-5 shrink-0 items-center justify-center rounded-full px-1.5 text-[11.5px] leading-none font-semibold tabular-nums",
                muted ? "bg-muted/70 text-panel" : "bg-unread text-on-accent",
              )}
              aria-label={`${chat.unread} não lidas`}
            >
              {formatUnread(chat.unread)}
            </span>
          )}
        </div>
      </div>
    </div>
  );
});
