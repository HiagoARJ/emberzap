// Dados da galeria: primeira página, "carregar mais" pelo cursor, resultados velhos descartados
// (cada troca de aba/busca/ordem/conversa abre uma geração nova e respostas de gerações antigas
// são ignoradas) e atualização pelos eventos do backend.
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { errorMessage } from "@/lib/ipc";
import type { GalleryItem, GalleryQuery, Jid, MediaTab, MessageKey } from "@/lib/types";
import { backend } from "./backend";
import { appendPage, itemId } from "./model";

export const PAGE_SIZE = 120;

export interface GalleryParams {
  tab: MediaTab;
  chat: Jid | null;
  search: string;
  sort: GalleryQuery["sort"];
}

export interface GalleryData {
  items: GalleryItem[];
  /** Primeira página a caminho (nada para mostrar ainda). */
  loading: boolean;
  loadingMore: boolean;
  done: boolean;
  error: string | null;
  downloading: ReadonlySet<string>;
  loadMore: () => void;
  retry: () => void;
  download: (key: MessageKey) => void;
  /** Tira itens da lista sem esperar o backend (depois de "Apagar para mim"). */
  removeLocal: (ids: ReadonlySet<string>) => void;
}

export function useGallery({ tab, chat, search, sort }: GalleryParams): GalleryData {
  const [items, setItems] = useState<GalleryItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [done, setDone] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [downloading, setDownloading] = useState<ReadonlySet<string>>(() => new Set());

  const gen = useRef(0);
  const busy = useRef(false);
  const itemsRef = useRef(items);
  itemsRef.current = items;
  const doneRef = useRef(done);
  doneRef.current = done;
  const params = useRef({ tab, chat, search, sort });
  params.current = { tab, chat, search, sort };

  const query = useCallback(
    (cursor: MessageKey | null, limit: number): GalleryQuery => ({
      tab: params.current.tab,
      chat: params.current.chat,
      search: params.current.search.trim() || null,
      sort: params.current.sort,
      cursor,
      limit,
    }),
    [],
  );

  const first = useCallback(() => {
    const g = ++gen.current;
    busy.current = true;
    setItems([]);
    setDone(false);
    setError(null);
    setLoading(true);
    setLoadingMore(false);
    backend.api
      .listGallery(query(null, PAGE_SIZE))
      .then((page) => {
        if (g !== gen.current) return;
        setItems(appendPage([], page));
        setDone(page.length < PAGE_SIZE);
      })
      .catch((e) => g === gen.current && setError(errorMessage(e)))
      .finally(() => {
        if (g !== gen.current) return;
        busy.current = false;
        setLoading(false);
      });
  }, [query]);

  useEffect(first, [first, tab, chat, search, sort]);

  const loadMore = useCallback(() => {
    if (busy.current || doneRef.current) return;
    const last = itemsRef.current.at(-1);
    if (!last) return;
    const g = gen.current;
    busy.current = true;
    setLoadingMore(true);
    backend.api
      .listGallery(query(last.key, PAGE_SIZE))
      .then((page) => {
        if (g !== gen.current) return;
        setItems((cur) => appendPage(cur, page));
        setDone(page.length < PAGE_SIZE);
      })
      .catch((e) => g === gen.current && setError(errorMessage(e)))
      .finally(() => {
        if (g !== gen.current) return;
        busy.current = false;
        setLoadingMore(false);
      });
  }, [query]);

  /** Recarrega tudo o que já estava aberto, de uma vez, sem esvaziar a tela no meio. */
  const refresh = useCallback(() => {
    const g = ++gen.current;
    busy.current = true;
    const limit = Math.max(PAGE_SIZE, itemsRef.current.length);
    backend.api
      .listGallery(query(null, limit))
      .then((page) => {
        if (g !== gen.current) return;
        setItems(appendPage([], page));
        setDone(page.length < limit);
        setError(null);
      })
      .catch(() => undefined)
      .finally(() => {
        if (g !== gen.current) return;
        busy.current = false;
        setLoadingMore(false);
      });
  }, [query]);

  const ours = useRef(new Set<string>());

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let off: (() => void) | undefined;
    let dead = false;
    void backend
      .onBackendEvent((e) => {
        if (e.type === "messagesChanged") {
          if (params.current.chat && params.current.chat !== e.chat) return;
          clearTimeout(timer);
          timer = setTimeout(refresh, 350);
        } else if (e.type === "mediaDownloaded") {
          const id = itemId(e.key);
          ours.current.delete(id);
          setDownloading((s) => without(s, id));
          setItems((cur) => {
            const i = cur.findIndex((it) => itemId(it.key) === id);
            const it = cur[i];
            if (!it?.media) return cur;
            const next = cur.slice();
            next[i] = { ...it, media: { ...it.media, localPath: e.localPath, localUrl: e.localUrl } };
            return next;
          });
        } else if (e.type === "mediaFailed") {
          const id = itemId(e.key);
          setDownloading((s) => without(s, id));
          if (ours.current.delete(id)) toast.error("Não deu para baixar o arquivo", { description: e.message });
        }
      })
      .then((u) => (dead ? u() : (off = u)));
    return () => {
      dead = true;
      clearTimeout(timer);
      off?.();
    };
  }, [refresh]);

  const download = useCallback((key: MessageKey) => {
    const id = itemId(key);
    if (ours.current.has(id)) return;
    ours.current.add(id);
    setDownloading((s) => new Set(s).add(id));
    backend.api.downloadMedia(key).catch((e) => {
      ours.current.delete(id);
      setDownloading((s) => without(s, id));
      toast.error("Não deu para baixar o arquivo", { description: errorMessage(e) });
    });
  }, []);

  const removeLocal = useCallback((ids: ReadonlySet<string>) => {
    setItems((cur) => cur.filter((it) => !ids.has(itemId(it.key))));
  }, []);

  return { items, loading, loadingMore, done, error, downloading, loadMore, retry: first, download, removeLocal };
}

function without(s: ReadonlySet<string>, id: string): ReadonlySet<string> {
  if (!s.has(id)) return s;
  const next = new Set(s);
  next.delete(id);
  return next;
}

/** Valor que só muda depois de `ms` sem mudanças (busca enquanto digita). */
export function useDebounced<T>(value: T, ms: number): T {
  const [v, setV] = useState(value);
  useEffect(() => {
    if (Object.is(v, value)) return;
    const t = setTimeout(() => setV(value), ms);
    return () => clearTimeout(t);
  }, [value, ms, v]);
  return v;
}
