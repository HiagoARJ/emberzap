/**
 * Linha da lista de conversas no modelo do WhatsApp Desktop: avatar de 48 px, nome (uma linha) e
 * hora à direita; embaixo a prévia com ícones (`Preview`) e, à direita, silenciada / fixada /
 * selo verde de não lidas. No hover aparece a seta que abre o mesmo menu do botão direito.
 *
 * Memorizada: só re-renderiza quando a própria conversa (identidade mantida pela reconciliação da
 * store), a seleção, a atividade ou o minuto mudam. Nada de objeto de estilo criado por linha.
 */
import { memo, useEffect } from "react";
import { Avatar } from "@/components/Avatar";
import { IconArchive, IconChevronDown, IconDisappearing, IconNotificationsOff, IconPin } from "@/icons";
import { cn } from "@/lib/cn";
import { formatChatTime, formatUnread } from "@/lib/format";
import type { Chat } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { Preview } from "./Preview";

/** Altura do item no virtualizador (a linha visível tem 72 px + 2 px de folga em cima e embaixo). */
export const ROW_HEIGHT = 76;

export interface ChatRowProps {
  chat: Chat;
  id: string;
  selected: boolean;
  cursor: boolean;
  /** Texto de atividade ("digitando…") ou null. */
  activity: string | null;
  /** Minuto atual (só para a hora relativa virar "Ontem" sem recarregar). */
  minute: number;
  muted: boolean;
  /** Mostra o selo de arquivada (resultado de busca fora da pasta de arquivadas). */
  showArchived: boolean;
  /** O menu desta linha está aberto (mantém a seta visível). */
  menuOpen: boolean;
  onOpen: (chat: Chat) => void;
  onMenu: (chat: Chat, at: { x: number; y: number }) => void;
}

/** Avatar com o relógio de mensagens temporárias no canto, quando ligadas. */
export const ChatAvatar = memo(function ChatAvatar({ chat, size = 48 }: { chat: Chat; size?: number }) {
  return (
    <span className="relative shrink-0">
      <Avatar jid={chat.jid} name={chat.displayName} url={chat.avatarUrl} kind={chat.kind} size={size} />
      {chat.disappearingSecs != null && (
        <span
          className="absolute -right-0.5 -bottom-0.5 flex h-[19px] w-[19px] items-center justify-center rounded-full bg-panel text-muted"
          title="Mensagens temporárias ativadas"
        >
          <IconDisappearing size={14} strokeWidth={2} />
        </span>
      )}
    </span>
  );
});

export const ChatRow = memo(function ChatRow({ chat, id, selected, cursor, activity, minute, muted, showArchived, menuOpen, onOpen, onMenu }: ChatRowProps) {
  const requestAvatar = useChats((s) => s.requestAvatar);
  useEffect(() => {
    if (!chat.avatarUrl) requestAvatar(chat.jid);
  }, [chat.jid, chat.avatarUrl, requestAvatar]);

  const unread = chat.unread > 0;
  const time = formatChatTime(chat.lastTs, new Date(minute * 60_000));

  return (
    <div
      id={id}
      role="option"
      aria-selected={selected}
      data-menu={menuOpen || undefined}
      onClick={() => onOpen(chat)}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(chat, { x: e.clientX, y: e.clientY });
      }}
      className={cn(
        "fz-chatrow mx-[10px] flex h-[72px] cursor-pointer items-center gap-[14px] rounded-[10px] pr-[15px] pl-[13px]",
        selected ? "bg-row-selected" : "hover:bg-row-hover",
        cursor && "fz-cursor",
      )}
    >
      <ChatAvatar chat={chat} />
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="flex h-[23px] items-center gap-2">
          <span className="min-w-0 flex-1 truncate text-[16.5px] leading-[23px] text-fg">{chat.displayName}</span>
          <span className={cn("shrink-0 text-[12px] tabular-nums", unread && !muted ? "font-medium text-unread" : "text-muted")}>{time}</span>
        </div>
        <div className="flex h-[22px] items-center gap-1 text-[14.5px] leading-[22px]">
          {activity ? <span className="min-w-0 flex-1 truncate text-accent">{activity}</span> : <Preview last={chat.lastMessage} fallback={chat.lastPreview} kind={chat.kind} unread={unread} />}
          {showArchived && chat.archived && (
            <span title="Arquivada" className="flex shrink-0 text-muted">
              <IconArchive size={16} />
            </span>
          )}
          {muted && (
            <span title="Silenciada" className="flex shrink-0 text-muted">
              <IconNotificationsOff size={18} strokeWidth={1.6} />
            </span>
          )}
          {chat.pinned && (
            <span title="Fixada" className="flex shrink-0 text-muted">
              <IconPin size={18} strokeWidth={1.6} />
            </span>
          )}
          {unread && (
            <span
              className={cn(
                "ml-0.5 flex h-5 min-w-5 shrink-0 items-center justify-center rounded-full px-[5px] text-[12px] leading-none font-semibold tabular-nums",
                muted ? "bg-muted/55 text-panel" : "bg-unread text-on-fab",
              )}
              aria-label={`${chat.unread} não lidas`}
            >
              {formatUnread(chat.unread)}
            </span>
          )}
          <button
            type="button"
            tabIndex={-1}
            aria-label={`Opções de ${chat.displayName}`}
            className="fz-chatrow-menu -mr-1 flex h-[22px] shrink-0 items-center justify-center text-muted hover:text-fg"
            onClick={(e) => {
              e.stopPropagation();
              const r = e.currentTarget.getBoundingClientRect();
              onMenu(chat, { x: r.left, y: r.bottom + 4 });
            }}
          >
            <IconChevronDown size={20} />
          </button>
        </div>
      </div>
    </div>
  );
});

export function SectionNote({ children }: { children: React.ReactNode }) {
  return <div className="px-6 pt-1 pb-3 text-[13.5px] leading-relaxed text-muted">{children}</div>;
}
