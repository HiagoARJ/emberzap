// Aba GIF: mosaico (2–3 colunas) dos GIFs recentes, busca local. Virtualizado com "lanes" do
// react-virtual: cada coluna é uma pista, e só os cartões visíveis existem no DOM.
import { useVirtualizer } from "@tanstack/react-virtual";
import { memo, useCallback, useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { Spinner } from "@/components";
import type { Jid, MessageKey, PickerMediaItem } from "@/lib/types";
import { pickerBackend } from "./backend";
import { emojiDataSync, loadEmojiData, removeTones, searchEmoji } from "./emoji";
import { SearchField } from "./EmojiPane";
import { GifArt } from "./media";
import { mosaicHeight } from "./rows";
import { loadList, markUsed, useList } from "./store";
import { useContentWidth } from "./hooks";

const GAP = 6;
const INITIAL_WIDTH = 536;

const plain = (e: string) => removeTones(e).replace(/️/g, "");

/** Busca local: legenda/nome do arquivo, ou emojis associados cujo nome casa com o termo. */
export function filterGifs(items: readonly PickerMediaItem[], query: string): PickerMediaItem[] {
  const q = query.trim().toLowerCase();
  if (!q) return [...items];
  const data = emojiDataSync();
  const wanted = new Set<string>();
  if (data) for (const e of searchEmoji(data, q, 400)) wanted.add(plain(e.e));
  return items.filter(
    (it) =>
      (it.media.caption ?? "").toLowerCase().includes(q) ||
      (it.media.fileName ?? "").toLowerCase().includes(q) ||
      it.emojis.some((e) => wanted.has(plain(e)) || q.includes(e)),
  );
}

export interface GifPaneProps {
  chat: Jid;
  quoted: MessageKey | null;
  onClose(): void;
  openSeq: number;
  visible: boolean;
}

export function GifPane({ chat, quoted, onClose, openSeq, visible }: GifPaneProps) {
  const [query, setQuery] = useState("");
  const [seenSeq, setSeenSeq] = useState(openSeq);
  if (seenSeq !== openSeq) {
    setSeenSeq(openSeq);
    if (query) setQuery("");
  }
  const deferred = useDeferredValue(query);
  const list = useList("recentGifs");
  useEffect(() => {
    if (visible) loadList("recentGifs");
  }, [visible]);
  useEffect(() => {
    if (deferred) void loadEmojiData();
  }, [deferred]);

  const items = useMemo(() => filterGifs(list.items ?? [], deferred), [list.items, deferred]);

  const scroller = useRef<HTMLDivElement>(null);
  const width = useContentWidth(scroller, INITIAL_WIDTH);
  const lanes = width < 420 ? 2 : 3;
  const laneW = Math.floor((width - GAP * (lanes - 1)) / lanes);

  const getItemKey = useCallback((i: number) => items[i]?.id ?? i, [items]);
  const v = useVirtualizer({
    count: items.length,
    lanes,
    getScrollElement: () => scroller.current,
    estimateSize: (i) => mosaicHeight(laneW, items[i]?.media.width ?? null, items[i]?.media.height ?? null) + GAP,
    getItemKey,
    overscan: 4,
    initialRect: { width: INITIAL_WIDTH, height: 400 },
  });
  useEffect(() => {
    v.measure();
  }, [laneW, lanes, v]);
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [deferred]);

  const [hover, setHover] = useState<string | null>(null);
  useEffect(() => {
    if (!visible) setHover(null);
  }, [visible]);

  const byId = useMemo(() => new Map(items.map((it) => [it.id, it])), [items]);
  const send = (item: PickerMediaItem) => {
    onClose();
    pickerBackend.api.sendPickerMedia(chat, item.id, quoted).then(
      () => markUsed(item),
      (e: unknown) => toast.error(`Não foi possível enviar o GIF: ${e instanceof Error ? e.message : String(e)}`),
    );
  };
  const target = (t: EventTarget | null) => (t as Element | null)?.closest?.<HTMLElement>("[data-id]") ?? null;

  return (
    <div className="fz-xp-gif">
      <SearchField value={query} onChange={setQuery} placeholder="Pesquisar GIFs" onEnter={() => items[0] && send(items[0])} />
      <p className="fz-xp-hint">A busca no GIPHY não está disponível no EmberZap</p>
      <div
        ref={scroller}
        className="fz-xp-scroll"
        role="grid"
        aria-label="GIFs"
        onPointerOver={(e) => {
          const id = target(e.target)?.dataset.id ?? null;
          if (id !== hover) setHover(id);
        }}
        onPointerLeave={() => setHover(null)}
        onClick={(e) => {
          const item = byId.get(target(e.target)?.dataset.id ?? "");
          if (item) send(item);
        }}
      >
        {list.items == null && list.loading ? (
          <div className="fz-xp-empty">
            <Spinner />
          </div>
        ) : list.error && !list.items ? (
          <div className="fz-xp-empty">
            Não foi possível carregar os GIFs.
            <button type="button" className="fz-xp-link" onClick={() => loadList("recentGifs", true)}>
              Tentar de novo
            </button>
          </div>
        ) : !items.length ? (
          <div className="fz-xp-note">{deferred ? "Nenhum GIF encontrado" : "Os GIFs que você enviar ou receber aparecem aqui."}</div>
        ) : (
          <div className="fz-xp-canvas" style={{ height: v.getTotalSize() }}>
            {v.getVirtualItems().map((vi) => {
              const it = items[vi.index];
              if (!it) return null;
              return (
                <GifCard
                  key={vi.key}
                  item={it}
                  x={vi.lane * (laneW + GAP)}
                  y={vi.start}
                  w={laneW}
                  h={vi.size - GAP}
                  playing={hover === it.id}
                />
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}

const GifCard = memo(function GifCard({ item, x, y, w, h, playing }: { item: PickerMediaItem; x: number; y: number; w: number; h: number; playing: boolean }) {
  return (
    <button
      type="button"
      className="fz-xp-gifcard"
      data-id={item.id}
      aria-label={item.media.caption ?? (item.emojis.length ? `GIF ${item.emojis.slice(0, 3).join(" ")}` : "GIF")}
      style={{ transform: `translate(${x}px, ${y}px)`, width: w, height: h }}
    >
      <GifArt media={item.media} playing={playing} />
    </button>
  );
});
