// Abas "Documentos" e "Links": listas virtualizadas com separador por mês (menos quando a ordem é
// por tamanho). Linhas de altura fixa — nada é medido no DOM.
import { useVirtualizer } from "@tanstack/react-virtual";
import { memo, useEffect, useMemo, useRef, type MouseEvent } from "react";
import { IconCheck, IconDownload, IconExternal, IconFolder, IconLink, type IconComponent } from "@/icons";
import { Spinner } from "@/components";
import { cn } from "@/lib/cn";
import { avatarColor, formatBytes, formatChatTime } from "@/lib/format";
import type { GalleryItem } from "@/lib/types";
import { docBadge, domainOf, listRows, type Selection } from "./model";

const HEADER_H = 44;

interface ListProps {
  items: readonly GalleryItem[];
  selection: Selection;
  selecting: boolean;
  loadingMore: boolean;
  done: boolean;
  headers: boolean;
  /** Conversa fixa: não repete o nome dela em cada linha. */
  showChat: boolean;
  downloading: ReadonlySet<string>;
  onLoadMore: () => void;
  onActivate: (index: number, e: MouseEvent) => void;
  onDownload: (item: GalleryItem) => void;
  onOpen: (item: GalleryItem) => void;
  onReveal: (item: GalleryItem) => void;
}

function VirtualList({ kind, rowHeight, ...p }: ListProps & { kind: "documents" | "links"; rowHeight: number }) {
  const scroller = useRef<HTMLDivElement>(null);
  const rows = useMemo(() => listRows(p.items, p.headers), [p.items, p.headers]);
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scroller.current,
    estimateSize: (i) => (rows[i]?.kind === "header" ? HEADER_H : rowHeight),
    getItemKey: (i) => rows[i]?.key ?? i,
    overscan: 6,
  });
  const virtualRows = virtualizer.getVirtualItems();
  const lastIndex = virtualRows.at(-1)?.index ?? -1;
  const { done, onLoadMore } = p;
  useEffect(() => {
    if (!done && rows.length && lastIndex >= rows.length - 10) onLoadMore();
  }, [lastIndex, rows.length, done, onLoadMore]);

  // Callbacks estáveis para as linhas memorizadas.
  const live = useRef(p);
  live.current = p;
  const actions = useRef({
    activate: (i: number, e: MouseEvent) => live.current.onActivate(i, e),
    download: (it: GalleryItem) => live.current.onDownload(it),
    open: (it: GalleryItem) => live.current.onOpen(it),
    reveal: (it: GalleryItem) => live.current.onReveal(it),
  }).current;

  const Row = kind === "documents" ? DocRow : LinkRow;
  return (
    <div ref={scroller} className="fz-media-scroll" data-testid={`${kind}-list`}>
      <div className="fz-media-list" style={{ height: virtualizer.getTotalSize() + (p.loadingMore ? 56 : 0) }}>
        {virtualRows.map((v) => {
          const row = rows[v.index]!;
          return (
            <div key={v.key} className="fz-media-row" style={{ transform: `translateY(${v.start}px)`, height: v.size }}>
              {row.kind === "header" ? (
                <div className="fz-media-month">{row.label}</div>
              ) : (
                <Row
                  item={p.items[row.index]!}
                  index={row.index}
                  selected={p.selection.has(row.key)}
                  selecting={p.selecting}
                  showChat={p.showChat}
                  downloading={p.downloading.has(row.key)}
                  actions={actions}
                />
              )}
            </div>
          );
        })}
        {p.loadingMore && <div className="fz-media-more" style={{ top: virtualizer.getTotalSize() }}><span className="fz-media-dots" /></div>}
      </div>
    </div>
  );
}

export const DocumentList = (p: ListProps) => <VirtualList kind="documents" rowHeight={72} {...p} />;
export const LinkList = (p: ListProps) => <VirtualList kind="links" rowHeight={76} {...p} />;

interface RowProps {
  item: GalleryItem;
  index: number;
  selected: boolean;
  selecting: boolean;
  showChat: boolean;
  downloading: boolean;
  actions: {
    activate: (i: number, e: MouseEvent) => void;
    download: (it: GalleryItem) => void;
    open: (it: GalleryItem) => void;
    reveal: (it: GalleryItem) => void;
  };
}

/** Botão redondo só com CSS: o `IconButton` (motion) custa caro montado em cada linha ao rolar. */
function RowButton({ icon: Icon, label, onClick }: { icon: IconComponent; label: string; onClick: () => void }) {
  return (
    <button type="button" className="fz-media-act" aria-label={label} title={label} onClick={onClick}>
      <Icon size={19} />
    </button>
  );
}

function Check({ on }: { on: boolean }) {
  return (
    <span className={cn("fz-media-check is-inline", on && "is-on")} aria-hidden>
      {on && <IconCheck size={14} strokeWidth={3} />}
    </span>
  );
}

const who = (it: GalleryItem, showChat: boolean) => (showChat && it.chatName && it.chatName !== it.senderName ? `${it.senderName} · ${it.chatName}` : it.senderName);

const DocRow = memo(function DocRow({ item, index, selected, selecting, showChat, downloading, actions }: RowProps) {
  const m = item.media!;
  const badge = docBadge(m.fileName, m.mime);
  const name = m.fileName ?? "Documento";
  const meta = [m.size != null ? formatBytes(m.size) : null, badge.ext, formatChatTime(item.timestamp)].filter(Boolean).join(" · ");
  const stop = (e: MouseEvent) => e.stopPropagation();
  return (
    <div
      role="button"
      tabIndex={0}
      className={cn("fz-media-item", selected && "is-selected")}
      aria-pressed={selecting ? selected : undefined}
      aria-label={`${name}, ${meta}, de ${who(item, showChat)}`}
      onClick={(e) => actions.activate(index, e)}
      onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), actions.activate(index, e as unknown as MouseEvent))}
    >
      {selecting && <Check on={selected} />}
      <span className="fz-gallery-doc" style={{ "--doc": badge.color } as React.CSSProperties}>
        <span>{badge.ext}</span>
      </span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-[15px] text-fg">{name}</span>
        <span className="block truncate text-[13px] text-muted">{meta}</span>
        <span className="block truncate text-[12.5px] text-muted/90">{who(item, showChat)}</span>
      </span>
      {!selecting && (
        <span className="fz-media-actions" onClick={stop}>
          {m.localPath ? (
            <>
              <RowButton icon={IconExternal} label="Abrir" onClick={() => actions.open(item)} />
              <RowButton icon={IconFolder} label="Mostrar na pasta" onClick={() => actions.reveal(item)} />
            </>
          ) : downloading ? (
            <span className="fz-media-act text-accent" role="status" aria-label="Baixando">
              <Spinner size={18} />
            </span>
          ) : (
            <RowButton icon={IconDownload} label="Baixar" onClick={() => actions.download(item)} />
          )}
        </span>
      )}
    </div>
  );
});

const LinkRow = memo(function LinkRow({ item, index, selected, selecting, showChat, actions }: RowProps) {
  const url = item.url ?? "";
  const domain = domainOf(url);
  const around = item.text && item.text.trim() !== url ? item.text : null;
  return (
    <div
      role="link"
      tabIndex={0}
      className={cn("fz-media-item", selected && "is-selected")}
      aria-label={`${url}, de ${who(item, showChat)}`}
      title={selecting ? undefined : url}
      onClick={(e) => actions.activate(index, e)}
      onKeyDown={(e) => e.key === "Enter" && actions.activate(index, e as unknown as MouseEvent)}
    >
      {selecting && <Check on={selected} />}
      <span className="fz-link-icon" style={{ "--link-tone": avatarColor(domain) } as React.CSSProperties}>
        <IconLink size={20} />
      </span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-[14.5px] text-link">{url}</span>
        {around && <span className="block truncate text-[13px] text-fg/85">{around.replace(/\s+/g, " ")}</span>}
        <span className="block truncate text-[12.5px] text-muted">
          {domain} · {who(item, showChat)} · {formatChatTime(item.timestamp)}
        </span>
      </span>
    </div>
  );
});
