/**
 * Lista virtualizada de conversas (milhares de itens com ~15 linhas no DOM).
 *
 * É um `listbox` com `aria-activedescendant`: o foco fica no contêiner e ↑/↓/Home/End/PgUp/PgDn
 * andam um cursor, Enter abre, Shift+F10 / tecla de menu abrem o menu de contexto, Esc volta para
 * a busca. O cursor rola para a vista pelo virtualizador (a linha pode nem existir no DOM).
 *
 * Menu de contexto (botão direito, seta do hover ou teclado): arquivar, silenciar, fixar,
 * marcar como lida/não lida, favoritas, limpar e apagar (esses dois pedem confirmação).
 */
import { useVirtualizer } from "@tanstack/react-virtual";
import { forwardRef, useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import { Menu, type MenuEntry } from "@/components/Menu";
import {
  IconArchive,
  IconClearChat,
  IconDelete,
  IconLabel,
  IconMarkRead,
  IconMarkUnread,
  IconNotifications,
  IconNotificationsOff,
  IconPin,
  IconStar,
  IconUnarchive,
  IconUnpin,
} from "@/icons";
import type { Chat } from "@/lib/types";
import { chatActions } from "@/stores/chatActions";
import { isMuted, useChats } from "@/stores/chats";
import { useSettings } from "@/stores/settings";
import { useUi } from "@/stores/ui";
import { activityText } from "./activity";
import { ChatRow, ROW_HEIGHT } from "./ChatRow";

export interface ChatListHandle {
  focus: () => void;
  /** Move o cursor para o 1º item (↓ a partir da busca). */
  focusFirst: () => void;
  /** Abre o item sob o cursor, ou o primeiro (Enter na busca). */
  openFirst: () => void;
}

function useMinute(): number {
  const [m, setM] = useState(() => Math.floor(Date.now() / 60_000));
  useEffect(() => {
    const t = setInterval(() => setM(Math.floor(Date.now() / 60_000)), 15_000);
    return () => clearInterval(t);
  }, []);
  return m;
}

const rowId = (key: string) => `chat-row-${key.replace(/[^a-zA-Z0-9_-]/g, "_")}`;

/** Entradas do menu de uma conversa (exportado para teste e para quem quiser o mesmo menu). */
export function chatMenuItems(c: Chat, opts: { favorite: boolean; nowSecs: number; onLists?: () => void }): MenuEntry[] {
  const muted = isMuted(c, opts.nowSecs);
  const items: MenuEntry[] = [
    c.archived
      ? { label: "Desarquivar conversa", icon: IconUnarchive, onSelect: () => chatActions.archive(c, false) }
      : { label: "Arquivar conversa", icon: IconArchive, onSelect: () => chatActions.archive(c, true) },
  ];
  if (muted) items.push({ label: "Ativar notificações", icon: IconNotifications, onSelect: () => chatActions.mute(c, null) });
  else
    items.push(
      { section: "Silenciar notificações" },
      { label: "Por 8 horas", icon: IconNotificationsOff, onSelect: () => chatActions.mute(c, "8h") },
      { label: "Por 1 semana", icon: IconNotificationsOff, onSelect: () => chatActions.mute(c, "week") },
      { label: "Sempre", icon: IconNotificationsOff, onSelect: () => chatActions.mute(c, "always") },
      "sep",
    );
  items.push(
    c.pinned
      ? { label: "Desafixar conversa", icon: IconUnpin, onSelect: () => chatActions.pin(c, false) }
      : { label: "Fixar conversa", icon: IconPin, onSelect: () => chatActions.pin(c, true) },
    c.unread > 0
      ? { label: "Marcar como lida", icon: IconMarkRead, onSelect: () => chatActions.markRead(c) }
      : { label: "Marcar como não lida", icon: IconMarkUnread, onSelect: () => chatActions.markUnread(c) },
    {
      label: opts.favorite ? "Remover das Favoritas" : "Adicionar às Favoritas",
      icon: IconStar,
      onSelect: () => chatActions.toggleFavorite(c.jid),
    },
    { label: "Adicionar à lista ›", icon: IconLabel, onSelect: () => opts.onLists?.() },
    "sep",
    { label: "Limpar conversa", icon: IconClearChat, onSelect: () => useUi.getState().setConfirm({ kind: "clear", jid: c.jid }) },
    { label: "Apagar conversa", icon: IconDelete, danger: true, onSelect: () => useUi.getState().setConfirm({ kind: "delete", jid: c.jid }) },
  );
  return items;
}

export const ChatList = forwardRef<ChatListHandle, { items: Chat[]; onEscape: () => void; label: string; showArchived: boolean }>(function ChatList(
  { items, onEscape, label, showArchived },
  ref,
) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const activeJid = useUi((s) => s.activeJid);
  const openChat = useUi((s) => s.openChat);
  const activity = useChats((s) => s.activity);
  const contacts = useChats((s) => s.contacts);
  const minute = useMinute();
  const [cursorKey, setCursorKey] = useState<string | null>(null);
  const [menu, setMenu] = useState<{ chat: Chat; at: { x: number; y: number } } | null>(null);
  /** Segundo menu ("Adicionar à lista ›"), aberto no mesmo ponto quando o primeiro fecha. */
  const [listMenu, setListMenu] = useState<{ chat: Chat; at: { x: number; y: number } } | null>(null);
  const lists = useChats((s) => s.lists);
  const favorite = useSettings((s) => (menu ? s.settings.favoriteChats.includes(menu.chat.jid) : false));

  const keys = useMemo(() => items.map((c) => c.jid), [items]);
  const indexOf = useMemo(() => {
    const m = new Map<string, number>();
    keys.forEach((k, i) => m.set(k, i));
    return m;
  }, [keys]);
  const cursor = cursorKey ? (indexOf.get(cursorKey) ?? -1) : -1;

  const virt = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    getItemKey: (i) => keys[i] ?? i,
    overscan: 6,
  });

  const moveTo = useCallback(
    (i: number) => {
      if (!items.length) return;
      const idx = Math.max(0, Math.min(items.length - 1, i));
      setCursorKey(keys[idx]!);
      virt.scrollToIndex(idx, { align: "auto" });
    },
    [items.length, keys, virt],
  );

  useImperativeHandle(
    ref,
    () => ({
      focus: () => scrollRef.current?.focus(),
      focusFirst: () => {
        scrollRef.current?.focus();
        moveTo(0);
      },
      openFirst: () => {
        const c = items[Math.max(0, cursor)];
        if (c) openChat(c.jid);
      },
    }),
    [moveTo, items, cursor, openChat],
  );

  // A lista mudou de filtro/busca: volta ao topo (senão o 1º resultado fica escondido).
  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
  }, [label]);

  const onOpenChat = useCallback(
    (c: Chat) => {
      setCursorKey(c.jid);
      openChat(c.jid);
    },
    [openChat],
  );

  const onMenu = useCallback((c: Chat, at: { x: number; y: number }) => {
    setCursorKey(c.jid);
    setMenu({ chat: c, at });
  }, []);

  const onKeyDown = (e: React.KeyboardEvent) => {
    const page = Math.max(1, Math.floor((scrollRef.current?.clientHeight ?? 600) / ROW_HEIGHT) - 1);
    const cur = cursor < 0 ? Math.max(0, indexOf.get(activeJid ?? "") ?? 0) : cursor;
    const go = (i: number) => {
      e.preventDefault();
      moveTo(i);
    };
    switch (e.key) {
      case "ArrowDown":
        return go(cursor < 0 ? cur : cur + 1);
      case "ArrowUp":
        if (cur === 0 && cursor >= 0) {
          e.preventDefault();
          onEscape();
          return;
        }
        return go(cursor < 0 ? cur : cur - 1);
      case "Home":
        return go(0);
      case "End":
        return go(items.length - 1);
      case "PageDown":
        return go(cur + page);
      case "PageUp":
        return go(cur - page);
      case "Enter":
      case " ": {
        const it = items[cur];
        if (!it) return;
        e.preventDefault();
        onOpenChat(it);
        return;
      }
      case "Escape":
        e.preventDefault();
        onEscape();
        return;
      case "ContextMenu":
      case "F10": {
        if (e.key === "F10" && !e.shiftKey) return;
        const it = items[cur];
        if (!it) return;
        e.preventDefault();
        const el = document.getElementById(rowId(it.jid));
        const r = el?.getBoundingClientRect();
        setMenu({ chat: it, at: { x: (r?.left ?? 0) + 60, y: (r?.bottom ?? 0) - 8 } });
        return;
      }
    }
  };

  // O menu lê a versão atual da conversa (o estado pode mudar com o menu aberto).
  const menuChat = useChats((s) => (menu ? (s.byJid.get(menu.chat.jid) ?? menu.chat) : null));
  const menuAt = menu?.at;
  const menuItems = useMemo<MenuEntry[]>(
    () =>
      menuChat
        ? chatMenuItems(menuChat, {
            favorite,
            nowSecs: Date.now() / 1000,
            // O Menu fecha antes de chamar `onSelect`; abre o segundo no quadro seguinte.
            onLists: () => setTimeout(() => setListMenu({ chat: menuChat, at: menuAt ?? { x: 0, y: 0 } }), 0),
          })
        : [],
    [menuChat, favorite, menuAt],
  );
  const listChat = useChats((s) => (listMenu ? (s.byJid.get(listMenu.chat.jid) ?? listMenu.chat) : null));
  const listItems = useMemo<MenuEntry[]>(() => {
    if (!listChat) return [];
    const inLists = new Set(listChat.lists ?? []);
    return [
      ...(lists.length ? [{ section: "Adicionar à lista" } as MenuEntry] : []),
      ...lists.map((l) => ({
        label: l.name,
        checked: inLists.has(l.id),
        onSelect: () => chatActions.toggleInList(listChat, l.id, !inLists.has(l.id)),
      })),
      ...(lists.length ? ["sep" as const] : []),
      { label: "Nova lista…", icon: IconLabel, onSelect: () => useUi.getState().openListsDialog({ create: true, addChat: listChat.jid }) },
    ];
  }, [listChat, lists]);

  const activeDescendant = cursor >= 0 && items[cursor] ? rowId(keys[cursor]!) : undefined;
  const nowSecs = minute * 60;
  const menuJid = menu?.chat.jid;

  return (
    <>
      <div
        ref={scrollRef}
        role="listbox"
        aria-label={label}
        aria-activedescendant={activeDescendant}
        tabIndex={0}
        onKeyDown={onKeyDown}
        onFocus={() => {
          if (cursor < 0 && items.length) setCursorKey(keys[Math.max(0, indexOf.get(activeJid ?? "") ?? 0)]!);
        }}
        className="fz-listbox fz-scroll min-h-0 flex-1 overflow-y-auto overscroll-contain pb-2 outline-none"
      >
        <div className="relative w-full" style={{ height: virt.getTotalSize() }}>
          {virt.getVirtualItems().map((v) => {
            const c = items[v.index]!;
            const act = activity[c.jid];
            return (
              <div key={v.key} className="fz-chatslot absolute top-0 left-0 flex w-full items-center" style={{ height: ROW_HEIGHT, transform: `translateY(${v.start}px)` }}>
                <div className="w-full">
                  <ChatRow
                    chat={c}
                    id={rowId(c.jid)}
                    selected={c.jid === activeJid}
                    cursor={v.index === cursor}
                    activity={act ? activityText(act, c, contacts) : null}
                    minute={minute}
                    muted={isMuted(c, nowSecs)}
                    showArchived={showArchived}
                    menuOpen={c.jid === menuJid}
                    onOpen={onOpenChat}
                    onMenu={onMenu}
                  />
                </div>
              </div>
            );
          })}
        </div>
      </div>
      <Menu open={!!menu} onClose={() => setMenu(null)} at={menu?.at} items={menuItems} label={menu ? `Opções de ${menu.chat.displayName}` : undefined} width={248} />
      <Menu open={!!listMenu} onClose={() => setListMenu(null)} at={listMenu?.at} items={listItems} label="Adicionar à lista" width={240} />
    </>
  );
});
