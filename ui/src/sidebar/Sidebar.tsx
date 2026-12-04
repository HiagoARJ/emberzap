/**
 * Painel "Conversas" (seção padrão do trilho): cabeçalho, faixa de conexão, busca, chips e a lista.
 * No modo "nova conversa" (botão verde / Ctrl+N) a mesma busca lista os contatos e aceita um número.
 *
 * A busca filtra com `useDeferredValue`: o campo responde na hora e a lista acompanha quando der.
 */
import { useDeferredValue, useEffect, useMemo, useRef } from "react";
import { IconSearch, IconStar } from "@/icons";
import { filterChats, useChats } from "@/stores/chats";
import { useSettings } from "@/stores/settings";
import { useUi } from "@/stores/ui";
import { ChatList, type ChatListHandle } from "./ChatList";
import { ConnectionBanner } from "./ConnectionBanner";
import { Empty, SkeletonList } from "./Empty";
import { FilterChips, filterLabel } from "./FilterChips";
import { NewChatList, type NewChatListHandle } from "./NewChatList";
import { PanelHeader } from "./PanelHeader";
import { SearchBar } from "./SearchBar";
import { SidebarHeader } from "./SidebarHeader";

/** Ctrl+F foca o campo de busca do painel montado. */
export function useSearchShortcut(ref: React.RefObject<HTMLInputElement | null>) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== "f") return;
      if (document.querySelector('[aria-modal="true"]')) return;
      // Dentro da conversa, Ctrl+F é a busca da conversa (o painel dela trata).
      if ((e.target as HTMLElement | null)?.closest?.("main")) return;
      e.preventDefault();
      ref.current?.focus();
      ref.current?.select();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [ref]);
}

function ChatsList() {
  const chats = useChats((s) => s.chats);
  const loaded = useChats((s) => s.loaded);
  const query = useUi((s) => s.query);
  const filter = useUi((s) => s.filter);
  const favoriteList = useSettings((s) => s.settings.favoriteChats);
  const lists = useChats((s) => s.lists);
  const deferredQuery = useDeferredValue(query);
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<ChatListHandle>(null);
  useSearchShortcut(searchRef);

  const searching = deferredQuery.trim() !== "";
  const favorites = useMemo(() => new Set(favoriteList), [favoriteList]);

  const items = useMemo(
    () =>
      filterChats(chats, {
        query: deferredQuery,
        filter,
        // A busca acha também as arquivadas, como no WhatsApp.
        archived: searching ? null : false,
        favorites,
      }),
    [chats, deferredQuery, filter, searching, favorites],
  );

  let empty: React.ReactNode = null;
  if (loaded && items.length === 0) {
    if (searching) empty = <Empty icon={IconSearch} title="Nenhuma conversa encontrada" text={`Nada corresponde a “${deferredQuery.trim()}”.`} />;
    else if (filter === "unread") empty = <Empty icon={IconSearch} title="Nenhuma conversa não lida" text="Você está em dia." />;
    else if (filter === "favorites") empty = <Empty icon={IconStar} title="Nenhuma favorita ainda" text="Clique com o botão direito numa conversa › Adicionar às Favoritas." />;
    else if (filter !== "all") empty = <Empty icon={IconSearch} title={`Nada em “${filterLabel(filter, lists)}”`} />;
    else empty = <Empty icon={IconSearch} title="Nenhuma conversa ainda" text="As conversas aparecem aqui assim que a sincronização terminar." />;
  }

  return (
    <>
      <SearchBar inputRef={searchRef} onArrowDown={() => listRef.current?.focusFirst()} onEnter={() => listRef.current?.openFirst()} />
      <FilterChips />
      <div className="mt-2.5 flex min-h-0 flex-1 flex-col">
        {!loaded ? (
          <SkeletonList />
        ) : empty ? (
          empty
        ) : (
          <ChatList
            ref={listRef}
            items={items}
            label={searching ? "Resultados da busca" : `Conversas — ${filterLabel(filter, lists)}`}
            showArchived={searching}
            onEscape={() => searchRef.current?.focus()}
          />
        )}
      </div>
    </>
  );
}

function NewChat() {
  const forDoc = useUi((s) => s.newChatFor === "document");
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<NewChatListHandle>(null);
  useSearchShortcut(searchRef);
  useEffect(() => {
    const t = setTimeout(() => searchRef.current?.focus(), 30);
    return () => clearTimeout(t);
  }, []);
  const back = () => useUi.getState().setNewChat(false);
  return (
    <>
      <PanelHeader title={forDoc ? "Enviar documento para…" : "Nova conversa"} onBack={back} />
      <SearchBar
        inputRef={searchRef}
        placeholder="Pesquisar nome ou número"
        onArrowDown={() => listRef.current?.focusFirst()}
        onEnter={() => listRef.current?.openFirst()}
        onEscapeEmpty={back}
      />
      <div className="mt-3 flex min-h-0 flex-1 flex-col">
        <NewChatList ref={listRef} onEscape={() => searchRef.current?.focus()} />
      </div>
    </>
  );
}

export function Sidebar() {
  const newChat = useUi((s) => s.newChat);
  return newChat ? (
    <NewChat />
  ) : (
    <>
      <SidebarHeader />
      <ConnectionBanner />
      <ChatsList />
    </>
  );
}
