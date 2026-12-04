// Aba "Mídias": grade de quadrados virtualizada por linhas. Só as linhas visíveis (e algumas de
// folga) existem no DOM; cada célula é memorizada e só redesenha quando o próprio item ou a
// própria seleção mudam.
import { useVirtualizer } from "@tanstack/react-virtual";
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import { IconCheck, IconImage, IconSticker, IconVideo } from "@/icons";
import { cn } from "@/lib/cn";
import { formatDuration } from "@/lib/format";
import type { GalleryItem } from "@/lib/types";
import { gridColumns, gridRows, groupByMonth, itemId, type Selection } from "./model";

const HEADER_H = 44;

export interface MediaGridProps {
  items: readonly GalleryItem[];
  selection: Selection;
  selecting: boolean;
  loadingMore: boolean;
  done: boolean;
  onLoadMore: () => void;
  onActivate: (index: number, e: MouseEvent) => void;
}

export function MediaGrid({ items, selection, selecting, loadingMore, done, onLoadMore, onActivate }: MediaGridProps) {
  const scroller = useRef<HTMLDivElement>(null);
  const width = useWidth(scroller);
  const cols = gridColumns(width);
  const cell = width ? width / cols : 0;
  const rows = useMemo(() => gridRows(groupByMonth(items), cols), [items, cols]);

  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scroller.current,
    estimateSize: (i) => (rows[i]?.kind === "header" ? HEADER_H : cell),
    getItemKey: (i) => rows[i]?.key ?? i,
    overscan: 3,
  });

  // Tamanhos são exatos (nada é medido no DOM); quando a largura muda, refaz as posições.
  useLayoutEffect(() => virtualizer.measure(), [virtualizer, cell, rows]);

  const virtualRows = virtualizer.getVirtualItems();
  const lastIndex = virtualRows.at(-1)?.index ?? -1;
  useEffect(() => {
    if (!done && rows.length && lastIndex >= rows.length - 8) onLoadMore();
  }, [lastIndex, rows.length, done, onLoadMore]);

  const activate = useRef(onActivate);
  activate.current = onActivate;
  const onCell = useRef((index: number, e: MouseEvent) => activate.current(index, e)).current;

  return (
    <div ref={scroller} className="fz-media-scroll" data-testid="media-grid">
      <div style={{ height: virtualizer.getTotalSize() + (loadingMore ? 56 : 0), position: "relative" }}>
        {cell > 0 &&
          virtualRows.map((v) => {
            const row = rows[v.index]!;
            return (
              <div key={v.key} className="fz-media-row" style={{ transform: `translateY(${v.start}px)`, height: v.size }}>
                {row.kind === "header" ? (
                  <div className="fz-media-month">{row.label}</div>
                ) : (
                  Array.from({ length: row.count }, (_, k) => {
                    const index = row.start + k;
                    const it = items[index]!;
                    return (
                      <Cell key={itemId(it.key)} item={it} index={index} size={100 / cols} selected={selection.has(itemId(it.key))} selecting={selecting} onActivate={onCell} />
                    );
                  })
                )}
              </div>
            );
          })}
        {loadingMore && <div className="fz-media-more" style={{ top: virtualizer.getTotalSize() }}><span className="fz-media-dots" /></div>}
      </div>
    </div>
  );
}

/** Esqueleto da primeira página: alguns quadrados piscando no lugar da grade. */
export function MediaGridSkeleton() {
  const ref = useRef<HTMLDivElement>(null);
  const width = useWidth(ref);
  const cols = gridColumns(width);
  return (
    <div ref={ref} className="fz-media-scroll" aria-busy="true" aria-label="Carregando mídias">
      <div className="fz-media-month">
        <span className="fz-skeleton inline-block h-3.5 w-24 rounded" />
      </div>
      <div className="grid" style={{ gridTemplateColumns: `repeat(${cols}, 1fr)` }}>
        {Array.from({ length: cols * 3 }, (_, i) => (
          <div key={i} className="fz-skeleton aspect-square" style={{ outline: "1px solid var(--panel)", outlineOffset: -1, opacity: 1 - i * 0.04 }} />
        ))}
      </div>
    </div>
  );
}

interface CellProps {
  item: GalleryItem;
  index: number;
  /** Largura em % da linha. */
  size: number;
  selected: boolean;
  selecting: boolean;
  onActivate: (index: number, e: MouseEvent) => void;
}

/** Miniatura que dá para pôr num `<img>`: o arquivo baixado só serve se for imagem. */
export function thumbOf(item: GalleryItem): string | null {
  const m = item.media;
  if (!m) return null;
  if ((m.kind === "image" || m.kind === "sticker") && m.localUrl) return m.localUrl;
  return m.thumbnail;
}

const Cell = memo(function Cell({ item, index, size, selected, selecting, onActivate }: CellProps) {
  const m = item.media!;
  const src = thumbOf(item);
  const [broken, setBroken] = useState(false);
  const Fallback = m.kind === "video" || m.kind === "gif" ? IconVideo : m.kind === "sticker" ? IconSticker : IconImage;
  const label = `${m.kind === "video" ? "Vídeo" : m.kind === "gif" ? "GIF" : m.kind === "sticker" ? "Figurinha" : "Foto"} de ${item.senderName}${m.caption ? `: ${m.caption}` : ""}`;
  return (
    <button
      type="button"
      className={cn("fz-media-cell", m.kind === "sticker" && "is-sticker", selected && "is-selected")}
      style={{ width: `${size}%` }}
      aria-label={label}
      aria-pressed={selecting ? selected : undefined}
      data-kind={m.kind}
      onClick={(e) => onActivate(index, e)}
    >
      {src && !broken ? (
        <img src={src} alt="" draggable={false} loading="lazy" decoding="async" onError={() => setBroken(true)} />
      ) : (
        <span className="fz-media-fallback">
          <Fallback size={28} />
        </span>
      )}
      <span className="fz-media-shade">
        {m.kind === "gif" && <span className="fz-gallery-badge">GIF</span>}
        {m.kind === "video" && (
          <span className="fz-gallery-badge is-video">
            <IconVideo size={15} />
            {m.durationSecs != null && formatDuration(m.durationSecs)}
          </span>
        )}
        <span className="fz-media-sender">{item.senderName}</span>
      </span>
      {selecting && (
        <span className="fz-media-check" aria-hidden>
          {selected && <IconCheck size={14} strokeWidth={3} />}
        </span>
      )}
    </button>
  );
});

/** Largura interna do elemento (sem a barra de rolagem), atualizada no redimensionamento. */
export function useWidth(ref: React.RefObject<HTMLElement | null>): number {
  const [w, setW] = useState(0);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    setW(el.clientWidth);
    const ro = new ResizeObserver(() => setW(el.clientWidth));
    ro.observe(el);
    return () => ro.disconnect();
  }, [ref]);
  return w;
}
