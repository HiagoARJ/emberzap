// Aba Figurinhas: Recentes (com "+ Criar" na 1ª célula), Favoritas, uma aba por pacote e ⊕.
// Grade de 5 colunas virtualizada por linhas; figurinha animada só anima sob o ponteiro.
import { useVirtualizer } from "@tanstack/react-virtual";
import { memo, useCallback, useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { Menu, Spinner } from "@/components";
import { IconAdd, IconEmojiRecent, IconMuted, IconStar, IconStarFilled, IconSend, IconSticker, IconUnmuted } from "@/icons";
import { cn } from "@/lib/cn";
import type { Jid, MessageKey, PickerMediaItem, PickerSource } from "@/lib/types";
import { useChatStore } from "../store";
import { pickerBackend } from "./backend";
import { emojiDataSync, loadEmojiData, removeTones, searchEmoji } from "./emoji";
import { SearchField } from "./EmojiPane";
import { StickerArt } from "./media";
import { chunk } from "./rows";
import { allStickers, loadList, loadPacks, markUsed, setFavorite, useList, usePacks } from "./store";
import { useContentWidth } from "./hooks";
import { CreateStickerDialog, PacksDialog, useCreateSticker } from "./dialogs";

const COLS = 5;
const INITIAL_WIDTH = 536;
const CREATE = "__create__";

type Cell = PickerMediaItem | typeof CREATE;

type TabKey = "recentStickers" | "favoriteStickers" | `pack:${string}`;

const sourceOf = (tab: TabKey): PickerSource => (tab.startsWith("pack:") ? { pack: tab.slice(5) } : (tab as "recentStickers" | "favoriteStickers"));

const plain = (e: string) => removeTones(e).replace(/️/g, "");

/** Figurinhas cujos emojis casam com a busca (por nome do emoji em pt-BR, ou o próprio emoji). */
export function filterStickers(items: readonly PickerMediaItem[], query: string): PickerMediaItem[] {
  const q = query.trim();
  if (!q) return [...items];
  const data = emojiDataSync();
  const wanted = new Set<string>();
  if (data) for (const e of searchEmoji(data, q, 400)) wanted.add(plain(e.e));
  for (const ch of q.split(/\s+/)) if (ch) wanted.add(plain(ch));
  return items.filter((it) => it.emojis.some((e) => wanted.has(plain(e))));
}

export interface StickerPaneProps {
  chat: Jid;
  quoted: MessageKey | null;
  onClose(): void;
  openSeq: number;
  visible: boolean;
}

export function StickerPane({ chat, quoted, onClose, openSeq, visible }: StickerPaneProps) {
  const [tab, setTab] = useState<TabKey>("recentStickers");
  const [query, setQuery] = useState("");
  const [seenSeq, setSeenSeq] = useState(openSeq);
  if (seenSeq !== openSeq) {
    setSeenSeq(openSeq);
    if (query) setQuery("");
  }
  const deferred = useDeferredValue(query);
  const searching = deferred.trim().length > 0;

  // Som de figurinha sendo ouvido aqui: o selo dela mostra o alto-falante ligado até o som
  // acabar ou outro áudio tomar o lugar.
  const [soundOn, setSoundOn] = useState<{ id: string; path: string } | null>(null);
  const heardPlaying = useRef(false);
  const playback = useChatStore((s) => s.playback);
  useEffect(() => {
    if (!soundOn || !playback) return;
    if (playback.path === soundOn.path) {
      if (playback.playing) heardPlaying.current = true;
      else if (heardPlaying.current) setSoundOn(null);
    } else if (playback.playing && heardPlaying.current) {
      setSoundOn(null);
    }
  }, [playback, soundOn]);

  const packsState = usePacks();
  const packs = packsState.packs ?? [];
  const list = useList(sourceOf(tab));
  // Para a busca: recentes e favoritas sempre carregados (os pacotes entram quando a busca começa).
  const recentList = useList("recentStickers");
  const favList = useList("favoriteStickers");

  useEffect(() => {
    if (!visible) return;
    loadPacks();
    loadList(sourceOf(tab));
  }, [visible, tab]);
  useEffect(() => {
    if (!searching) return;
    void loadEmojiData();
    loadList("recentStickers");
    loadList("favoriteStickers");
    for (const p of packs) loadList({ pack: p.id });
  }, [searching, packs]);
  // Pacote que sumiu (apagado no celular) → volta para Recentes.
  useEffect(() => {
    if (tab.startsWith("pack:") && packsState.packs && !packsState.packs.some((p) => `pack:${p.id}` === tab)) setTab("recentStickers");
  }, [packsState.packs, tab]);

  const results = useMemo(
    () => (searching ? filterStickers(allStickers(), deferred) : null),
    // As listas entram como dependência para a busca refazer quando chegarem.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [searching, deferred, recentList.items, favList.items, list.items, packsState.packs],
  );

  const cells = useMemo((): Cell[] => {
    if (results) return results;
    const items = list.items ?? [];
    return tab === "recentStickers" ? [CREATE, ...items] : items;
  }, [results, list.items, tab]);

  const scroller = useRef<HTMLDivElement>(null);
  const width = useContentWidth(scroller, INITIAL_WIDTH);
  const cell = Math.floor(width / COLS);
  const rows = useMemo(() => chunk(cells, COLS), [cells]);

  const getItemKey = useCallback((i: number) => `${tab}:${searching ? "q" : ""}:${i}`, [tab, searching]);
  const v = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => cell,
    getItemKey,
    overscan: 2,
    initialRect: { width: INITIAL_WIDTH, height: 400 },
  });
  useEffect(() => {
    v.measure();
  }, [cell, v]);
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [tab, searching, deferred]);

  const byId = useMemo(() => {
    const m = new Map<string, PickerMediaItem>();
    for (const c of cells) if (c !== CREATE) m.set(c.id, c);
    return m;
  }, [cells]);

  const [hover, setHover] = useState<string | null>(null);
  const [menu, setMenu] = useState<{ item: PickerMediaItem; x: number; y: number } | null>(null);
  const [packsOpen, setPacksOpen] = useState(false);
  const create = useCreateSticker(chat, onClose);

  useEffect(() => {
    if (!visible) {
      setHover(null);
      setMenu(null);
    }
  }, [visible]);

  const send = (item: PickerMediaItem) => {
    onClose();
    pickerBackend.api.sendPickerMedia(chat, item.id, quoted).then(
      () => markUsed(item),
      (e: unknown) => toast.error(`Não foi possível enviar a figurinha: ${e instanceof Error ? e.message : String(e)}`),
    );
  };

  /** Ouve o som da figurinha (baixa na primeira vez), sem enviar; outro clique silencia. */
  const previewSound = (id: string) => {
    if (soundOn?.id === id) {
      setSoundOn(null);
      void pickerBackend.api.audioStop().catch(() => undefined);
      return;
    }
    pickerBackend.api
      .pickerStickerAudio(id)
      .then((path) => {
        heardPlaying.current = false;
        setSoundOn({ id, path });
        return pickerBackend.api.audioPlay(path);
      })
      .catch((e: unknown) => {
        setSoundOn(null);
        toast.error(`Não foi possível tocar o som: ${e instanceof Error ? e.message : String(e)}`);
      });
  };

  const toggleFav = (item: PickerMediaItem) => {
    setFavorite(item, !item.favorite).catch((e: unknown) =>
      toast.error(`Não foi possível ${item.favorite ? "remover das" : "adicionar às"} favoritas: ${e instanceof Error ? e.message : String(e)}`),
    );
  };

  const target = (t: EventTarget | null) => (t as Element | null)?.closest?.<HTMLElement>("[data-id]") ?? null;

  let note: string | null = null;
  if (searching && results && !results.length) note = "Nenhuma figurinha encontrada";
  else if (!searching && list.items && !list.items.length) {
    note =
      tab === "favoriteStickers"
        ? "Você ainda não tem figurinhas favoritas. Clique com o botão direito numa figurinha e escolha “Adicionar às favoritas”."
        : tab === "recentStickers"
          ? "As figurinhas que você enviar ou receber aparecem aqui."
          : "Este pacote está vazio.";
  }

  return (
    <div className="fz-xp-sticker">
      <div className="fz-xp-tabs is-scroll" role="tablist" aria-label="Figurinhas">
        <TabButton active={!searching && tab === "recentStickers"} label="Recentes" onClick={() => (setQuery(""), setTab("recentStickers"))}>
          <IconEmojiRecent size={20} />
        </TabButton>
        <TabButton active={!searching && tab === "favoriteStickers"} label="Favoritas" onClick={() => (setQuery(""), setTab("favoriteStickers"))}>
          <IconStar size={20} />
        </TabButton>
        {packs.map((p) => (
          <TabButton key={p.id} active={!searching && tab === `pack:${p.id}`} label={p.name} onClick={() => (setQuery(""), setTab(`pack:${p.id}`))}>
            {p.tray ? <img className="fz-xp-tray" src={p.tray} alt="" draggable={false} decoding="async" /> : <IconSticker size={20} />}
          </TabButton>
        ))}
        {packs.length > 0 && (
          <TabButton active={false} label="Pacotes de figurinhas" onClick={() => setPacksOpen(true)} role="button">
            <IconAdd size={20} />
          </TabButton>
        )}
      </div>
      <SearchField value={query} onChange={setQuery} placeholder="Pesquisar figurinhas" onEnter={() => results?.[0] && send(results[0])} />
      <div
        ref={scroller}
        className="fz-xp-scroll"
        role="grid"
        aria-label="Figurinhas"
        onPointerOver={(e) => {
          const id = target(e.target)?.dataset.id ?? null;
          if (id !== hover) setHover(id);
        }}
        onPointerLeave={() => setHover(null)}
        onClick={(e) => {
          const sound = (e.target as Element | null)?.closest?.<HTMLElement>("[data-sound]");
          if (sound) {
            e.stopPropagation();
            return void previewSound(sound.dataset.sound!);
          }
          const t = target(e.target);
          if (!t) return;
          if (t.dataset.id === CREATE) return void create.start();
          const item = byId.get(t.dataset.id!);
          if (item) send(item);
        }}
        onContextMenu={(e) => {
          const t = target(e.target);
          const item = t && byId.get(t.dataset.id!);
          if (!t || !item) return;
          e.preventDefault();
          const r = t.getBoundingClientRect();
          setMenu({ item, x: e.clientX || r.left + r.width / 2, y: e.clientY || r.top + r.height / 2 });
        }}
      >
        {list.items == null && !searching && list.loading ? (
          <div className="fz-xp-empty">
            <Spinner />
          </div>
        ) : list.error && !list.items && !searching ? (
          <div className="fz-xp-empty">
            Não foi possível carregar as figurinhas.
            <button type="button" className="fz-xp-link" onClick={() => loadList(sourceOf(tab), true)}>
              Tentar de novo
            </button>
          </div>
        ) : (
          <div className="fz-xp-canvas" style={{ height: v.getTotalSize() }}>
            {v.getVirtualItems().map((it) => {
              const row = rows[it.index];
              if (!row) return null;
              const h = hover && row.some((c) => c !== CREATE && c.id === hover) ? hover : null;
              // Só a linha da figurinha tocando recebe o id (as outras continuam memoizadas).
              const s = soundOn && row.some((c) => c !== CREATE && c.id === soundOn.id) ? soundOn.id : null;
              return <StickerRow key={it.key} cells={row} top={it.start} size={cell} hover={h} sounding={s} />;
            })}
          </div>
        )}
        {note && <div className="fz-xp-note">{note}</div>}
      </div>
      <Menu
        open={!!menu}
        onClose={() => setMenu(null)}
        at={menu ? { x: menu.x, y: menu.y } : null}
        label="Opções da figurinha"
        items={
          menu
            ? [
                { label: "Enviar", icon: IconSend, onSelect: () => send(menu.item) },
                ...(menu.item.media.hasAudio ? [{ label: "Ouvir o som", icon: IconUnmuted, onSelect: () => previewSound(menu.item.id) }] : []),
                menu.item.favorite
                  ? { label: "Remover das favoritas", icon: IconStarFilled, onSelect: () => toggleFav(menu.item) }
                  : { label: "Adicionar às favoritas", icon: IconStar, onSelect: () => toggleFav(menu.item) },
              ]
            : []
        }
      />
      <PacksDialog
        open={packsOpen}
        packs={packs}
        onClose={() => setPacksOpen(false)}
        onPick={(id) => {
          setPacksOpen(false);
          setQuery("");
          setTab(`pack:${id}`);
        }}
      />
      <CreateStickerDialog state={create} />
    </div>
  );
}

function TabButton({
  active,
  label,
  onClick,
  children,
  role = "tab",
}: {
  active: boolean;
  label: string;
  onClick(): void;
  children: React.ReactNode;
  role?: string;
}) {
  return (
    <button
      type="button"
      role={role}
      aria-selected={role === "tab" ? active : undefined}
      aria-label={label}
      data-tip=""
      className={cn("fz-xp-tab", active && "is-active")}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

const StickerRow = memo(function StickerRow({
  cells,
  top,
  size,
  hover,
  sounding,
}: {
  cells: Cell[];
  top: number;
  size: number;
  hover: string | null;
  /** Figurinha desta linha com o som tocando. */
  sounding: string | null;
}) {
  return (
    <div className="fz-xp-row" role="row" style={{ transform: `translateY(${top}px)`, height: size, gridTemplateColumns: `repeat(${COLS}, ${size}px)` }}>
      {cells.map((c) =>
        c === CREATE ? (
          <button key={CREATE} type="button" className="fz-xp-st fz-xp-create" data-id={CREATE} aria-label="Criar figurinha" data-tip="">
            <span className="fz-xp-create-box">
              <IconAdd size={26} />
              <span>Criar</span>
            </span>
          </button>
        ) : (
          <button key={c.id} type="button" className="fz-xp-st" data-id={c.id} aria-label={stickerLabel(c)} data-tip="">
            <StickerArt media={c.media} playing={hover === c.id} />
            {c.media.hasAudio && (
              // Figurinha com som: clicar no selo ouve o som, sem enviar.
              <span
                className="fz-xp-sound"
                data-sound={c.id}
                data-on={sounding === c.id || undefined}
                role="button"
                aria-pressed={sounding === c.id}
                aria-label={sounding === c.id ? "Silenciar a figurinha" : "Ouvir o som da figurinha"}
                title={sounding === c.id ? "Silenciar" : "Ouvir o som"}
              >
                {sounding === c.id ? <IconUnmuted size={14} /> : <IconMuted size={14} />}
              </span>
            )}
          </button>
        ),
      )}
    </div>
  );
});

function stickerLabel(it: PickerMediaItem) {
  return it.emojis.length ? `Figurinha ${it.emojis.slice(0, 3).join(" ")}` : "Figurinha";
}
