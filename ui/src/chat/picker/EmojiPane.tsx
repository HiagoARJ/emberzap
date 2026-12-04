// Aba Emoji: categorias, busca em pt-BR, tons de pele e recentes. A grade é virtualizada por
// linhas — só as fileiras visíveis (+ uma margem) existem no DOM, por maior que seja a lista.
import { useVirtualizer } from "@tanstack/react-virtual";
import { memo, useCallback, useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  IconClose,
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
  IconUser,
  type IconComponent,
} from "@/icons";
import { cn } from "@/lib/cn";
import { applyTone, emojiDataSync, loadEmojiData, removeTones, searchEmoji, type EmojiData, type EmojiEntry, type Tone } from "./emoji";
import { columnsFor, chunk, sectionAt, sectionRows, type GridRow, type Section } from "./rows";
import { prefsVersion, readRecent, readTones, rememberEmoji, rememberTone } from "./prefs";
import { longPress, useContentWidth } from "./hooks";
import { canDrawRow, drawRow, startAtlas, useAtlasVersion } from "./glyphs";

/** Folhas de sprites na ordem das abas (Smileys primeiro, Bandeiras por último). */
export function startEmojiAtlas(data: EmojiData): void {
  const byId = new Map(data.groups.map((g) => [g.id as string, g]));
  startAtlas(TAB_ORDER.filter((id) => byId.has(id)).map((id) => byId.get(id)!.items.map((it) => it.e)));
}

export const EMOJI_CELL = 44;
const HEADER_H = 34;
/** Largura útil inicial da grade num painel de 560 px (antes da 1ª medição). */
const INITIAL_WIDTH = 536;

const TAB_ICONS: Record<string, IconComponent> = {
  recent: IconEmojiRecent,
  smileys: IconEmojiSmileys,
  people: IconUser,
  animals: IconEmojiAnimals,
  food: IconEmojiFood,
  activities: IconEmojiActivity,
  travel: IconEmojiTravel,
  objects: IconEmojiObjects,
  symbols: IconEmojiSymbols,
  flags: IconEmojiFlags,
};

/** Ordem das abas, como pedida: Recentes, Smileys, Pessoas, Animais, Comida, Atividades, Viagens, Objetos, Símbolos, Bandeiras. */
const TAB_ORDER = ["recent", "smileys", "people", "animals", "food", "activities", "travel", "objects", "symbols", "flags"];

interface Cell {
  /** O que aparece e o que é inserido (com o tom escolhido). */
  e: string;
  entry: EmojiEntry;
}

const TONE_NAMES = ["Padrão", "Pele clara", "Pele morena clara", "Pele morena", "Pele morena escura", "Pele escura"];

export interface EmojiPaneProps {
  onPick(emoji: string): void;
  /** Sobe a cada abertura do painel (relê recentes e tons se mudaram). */
  openSeq: number;
  /** Painel e aba visíveis agora. */
  visible: boolean;
}

export function EmojiPane({ onPick, openSeq, visible }: EmojiPaneProps) {
  const [data, setData] = useState<EmojiData | null>(emojiDataSync);
  useEffect(() => {
    if (!data) void loadEmojiData().then(setData);
    else startEmojiAtlas(data);
  }, [data]);
  const atlas = useAtlasVersion();

  const [recent, setRecent] = useState(readRecent);
  const [tones, setTones] = useState(readTones);
  const [seenVersion, setSeenVersion] = useState(prefsVersion);
  const [seenSeq, setSeenSeq] = useState(openSeq);
  const [query, setQuery] = useState("");
  // Ajuste durante o render (sem efeito extra): a cada nova abertura, limpa a busca e, se algo
  // foi escolhido desde a última vez, relê recentes/tons.
  if (seenSeq !== openSeq) {
    setSeenSeq(openSeq);
    if (query) setQuery("");
    if (seenVersion !== prefsVersion()) {
      setSeenVersion(prefsVersion());
      setRecent(readRecent());
      setTones(readTones());
    }
  }
  const deferred = useDeferredValue(query);
  const searching = deferred.trim().length > 0;

  const scroller = useRef<HTMLDivElement>(null);
  const width = useContentWidth(scroller, INITIAL_WIDTH);
  const cols = columnsFor(width, EMOJI_CELL, 6);

  const sections = useMemo((): Section<Cell>[] => {
    if (!data) return [];
    const show = (it: EmojiEntry): Cell => ({ e: it.tone && tones[it.e] ? applyTone(it.e, tones[it.e]!) : it.e, entry: it });
    const recents: Cell[] = [];
    for (const r of recent) {
      const entry = data.byChar.get(removeTones(r).replace(/️/g, ""));
      if (entry) recents.push({ e: r, entry });
    }
    const byId = new Map(data.groups.map((g) => [g.id as string, g]));
    return TAB_ORDER.map((id) => {
      if (id === "recent") return { id, label: "Recentes", items: recents };
      const g = byId.get(id)!;
      return { id, label: g.label, items: g.items.map(show) };
    });
  }, [data, recent, tones]);

  const results = useMemo((): Cell[] | null => {
    if (!data || !searching) return null;
    return searchEmoji(data, deferred).map((it) => ({ e: it.tone && tones[it.e] ? applyTone(it.e, tones[it.e]!) : it.e, entry: it }));
  }, [data, deferred, searching, tones]);

  const { rows, sectionStart } = useMemo(() => {
    if (results) {
      const rs: GridRow<Cell>[] = chunk(results, cols).map((items, i) => ({ kind: "cells", key: `q:${i}`, items, section: 0 }));
      return { rows: rs, sectionStart: [] as number[] };
    }
    return sectionRows(sections, cols);
  }, [results, sections, cols]);

  const [active, setActive] = useState(() => (recent.length ? 0 : 1));
  const rowsRef = useRef(rows);
  rowsRef.current = rows;
  const activeRef = useRef(active);
  activeRef.current = active;
  const jumping = useRef(false);

  const getItemKey = useCallback((i: number) => rows[i]?.key ?? i, [rows]);
  const v = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scroller.current,
    estimateSize: (i) => (rowsRef.current[i]?.kind === "header" ? HEADER_H : EMOJI_CELL),
    getItemKey,
    overscan: 3,
    initialRect: { width: INITIAL_WIDTH, height: 400 },
    onChange: (inst) => {
      if (jumping.current || rowsRef.current !== rows || results) return;
      const start = inst.range?.startIndex;
      if (start == null) return;
      // A seção "ativa" é a da linha no topo (+1 para o cabeçalho meio escondido não ganhar).
      const s = sectionAt(rowsRef.current, start + (rowsRef.current[start]?.kind === "header" ? 1 : 0));
      if (s !== activeRef.current) setActive(s);
    },
  });

  // Nova busca (ou fim dela) → volta ao topo.
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [searching, deferred]);

  const pendingJump = useRef<number | null>(null);
  useLayoutEffect(() => {
    const s = pendingJump.current;
    if (s == null || results) return;
    pendingJump.current = null;
    const idx = sectionStart[s] ?? -1;
    if (idx < 0) return;
    jumping.current = true;
    v.scrollToIndex(idx, { align: "start" });
    requestAnimationFrame(() => (jumping.current = false));
  });

  const goTo = (s: number) => {
    setActive(s);
    pendingJump.current = s;
    if (query) setQuery("");
    else {
      // Sem busca para limpar: pula já (o efeito acima roda no próximo render; force um).
      const idx = sectionStart[s] ?? -1;
      if (idx >= 0) {
        jumping.current = true;
        v.scrollToIndex(idx, { align: "start" });
        requestAnimationFrame(() => (jumping.current = false));
      }
      pendingJump.current = null;
    }
  };

  const pick = (e: string) => {
    rememberEmoji(e);
    onPick(e);
  };

  // Seletor de tom (clique longo ou botão direito num emoji que aceita tom).
  const [toneFor, setToneFor] = useState<{ base: string; x: number; y: number } | null>(null);
  const paneRef = useRef<HTMLDivElement>(null);
  const openTones = (btn: HTMLElement) => {
    const base = btn.dataset.b;
    const pane = paneRef.current;
    if (!base || !pane) return;
    const pr = pane.getBoundingClientRect();
    const br = btn.getBoundingClientRect();
    // 6 botões de 44 px + vãos e respiro: centraliza na célula sem sair do painel.
    const half = (6 * EMOJI_CELL + 5 * 2 + 8) / 2;
    const x = Math.max(half + 6, Math.min(pr.width - half - 6, br.left - pr.left + br.width / 2));
    setToneFor({ base, x, y: Math.max(EMOJI_CELL + 14, br.top - pr.top) });
  };
  const press = useMemo(() => longPress(450, openTones), []); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!toneFor) return;
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopImmediatePropagation();
        e.preventDefault();
        setToneFor(null);
      }
    };
    const down = (e: PointerEvent) => {
      if (!(e.target as Element).closest?.(".fz-xp-tones")) setToneFor(null);
    };
    window.addEventListener("keydown", key, true);
    window.addEventListener("pointerdown", down, true);
    return () => {
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("pointerdown", down, true);
    };
  }, [toneFor]);
  useEffect(() => {
    if (!visible) setToneFor(null);
  }, [visible]);

  const chooseTone = (t: Tone) => {
    if (!toneFor) return;
    const e = applyTone(toneFor.base, t);
    setTones(rememberTone(e));
    setSeenVersion(prefsVersion());
    setToneFor(null);
    pick(e);
  };

  const cellOf = (target: EventTarget | null) => (target as Element | null)?.closest?.<HTMLElement>("button[data-e]") ?? null;

  const tabs = TAB_ORDER.map((id, i) => ({ id, i, label: sections[i]?.label ?? "", Icon: TAB_ICONS[id]! })).filter(
    (t) => t.id !== "recent" || (sections[0]?.items.length ?? recent.length) > 0,
  );
  const items = v.getVirtualItems();

  return (
    <div ref={paneRef} className="fz-xp-emoji">
      <div className="fz-xp-tabs" role="tablist" aria-label="Categorias de emoji">
        {tabs.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            className={cn("fz-xp-tab", !searching && active === t.i && "is-active")}
            aria-selected={!searching && active === t.i}
            aria-label={t.label || "Recentes"}
            data-tip=""
            onClick={() => goTo(t.i)}
          >
            <t.Icon size={20} />
          </button>
        ))}
      </div>
      <SearchField value={query} onChange={setQuery} placeholder="Pesquisar emoji" onEnter={() => results?.[0] && pick(results[0].e)} />
      <div
        ref={scroller}
        className="fz-xp-scroll"
        role="grid"
        aria-label={searching ? "Resultados da busca" : "Emojis"}
        onClick={(ev) => {
          const b = cellOf(ev.target);
          if (!b || press.consume()) return;
          pick(b.dataset.e!);
        }}
        onContextMenu={(ev) => {
          const b = cellOf(ev.target);
          if (!b) return;
          ev.preventDefault();
          if (b.dataset.b) openTones(b);
        }}
        onPointerDown={(ev) => {
          const b = cellOf(ev.target);
          press.down(b?.dataset.b ? b : null, ev);
        }}
        onPointerMove={(ev) => press.move(ev)}
        onPointerUp={() => press.cancel()}
        onPointerCancel={() => press.cancel()}
        onScroll={() => toneFor && setToneFor(null)}
      >
        {!data ? (
          <div className="fz-xp-empty">Carregando emojis…</div>
        ) : results && !results.length ? (
          <div className="fz-xp-empty">Nenhum emoji encontrado</div>
        ) : (
          <div className="fz-xp-canvas" style={{ height: v.getTotalSize() }}>
            {items.map((it) => {
              const row = rows[it.index];
              return row ? <EmojiRow key={it.key} row={row} top={it.start} cols={cols} width={width} atlas={atlas} /> : null;
            })}
          </div>
        )}
      </div>
      {toneFor && (
        <div className="fz-xp-tones" role="menu" aria-label="Tom de pele" style={{ left: toneFor.x, top: toneFor.y }}>
          {TONE_NAMES.map((name, t) => {
            const e = applyTone(toneFor.base, t as Tone);
            return (
              <button key={t} type="button" role="menuitem" className="fz-xp-e" aria-label={name} data-tip="" onClick={() => chooseTone(t as Tone)}>
                {e}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

const EmojiRow = memo(function EmojiRow({
  row,
  top,
  cols,
  width,
  atlas,
}: {
  row: GridRow<Cell>;
  top: number;
  cols: number;
  width: number;
  /** Versão das folhas de sprites (redesenha quando uma seção fica pronta). */
  atlas: number;
}) {
  if (row.kind === "header") {
    return (
      <div className="fz-xp-head" style={{ transform: `translateY(${top}px)`, height: HEADER_H }} role="presentation">
        {row.label}
      </div>
    );
  }
  const glyphs = row.items.map((c) => c.e);
  // Com as folhas prontas, os botões ficam sem texto e um canvas por fileira desenha os emojis.
  const sprite = canDrawRow(glyphs);
  return (
    <div className="fz-xp-row" role="row" style={{ transform: `translateY(${top}px)`, height: EMOJI_CELL, gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
      {row.items.map((c, i) => (
        <button key={i} type="button" className="fz-xp-e" data-e={c.e} data-b={c.entry.tone ? c.entry.e : undefined} aria-label={c.entry.name} data-tip="">
          {sprite ? null : c.e}
        </button>
      ))}
      {sprite && <RowGlyphs glyphs={glyphs} width={width} colWidth={width / cols} atlas={atlas} />}
    </div>
  );
});

function RowGlyphs({ glyphs, width, colWidth, atlas }: { glyphs: string[]; width: number; colWidth: number; atlas: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const key = glyphs.join("|");
  useLayoutEffect(() => {
    if (ref.current) drawRow(ref.current, glyphs, width, EMOJI_CELL, colWidth);
    // `key` cobre o conteúdo de `glyphs`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, width, colWidth, atlas]);
  return <canvas ref={ref} className="fz-xp-glyphs" style={{ width, height: EMOJI_CELL }} aria-hidden />;
}

export function SearchField({
  value,
  onChange,
  placeholder,
  onEnter,
}: {
  value: string;
  onChange(v: string): void;
  placeholder: string;
  onEnter?: () => void;
}) {
  return (
    <label className="fz-xp-search">
      <IconSearch size={18} />
      <input
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={placeholder}
        aria-label={placeholder}
        spellCheck={false}
        onKeyDown={(e) => {
          if (e.key === "Enter" && onEnter) {
            e.preventDefault();
            onEnter();
          } else if (e.key === "Escape" && value) {
            e.preventDefault();
            e.stopPropagation();
            e.nativeEvent.stopImmediatePropagation();
            onChange("");
          }
        }}
      />
      {value && (
        <button type="button" className="fz-xp-clear" aria-label="Limpar busca" onClick={() => onChange("")}>
          <IconClose size={16} />
        </button>
      )}
    </label>
  );
}
