/**
 * Painel esquerdo da seção Ligações, no modelo do WhatsApp Desktop: título + nova ligação, busca,
 * "Favoritos" (de `settings.favoriteCallContacts`) e "Recentes" (histórico agrupado). Clicar numa
 * linha abre os detalhes na área da direita (`CallsHome`).
 *
 *   <CallsPanel onOpenChat={(jid) => …} />
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { Avatar } from "@/components/Avatar";
import { IconButton } from "@/components/Button";
import { TextField } from "@/components/controls";
import { Menu, type MenuEntry } from "@/components/Menu";
import { ConfirmModal } from "@/components/Modal";
import { Spinner } from "@/components/Spinner";
import { Tooltip } from "@/components/Tooltip";
import { IconAddContact, IconCall, IconChats, IconClearChat, IconInfo, IconMenu, IconSearch, IconStar, IconStarFilled, IconVideoCall } from "@/icons";
import { cn } from "@/lib/cn";
import { matchesQuery } from "@/lib/format";
import type { Jid } from "@/lib/types";
import { useSettings } from "@/stores/settings";
import { backend } from "./backend";
import { formatCallTime, type CallGroup } from "./logic";
import { clearHistory, peerInfo, placeCall, setFavorite, useCallsStore } from "./store";
import { CallKindLine, ContactPicker, PhonePlus } from "./ui";

export interface CallsPanelProps {
  onOpenChat(jid: Jid): void;
}

/** Recarrega o histórico quando o backend avisa (`callsChanged`); usado pelo painel. */
function useCallsSync() {
  useEffect(() => {
    const s = useCallsStore.getState();
    void s.load();
    if (!s.contactsLoaded) void s.loadContacts();
    let off: (() => void) | null = null;
    let dead = false;
    void backend
      .onBackendEvent((ev) => {
        if (ev.type === "callsChanged") void useCallsStore.getState().load();
        else if (ev.type === "contactsChanged") void useCallsStore.getState().loadContacts();
      })
      .then((f) => (dead ? f() : (off = f)))
      .catch(() => undefined);
    return () => {
      dead = true;
      off?.();
    };
  }, []);
}

/** Minuto atual, para "21:39" virar "Ontem" sem recarregar. */
function useMinute() {
  const [m, setM] = useState(() => Math.floor(Date.now() / 60_000));
  useEffect(() => {
    const id = setInterval(() => setM(Math.floor(Date.now() / 60_000)), 15_000);
    return () => clearInterval(id);
  }, []);
  return m;
}

type MenuState = { at: { x: number; y: number }; jid: Jid; group: CallGroup | null } | null;

export function CallsPanel({ onOpenChat }: CallsPanelProps) {
  useCallsSync();
  const minute = useMinute();
  const groups = useCallsStore((s) => s.groups);
  const calls = useCallsStore((s) => s.calls);
  const loaded = useCallsStore((s) => s.loaded);
  const contacts = useCallsStore((s) => s.contacts);
  const selected = useCallsStore((s) => s.selected);
  const placing = useCallsStore((s) => s.placing);
  const favorites = useSettings((s) => s.settings.favoriteCallContacts);
  const [query, setQuery] = useState("");
  const [picker, setPicker] = useState<"call" | "favorite" | null>(null);
  const [mainMenu, setMainMenu] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [menu, setMenu] = useState<MenuState>(null);
  const menuBtn = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    useCallsStore.getState().setOpenChat(onOpenChat);
    return () => useCallsStore.getState().setOpenChat(null);
  }, [onOpenChat]);

  const favRows = useMemo(
    () => favorites.map((jid) => ({ jid, ...peerInfo(jid, contacts, calls) })).filter((f) => matchesQuery(f.name, f.jid, query)),
    [favorites, contacts, calls, query],
  );
  const recent = useMemo(() => groups.filter((g) => matchesQuery(g.peerName, g.peer, query)), [groups, query]);
  const now = new Date(minute * 60_000);

  const openMenu = (at: { x: number; y: number }, jid: Jid, group: CallGroup | null) => setMenu({ at, jid, group });
  const menuItems = (m: NonNullable<MenuState>): MenuEntry[] => {
    const fav = favorites.includes(m.jid);
    const items: MenuEntry[] = [
      { label: "Ligação de voz", icon: IconCall, onSelect: () => void placeCall(m.jid) },
      { label: "Ligação de vídeo", icon: IconVideoCall, disabled: true, note: "indisponível", onSelect: () => undefined },
      { label: "Conversar", icon: IconChats, onSelect: () => onOpenChat(m.jid) },
      fav
        ? { label: "Remover dos favoritos", icon: IconStar, onSelect: () => void setFavorite(m.jid, false) }
        : { label: "Adicionar aos favoritos", icon: IconStarFilled, onSelect: () => void setFavorite(m.jid, true) },
    ];
    if (m.group) {
      items.push({ label: "Ver detalhes", icon: IconInfo, onSelect: () => useCallsStore.getState().select(m.group!.id) });
      items.push("sep", { label: "Limpar histórico de ligações", icon: IconClearChat, danger: true, onSelect: () => setConfirmClear(true) });
    }
    return items;
  };

  const empty = loaded && groups.length === 0;
  const noResults = query.trim() !== "" && favRows.length === 0 && recent.length === 0;

  return (
    <section aria-label="Ligações" className="flex h-full min-h-0 w-full min-w-0 flex-col">
      <div className="flex h-[60px] shrink-0 items-center gap-2 pr-3 pl-5">
        <h1 className="min-w-0 flex-1 truncate text-[22px] font-bold tracking-[-0.2px] text-fg">Ligações</h1>
        <Tooltip content="Nova ligação" side="bottom">
          <button
            type="button"
            aria-label="Nova ligação"
            onClick={() => setPicker("call")}
            className="flex h-10 w-10 cursor-pointer items-center justify-center rounded-full bg-accent text-on-accent shadow-[0_6px_18px_-10px_var(--accent)] transition-[filter] hover:brightness-110 active:scale-95"
          >
            <PhonePlus size={19} />
          </button>
        </Tooltip>
        <IconButton
          ref={menuBtn}
          icon={IconMenu}
          label="Mais opções"
          size={38}
          active={mainMenu}
          aria-haspopup="menu"
          aria-expanded={mainMenu}
          onClick={() => setMainMenu((v) => !v)}
        />
        <Menu
          open={mainMenu}
          onClose={() => setMainMenu(false)}
          anchor={menuBtn.current}
          label="Mais opções"
          width={260}
          items={[{ label: "Limpar histórico de ligações", icon: IconClearChat, danger: true, disabled: groups.length === 0, onSelect: () => setConfirmClear(true) }]}
        />
      </div>

      <div className="shrink-0 px-3 pb-2">
        <TextField
          value={query}
          onChange={setQuery}
          onClear={() => setQuery("")}
          icon={IconSearch}
          placeholder="Pesquisar nome ou número"
          aria-label="Pesquisar ligações"
          spellCheck={false}
          autoComplete="off"
          className="h-10 rounded-full! px-4"
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              if (query) {
                e.preventDefault();
                setQuery("");
              } else e.currentTarget.blur();
            }
          }}
        />
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto pb-3">
        {(favRows.length > 0 || !query) && (
          <>
            <h2 className="px-5 pt-3 pb-2 text-[16px] font-bold text-fg">Favoritos</h2>
            <ul aria-label="Favoritos">
              {favRows.map((f) => (
                <li key={f.jid}>
                  <div
                    onContextMenu={(e) => {
                      e.preventDefault();
                      openMenu({ x: e.clientX, y: e.clientY }, f.jid, null);
                    }}
                    className="group mx-2 flex h-[64px] items-center gap-3 rounded-xl px-2.5 transition-colors hover:bg-surface-hover"
                  >
                    <Avatar jid={f.jid} name={f.name} url={f.avatarUrl} size={45} />
                    <span className="min-w-0 flex-1 truncate text-[16px] text-fg">{f.name}</span>
                    <IconButton
                      icon={IconCall}
                      label={`Ligar para ${f.name}`}
                      size={38}
                      tone="accent"
                      disabled={placing !== null}
                      onClick={() => void placeCall(f.jid)}
                    />
                  </div>
                </li>
              ))}
              {!query && (
                <li>
                  <button
                    type="button"
                    onClick={() => setPicker("favorite")}
                    className="mx-2 flex h-[64px] w-[calc(100%-16px)] cursor-pointer items-center gap-3 rounded-xl px-2.5 text-left transition-colors hover:bg-surface-hover"
                  >
                    <span className="flex h-[45px] w-[45px] shrink-0 items-center justify-center rounded-full bg-accent text-on-accent">
                      <IconAddContact size={21} />
                    </span>
                    <span className="min-w-0 flex-1 truncate text-[16px] text-fg">Adicionar favorito</span>
                  </button>
                </li>
              )}
            </ul>
          </>
        )}

        {(recent.length > 0 || !query) && <h2 className="px-5 pt-4 pb-2 text-[16px] font-bold text-fg">Recentes</h2>}
        {!loaded ? (
          <div className="flex justify-center py-8 text-muted">
            <Spinner size={22} />
          </div>
        ) : empty && !query ? (
          <p className="px-5 py-6 text-center text-sm text-muted">Nenhuma ligação ainda. Use o botão verde lá em cima para ligar para alguém.</p>
        ) : (
          <ul role="listbox" aria-label="Ligações recentes">
            {recent.map((g) => (
              <RecentRow
                key={g.id}
                group={g}
                selected={selected === g.id}
                time={formatCallTime(g.timestamp, now)}
                onOpen={() => useCallsStore.getState().select(selected === g.id ? null : g.id)}
                onMenu={(at) => openMenu(at, g.peer, g)}
              />
            ))}
          </ul>
        )}
        {noResults && <p className="px-5 py-8 text-center text-sm text-muted">Nenhum resultado para “{query.trim()}”.</p>}

        <p className="mx-5 mt-5 flex items-start gap-2 text-[12.5px] leading-snug text-muted">
          <IconInfo size={15} className="mt-px shrink-0" />
          <span>Ligações de voz no EmberZap são experimentais. Ligações de vídeo ainda não são suportadas.</span>
        </p>
      </div>

      <Menu open={menu !== null} onClose={() => setMenu(null)} at={menu?.at ?? null} items={menu ? menuItems(menu) : []} label="Opções da ligação" width={250} />

      <ContactPicker
        open={picker === "call"}
        onClose={() => setPicker(null)}
        title="Nova ligação"
        actionLabel="Ligar para"
        actionIcon={IconCall}
        onPick={(jid) => void placeCall(jid)}
      />
      <ContactPicker
        open={picker === "favorite"}
        onClose={() => setPicker(null)}
        title="Adicionar favorito"
        actionLabel="Adicionar"
        actionIcon={IconAddContact}
        exclude={favorites}
        onPick={(jid) => void setFavorite(jid, true)}
      />
      <ConfirmModal
        open={confirmClear}
        onClose={() => setConfirmClear(false)}
        onConfirm={() => {
          setConfirmClear(false);
          void clearHistory();
        }}
        title="Limpar histórico de ligações?"
        description="Todas as ligações da lista Recentes serão apagadas deste computador. Os favoritos continuam."
        confirmLabel="Limpar histórico"
        danger
      />
    </section>
  );
}

function RecentRow({ group, selected, time, onOpen, onMenu }: { group: CallGroup; selected: boolean; time: string; onOpen: () => void; onMenu: (at: { x: number; y: number }) => void }) {
  return (
    <li
      role="option"
      aria-selected={selected}
      tabIndex={0}
      onClick={onOpen}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onOpen();
        } else if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
          e.preventDefault();
          const r = e.currentTarget.getBoundingClientRect();
          onMenu({ x: r.left + 60, y: r.top + r.height / 2 });
        }
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu({ x: e.clientX, y: e.clientY });
      }}
      className={cn(
        "mx-2 flex h-[68px] cursor-pointer items-center gap-3 rounded-xl px-2.5 transition-colors outline-none focus-visible:ring-2 focus-visible:ring-accent/70",
        selected ? "bg-surface-selected" : "hover:bg-surface-hover",
      )}
    >
      <Avatar jid={group.peer} name={group.peerName} url={group.avatarUrl} size={49} />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="truncate text-[16px] leading-tight text-fg">{group.peerName}</span>
        <CallKindLine kind={group.kind} video={group.video} count={group.count} />
      </div>
      <span className="shrink-0 self-start pt-[15px] text-xs text-muted tabular-nums">{time}</span>
    </li>
  );
}
