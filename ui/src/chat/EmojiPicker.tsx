import { useMemo, useRef, useState } from "react";
import {
  IconEmojiActivity,
  IconEmojiAnimals,
  IconEmojiFlags,
  IconEmojiFood,
  IconEmojiObjects,
  IconEmojiRecent,
  IconEmojiSmileys,
  IconEmojiSymbols,
  IconEmojiTravel,
  IconSearch,
  type IconComponent,
} from "@/icons";

const TAB_ICONS: Record<string, IconComponent> = {
  recent: IconEmojiRecent,
  smileys: IconEmojiSmileys,
  hearts: IconEmojiSymbols,
  nature: IconEmojiAnimals,
  food: IconEmojiFood,
  activity: IconEmojiActivity,
  travel: IconEmojiTravel,
  objects: IconEmojiObjects,
  flags: IconEmojiFlags,
};
import { EMOJI_CATEGORIES, searchEmoji } from "./emoji-data";
import { cx } from "./ui";

const RECENT_KEY = "ferrozap.recentEmoji";
const RECENT_MAX = 24;

function readRecent(): string[] {
  try {
    const raw = localStorage.getItem(RECENT_KEY);
    const list = raw ? (JSON.parse(raw) as unknown) : [];
    return Array.isArray(list) ? list.filter((x): x is string => typeof x === "string").slice(0, RECENT_MAX) : [];
  } catch {
    return [];
  }
}

export function rememberEmoji(emoji: string) {
  const list = [emoji, ...readRecent().filter((e) => e !== emoji)].slice(0, RECENT_MAX);
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(list));
  } catch {
    // Sem armazenamento (janela privada): a lista de recentes só não persiste.
  }
}

/** Seletor de emoji com categorias, recentes e busca. */
export function EmojiPicker({ onPick, autoFocus = true }: { onPick: (emoji: string) => void; autoFocus?: boolean }) {
  const [query, setQuery] = useState("");
  const [recent] = useState(readRecent);
  const [active, setActive] = useState(recent.length ? "recent" : EMOJI_CATEGORIES[0]!.id);
  const scroller = useRef<HTMLDivElement>(null);
  const results = useMemo(() => (query.trim() ? searchEmoji(query) : null), [query]);

  const sections = useMemo(() => {
    const base = EMOJI_CATEGORIES.map((c) => ({ id: c.id, label: c.label, icon: c.icon, emojis: c.items.map((i) => i.emoji) }));
    return recent.length ? [{ id: "recent", label: "Recentes", icon: "", emojis: recent }, ...base] : base;
  }, [recent]);

  const pick = (e: string) => {
    rememberEmoji(e);
    onPick(e);
  };

  const goTo = (id: string) => {
    setQuery("");
    setActive(id);
    requestAnimationFrame(() => {
      const el = scroller.current?.querySelector<HTMLElement>(`[data-section="${id}"]`);
      if (el && scroller.current) scroller.current.scrollTop = el.offsetTop - 4;
    });
  };

  const onScroll = () => {
    const sc = scroller.current;
    if (!sc || results) return;
    let current = sections[0]?.id ?? "";
    for (const el of sc.querySelectorAll<HTMLElement>("[data-section]")) {
      if (el.offsetTop - sc.scrollTop <= 24) current = el.dataset.section!;
    }
    if (current !== active) setActive(current);
  };

  return (
    <div className="fz-emoji">
      <div className="fz-emoji-tabs" role="tablist" aria-label="Categorias de emoji">
        {sections.map((s) => {
          const Icon = TAB_ICONS[s.id];
          return (
            <button
              key={s.id}
              type="button"
              role="tab"
              aria-selected={!results && active === s.id}
              title={s.label}
              aria-label={s.label}
              className={cx("fz-emoji-tab", !results && active === s.id && "is-active")}
              onClick={() => goTo(s.id)}
            >
              {Icon ? <Icon size={20} /> : <span className="fz-emoji-glyph">{s.icon}</span>}
            </button>
          );
        })}
      </div>
      <label className="fz-emoji-search">
        <IconSearch size={16} />
        <input
          data-autofocus={autoFocus || undefined}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Pesquisar emoji"
          aria-label="Pesquisar emoji"
          onKeyDown={(e) => {
            if (e.key === "Enter" && results?.[0]) {
              e.preventDefault();
              pick(results[0]);
            }
          }}
        />
      </label>
      <div ref={scroller} className="fz-emoji-scroll" onScroll={onScroll}>
        {results ? (
          results.length ? (
            <div className="fz-emoji-grid">
              {results.map((e) => (
                <EmojiCell key={e} emoji={e} onPick={pick} />
              ))}
            </div>
          ) : (
            <div className="px-3 py-8 text-center text-sm text-muted">Nenhum emoji encontrado</div>
          )
        ) : (
          sections.map((s) => (
            <section key={s.id} data-section={s.id} aria-label={s.label}>
              <h3 className="fz-emoji-heading">{s.label}</h3>
              <div className="fz-emoji-grid">
                {s.emojis.map((e) => (
                  <EmojiCell key={e} emoji={e} onPick={pick} />
                ))}
              </div>
            </section>
          ))
        )}
      </div>
    </div>
  );
}

function EmojiCell({ emoji, onPick }: { emoji: string; onPick: (e: string) => void }) {
  return (
    <button type="button" className="fz-emoji-cell" onClick={() => onPick(emoji)} aria-label={emoji} title={emoji}>
      <span className="fz-emoji-glyph">{emoji}</span>
    </button>
  );
}
