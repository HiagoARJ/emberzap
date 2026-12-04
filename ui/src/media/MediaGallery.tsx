// Galeria "Mídia" no molde do WhatsApp Desktop: cartão com cabeçalho (título, abas Mídias /
// Documentos / Links, buscar, ordenar, selecionar, fechar), grade virtualizada de miniaturas e
// listas de documentos e links, modo de seleção com "Apagar para mim" e visualizador próprio.
import { motion } from "motion/react";
import { useCallback, useEffect, useMemo, useRef, useState, type MouseEvent } from "react";
import { toast } from "sonner";
import { Button, ConfirmModal, IconButton, Menu, type MenuEntry } from "@/components";
import { IconClose, IconDelete, IconDocument, IconExternal, IconFilterUnread, IconFolder, IconLink, IconMedia, IconSearch, IconSelect, IconWarning } from "@/icons";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/ipc";
import type { GalleryItem, GalleryQuery, Jid, MediaTab, MessageKey } from "@/lib/types";
import { backend } from "./backend";
import { DocumentList, LinkList } from "./Lists";
import { MediaGrid, MediaGridSkeleton } from "./MediaGrid";
import { effectiveSort, hrefOf, itemId, pruneSelection, selectedItems, selectionLabel, selectRange, toggleSelection } from "./model";
import { useDebounced, useGallery } from "./useGallery";
import { Viewer } from "./Viewer";

export interface MediaGalleryProps {
  onClose(): void;
  /** Conversa específica; `null`/ausente = todas as conversas. */
  chat?: Jid | null;
  onOpenMessage(key: MessageKey): void;
  /** Nome da conversa para o subtítulo (senão vem dos próprios itens). */
  chatName?: string | null;
  /** Estado inicial (laboratório e atalhos de quem monta). */
  initial?: Partial<{
    tab: MediaTab;
    sort: GalleryQuery["sort"];
    search: string;
    selecting: boolean;
    /** Com `selecting`: marca os N primeiros itens assim que chegarem. */
    preselect: number;
    /** Abre o visualizador neste item assim que a primeira página chegar. */
    viewer: number;
  }>;
}

const TABS: { id: MediaTab; label: string }[] = [
  { id: "media", label: "Mídias" },
  { id: "documents", label: "Documentos" },
  { id: "links", label: "Links" },
];

type Sort = GalleryQuery["sort"];

export function MediaGallery({ onClose, chat = null, onOpenMessage, chatName, initial }: MediaGalleryProps) {
  const [tab, setTab] = useState<MediaTab>(initial?.tab ?? "media");
  const [sort, setSort] = useState<Sort>(initial?.sort ?? "newest");
  const [searchOpen, setSearchOpen] = useState(!!initial?.search);
  const [searchText, setSearchText] = useState(initial?.search ?? "");
  const [selecting, setSelecting] = useState(!!initial?.selecting);
  const [selection, setSelection] = useState<ReadonlySet<string>>(() => new Set());
  const anchor = useRef<number | null>(null);
  const [viewer, setViewer] = useState<number | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [sortAnchor, setSortAnchor] = useState<HTMLElement | null>(null);
  const searchInput = useRef<HTMLInputElement>(null);

  const debounced = useDebounced(searchText, 220);
  // Apagar a busca vale na hora; digitar espera uma pausa.
  const search = searchText.trim() ? debounced : "";
  const activeSort = effectiveSort(tab, sort);
  const data = useGallery({ tab, chat, search, sort: activeSort });
  const { items } = data;

  useEffect(() => setSelection((s) => pruneSelection(s, items)), [items]);

  const pending = useRef(initial);
  useEffect(() => {
    const init = pending.current;
    if (!init || !items.length) return;
    pending.current = undefined;
    if (init.selecting && init.preselect) setSelection(new Set(items.slice(0, init.preselect).map((i) => itemId(i.key))));
    if (init.viewer != null && (init.tab ?? "media") === "media") setViewer(Math.min(init.viewer, items.length - 1));
  }, [items]);

  const changeTab = (t: MediaTab) => {
    if (t === tab) return;
    setTab(t);
    setSelection(new Set());
    anchor.current = null;
    setViewer(null);
  };

  const exitSelection = useCallback(() => {
    setSelecting(false);
    setSelection(new Set());
    anchor.current = null;
  }, []);

  const closeSearch = useCallback(() => {
    setSearchOpen(false);
    setSearchText("");
  }, []);

  // Esc: sai da seleção, depois fecha a busca, depois fecha a galeria. Menus, diálogos e o
  // visualizador tratam o próprio Esc antes (fase de captura) e marcam o evento.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || document.querySelector('[aria-modal="true"], [role="menu"]')) return;
      e.preventDefault();
      if (selecting) exitSelection();
      else if (searchOpen) closeSearch();
      else onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selecting, searchOpen, exitSelection, closeSearch, onClose]);

  useEffect(() => {
    if (searchOpen) searchInput.current?.focus();
  }, [searchOpen]);

  const run = (p: Promise<void>, what: string) => void p.catch((err) => toast.error(what, { description: errorMessage(err) }));

  const openItem = useCallback(
    (it: GalleryItem, index: number) => {
      if (tab === "media") setViewer(index);
      else if (tab === "links" && it.url) run(backend.api.openUrl(hrefOf(it.url)), "Não deu para abrir o link");
      else if (it.media?.localPath) run(backend.api.openPath(it.media.localPath), "Não deu para abrir o arquivo");
      else data.download(it.key);
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [tab, data.download],
  );

  const onActivate = useCallback(
    (index: number, e: MouseEvent) => {
      const it = items[index];
      if (!it) return;
      if (selecting || e.ctrlKey || e.metaKey) {
        if (!selecting) setSelecting(true);
        setSelection((s) => (e.shiftKey ? selectRange(s, items, anchor.current, index) : toggleSelection(s, itemId(it.key))));
        anchor.current = index;
        return;
      }
      openItem(it, index);
    },
    [items, selecting, openItem],
  );

  const chosen = useMemo(() => selectedItems(selection, items), [selection, items]);
  const single = chosen.length === 1 ? chosen[0]! : null;

  const doDelete = async () => {
    const victims = chosen;
    if (!victims.length) return;
    setDeleting(true);
    try {
      await backend.api.deleteForMe(victims.map((i) => i.key));
      data.removeLocal(new Set(victims.map((i) => itemId(i.key))));
      toast.success(victims.length === 1 ? "Item apagado para você" : `${victims.length} itens apagados para você`);
      setConfirm(false);
      exitSelection();
    } catch (e) {
      toast.error("Não deu para apagar", { description: errorMessage(e) });
    } finally {
      setDeleting(false);
    }
  };

  const sortItems: MenuEntry[] = [
    { label: "Mais recentes", checked: activeSort === "newest", onSelect: () => setSort("newest") },
    { label: "Mais antigas", checked: activeSort === "oldest", onSelect: () => setSort("oldest") },
    ...(tab === "documents" ? [{ label: "Maiores", checked: activeSort === "largest", onSelect: () => setSort("largest" as const) }] : []),
  ];

  const subtitle = chat ? (chatName ?? items[0]?.chatName ?? "Esta conversa") : "Mídias de todas as conversas";
  const listProps = {
    items,
    selection,
    selecting,
    loadingMore: data.loadingMore,
    done: data.done,
    showChat: !chat,
    downloading: data.downloading,
    onLoadMore: data.loadMore,
    onActivate,
    onDownload: (it: GalleryItem) => data.download(it.key),
    onOpen: (it: GalleryItem) => it.media?.localPath && run(backend.api.openPath(it.media.localPath), "Não deu para abrir o arquivo"),
    onReveal: (it: GalleryItem) => it.media?.localPath && run(backend.api.revealPath(it.media.localPath), "Não deu para mostrar o arquivo"),
  };

  return (
    <section className="fz-gallery" aria-label="Mídia">
      <header className="fz-media-header">
        <div className="min-w-0">
          <h1 className="truncate text-[19px] leading-6 font-semibold text-fg">Mídia</h1>
          <p className="truncate text-[13px] text-muted">{subtitle}</p>
        </div>

        <div className="fz-media-tabs" role="tablist" aria-label="Tipo">
          {TABS.map((t) => (
            <button key={t.id} type="button" role="tab" aria-selected={tab === t.id} className={cn("fz-media-tab", tab === t.id && "is-active")} onClick={() => changeTab(t.id)}>
              {t.label}
              {tab === t.id && <motion.span layoutId="fz-media-tab-line" className="fz-media-tab-line" transition={{ type: "spring", stiffness: 500, damping: 40 }} />}
            </button>
          ))}
        </div>

        <div className="flex items-center justify-end gap-1">
          {searchOpen ? (
            <label className="fz-media-search">
              <IconSearch size={17} className="shrink-0 text-muted" />
              <input
                ref={searchInput}
                value={searchText}
                onChange={(e) => setSearchText(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape" && searchText) {
                    e.preventDefault();
                    e.stopPropagation();
                    setSearchText("");
                  }
                }}
                placeholder={tab === "links" ? "Buscar links" : tab === "documents" ? "Buscar documentos" : "Buscar mídias"}
                aria-label="Buscar"
                spellCheck={false}
              />
              <IconButton icon={IconClose} label="Fechar busca" size={26} onClick={closeSearch} />
            </label>
          ) : (
            <IconButton icon={IconSearch} label="Buscar" size={38} onClick={() => setSearchOpen(true)} />
          )}
          <IconButton icon={IconFilterUnread} label="Ordenar" size={38} active={!!sortAnchor} onClick={(e) => setSortAnchor(e.currentTarget)} />
          <IconButton icon={IconSelect} label="Selecionar" size={38} active={selecting} onClick={() => (selecting ? exitSelection() : setSelecting(true))} />
          <IconButton icon={IconClose} label="Fechar (Esc)" size={38} onClick={onClose} />
        </div>
      </header>

      <Menu open={!!sortAnchor} anchor={sortAnchor} onClose={() => setSortAnchor(null)} items={sortItems} label="Ordenar" width={200} />

      {selecting && (
        <div className="fz-media-selbar" role="toolbar" aria-label="Seleção">
          <IconButton icon={IconClose} label="Cancelar seleção" size={34} onClick={exitSelection} />
          <span className="flex-1 text-[14px] text-fg tabular-nums">{selectionLabel(chosen.length)}</span>
          {single && tab === "links" && single.url && (
            <Button variant="ghost" size="sm" icon={IconExternal} onClick={() => run(backend.api.openUrl(hrefOf(single.url!)), "Não deu para abrir o link")}>
              Abrir
            </Button>
          )}
          {single?.media?.localPath && (
            <>
              <Button variant="ghost" size="sm" icon={IconExternal} onClick={() => run(backend.api.openPath(single.media!.localPath!), "Não deu para abrir o arquivo")}>
                Abrir
              </Button>
              <Button variant="ghost" size="sm" icon={IconFolder} onClick={() => run(backend.api.revealPath(single.media!.localPath!), "Não deu para mostrar o arquivo")}>
                Mostrar na pasta
              </Button>
            </>
          )}
          <Button variant="ghost" size="sm" icon={IconDelete} className="text-danger!" disabled={!chosen.length} onClick={() => setConfirm(true)}>
            Apagar para mim
          </Button>
        </div>
      )}

      <div className="fz-media-body">
        {data.error && !items.length ? (
          <Empty icon={IconWarning} title="Não deu para carregar" text={data.error} action={<Button onClick={data.retry}>Tentar de novo</Button>} />
        ) : data.loading ? (
          tab === "media" ? (
            <MediaGridSkeleton />
          ) : (
            <ListSkeleton />
          )
        ) : !items.length ? (
          <EmptyFor tab={tab} search={search} />
        ) : tab === "media" ? (
          <MediaGrid items={items} selection={selection} selecting={selecting} loadingMore={data.loadingMore} done={data.done} onLoadMore={data.loadMore} onActivate={onActivate} />
        ) : tab === "documents" ? (
          <DocumentList {...listProps} headers={activeSort !== "largest"} />
        ) : (
          <LinkList {...listProps} headers />
        )}
      </div>

      {tab === "media" && (
        <Viewer
          items={items}
          index={viewer}
          showChat={!chat}
          downloading={data.downloading}
          done={data.done}
          onIndex={setViewer}
          onLoadMore={data.loadMore}
          onDownload={data.download}
          onOpenMessage={onOpenMessage}
        />
      )}

      <ConfirmModal
        open={confirm}
        onClose={() => !deleting && setConfirm(false)}
        onConfirm={() => void doDelete()}
        loading={deleting}
        danger
        icon={IconDelete}
        title={chosen.length === 1 ? "Apagar 1 item?" : `Apagar ${chosen.length} itens?`}
        description="As mensagens somem só para você, neste computador e nos aparelhos vinculados. Quem recebeu continua vendo."
        confirmLabel="Apagar para mim"
      />
    </section>
  );
}

function Empty({ icon: Icon, title, text, action }: { icon: typeof IconMedia; title: string; text?: string; action?: React.ReactNode }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-3 px-8 text-center">
      <span className="flex h-16 w-16 items-center justify-center rounded-full bg-surface text-muted">
        <Icon size={30} />
      </span>
      <div className="text-[16px] text-fg">{title}</div>
      {text && <div className="max-w-sm text-[13.5px] text-muted">{text}</div>}
      {action}
    </div>
  );
}

function EmptyFor({ tab, search }: { tab: MediaTab; search: string }) {
  if (search) return <Empty icon={IconSearch} title="Nenhum resultado" text={`Nada encontrado para “${search.trim()}”.`} />;
  if (tab === "documents") return <Empty icon={IconDocument} title="Nenhum documento" text="Documentos enviados e recebidos aparecem aqui." />;
  if (tab === "links") return <Empty icon={IconLink} title="Nenhum link" text="Links enviados e recebidos aparecem aqui." />;
  return <Empty icon={IconMedia} title="Nenhuma mídia" text="Fotos, vídeos e GIFs enviados e recebidos aparecem aqui." />;
}

function ListSkeleton() {
  return (
    <div className="fz-media-scroll" aria-busy="true">
      <div className="fz-media-month">
        <span className="fz-skeleton inline-block h-3.5 w-24 rounded" />
      </div>
      {Array.from({ length: 7 }, (_, i) => (
        <div key={i} className="flex h-[72px] items-center gap-3 px-5">
          <span className="fz-skeleton h-11 w-11 shrink-0 rounded-lg" />
          <span className="flex flex-1 flex-col gap-2">
            <span className="fz-skeleton h-3.5 rounded" style={{ width: `${60 - (i % 3) * 12}%` }} />
            <span className="fz-skeleton h-3 w-1/4 rounded" />
          </span>
        </div>
      ))}
    </div>
  );
}
