/**
 * Chips de filtro da lista: Tudo · Não lidas · Favoritas · ▾ (Grupos, Canais, Contatos, as listas
 * do usuário, "Nova lista…" e "Gerenciar listas…").
 * Desligado = contorno; ligado = fundo verde escuro e texto verde claro. Escolher um filtro do
 * "▾" mostra o chip dele (ligado) antes da seta.
 */
import { useEffect, useRef, useState } from "react";
import { Menu, type MenuEntry } from "@/components/Menu";
import { IconAdd, IconLabel, IconSettings } from "@/icons";
import { cn } from "@/lib/cn";
import type { ChatList } from "@/lib/types";
import { listFilter, listIdOf, useChats, type ChatFilter } from "@/stores/chats";
import { useUi } from "@/stores/ui";

const MAIN: { value: ChatFilter; label: string }[] = [
  { value: "all", label: "Tudo" },
  { value: "unread", label: "Não lidas" },
  { value: "favorites", label: "Favoritas" },
];

export const MORE_FILTERS: { value: ChatFilter; label: string }[] = [
  { value: "groups", label: "Grupos" },
  { value: "channels", label: "Canais" },
  { value: "contacts", label: "Contatos" },
];

const FIXED_LABEL: Record<string, string> = {
  all: "Tudo",
  unread: "Não lidas",
  favorites: "Favoritas",
  groups: "Grupos",
  channels: "Canais",
  contacts: "Contatos",
};

/** Rótulo do filtro (as listas do usuário pelo nome). */
export function filterLabel(filter: ChatFilter, lists: readonly ChatList[]): string {
  const id = listIdOf(filter);
  if (id === null) return FIXED_LABEL[filter] ?? filter;
  return lists.find((l) => l.id === id)?.name ?? "Lista";
}

const chip = "flex h-8 shrink-0 items-center justify-center rounded-full border text-[14px] font-medium transition-colors";
const off = "border-chip-border text-muted hover:bg-row-hover hover:text-fg";
const on = "border-transparent bg-chip-on text-chip-on-text";

export function FilterChips() {
  const filter = useUi((s) => s.filter);
  const setFilter = useUi((s) => s.setFilter);
  const lists = useChats((s) => s.lists);
  const [open, setOpen] = useState(false);
  const more = useRef<HTMLButtonElement>(null);
  const extra = !MAIN.some((f) => f.value === filter) ? filterLabel(filter, lists) : null;

  // Lista apagada enquanto filtrava: volta para "Tudo".
  const listId = listIdOf(filter);
  const gone = listId !== null && lists.length > 0 && !lists.some((l) => l.id === listId);
  useEffect(() => {
    if (gone) setFilter("all");
  }, [gone, setFilter]);

  const items: MenuEntry[] = [
    ...MORE_FILTERS.map((f) => ({ label: f.label, checked: filter === f.value, onSelect: () => setFilter(f.value) })),
    "sep",
    ...(lists.length ? [{ section: "Listas" } as MenuEntry] : []),
    ...lists.map((l) => ({
      label: (
        <span className="flex items-center gap-2">
          {l.color && <span className="h-2.5 w-2.5 shrink-0 rounded-full" style={{ background: l.color }} />}
          <span className="truncate">{l.name}</span>
          <span className="text-[12px] text-muted">{l.chatCount}</span>
        </span>
      ),
      checked: filter === listFilter(l.id),
      onSelect: () => setFilter(listFilter(l.id)),
    })),
    { label: "Nova lista…", icon: IconAdd, onSelect: () => useUi.getState().openListsDialog({ create: true }) },
    { label: "Gerenciar listas…", icon: lists.length ? IconSettings : IconLabel, onSelect: () => useUi.getState().openListsDialog() },
  ];

  return (
    <div role="radiogroup" aria-label="Filtrar conversas" className={cn("mt-2.5 flex shrink-0 overflow-hidden px-5", extra ? "gap-2" : "gap-[11px]")}>
      {MAIN.map((f) => {
        const sel = f.value === filter;
        return (
          <button key={f.value} type="button" role="radio" aria-checked={sel} onClick={() => setFilter(f.value)} className={cn(chip, "px-[11px]", sel ? on : off)}>
            {f.label}
          </button>
        );
      })}
      {/* Filtro do "▾" ligado: o próprio chip da seta mostra o nome dele (como no WhatsApp). */}
      <button
        ref={more}
        type="button"
        aria-label={extra ? `Filtro: ${extra}. Mais filtros e listas` : "Mais filtros e listas"}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className={cn(
          extra ? chip.replace("shrink-0", "shrink") : chip,
          extra ? cn("min-w-0 gap-1.5 px-[10px]", on) : cn("w-8", open ? "border-transparent bg-row-selected text-fg" : off),
        )}
      >
        {extra && <span className="min-w-0 truncate">{extra}</span>}
        <svg width="10" height="6" viewBox="0 0 10 6" aria-hidden className="shrink-0">
          <path d="M0.5 0.5h9L5 5.5z" fill="currentColor" stroke="currentColor" strokeLinejoin="round" />
        </svg>
      </button>
      <Menu open={open} onClose={() => setOpen(false)} anchor={more.current} align="start" items={items} label="Mais filtros e listas" width={230} />
    </div>
  );
}
