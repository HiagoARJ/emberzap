// Cache das listas do painel (recentes, favoritas, GIFs, pacotes), compartilhado entre aberturas:
// reabrir mostra na hora o que já veio e revalida em segundo plano. Favoritar e enviar atualizam
// todas as listas de uma vez; `mediaDownloaded` troca a miniatura pelo arquivo quando ele chega.
import { useSyncExternalStore } from "react";
import type { BackendEvent, PickerMediaItem, PickerSource, StickerPack } from "@/lib/types";
import { pickerBackend } from "./backend";

export interface ListState {
  items: PickerMediaItem[] | null;
  loading: boolean;
  error: string | null;
}

export interface PacksState {
  packs: StickerPack[] | null;
  loading: boolean;
  error: string | null;
}

const EMPTY: ListState = { items: null, loading: false, error: null };

export const sourceKey = (s: PickerSource): string => (typeof s === "string" ? s : `pack:${s.pack}`);

const lists = new Map<string, ListState>();
const sources = new Map<string, PickerSource>();
let packs: PacksState = { packs: null, loading: false, error: null };
const listeners = new Set<() => void>();
const inflight = new Set<string>();
let unlisten: Promise<() => void> | null = null;

function notify() {
  for (const l of listeners) l();
}

function subscribe(l: () => void) {
  listeners.add(l);
  ensureEvents();
  return () => listeners.delete(l);
}

function ensureEvents() {
  if (unlisten) return;
  unlisten = pickerBackend.onBackendEvent(onEvent).catch(() => () => undefined);
}

function onEvent(ev: BackendEvent) {
  if (ev.type !== "mediaDownloaded") return;
  applyDownloaded(ev.key.id, ev.localPath, ev.localUrl);
}

/** Troca a mídia do item `id` (em todas as listas) pelo arquivo baixado. */
export function applyDownloaded(id: string, localPath: string, localUrl: string) {
  let changed = false;
  for (const [k, st] of lists) {
    if (!st.items?.some((it) => it.id === id)) continue;
    lists.set(k, {
      ...st,
      items: st.items.map((it) => (it.id === id ? { ...it, media: { ...it.media, localPath, localUrl } } : it)),
    });
    changed = true;
  }
  if (changed) notify();
}

function errText(e: unknown) {
  return e instanceof Error ? e.message : String(e);
}

const sameItem = (a: PickerMediaItem, b: PickerMediaItem) =>
  a.id === b.id &&
  a.favorite === b.favorite &&
  a.lastUsed === b.lastUsed &&
  a.media.localUrl === b.media.localUrl &&
  a.media.thumbnail === b.media.thumbnail &&
  a.emojis.join() === b.emojis.join();

/**
 * Reaproveita os objetos que não mudaram (e a lista inteira, se nada mudou): revalidar ao reabrir
 * não pode redesenhar a grade à toa.
 */
export function reconcile(old: PickerMediaItem[] | null, next: PickerMediaItem[]): PickerMediaItem[] {
  if (!old) return next;
  const prev = new Map(old.map((it) => [it.id, it]));
  let changed = old.length !== next.length;
  const out = next.map((it, i) => {
    const o = prev.get(it.id);
    if (o && sameItem(o, it)) {
      if (old[i] !== o) changed = true;
      return o;
    }
    changed = true;
    return it;
  });
  return changed ? out : old;
}

/** Busca a lista (sem termo: a busca é local). Pedidos repetidos enquanto um está no ar são ignorados. */
export function loadList(source: PickerSource, force = false): void {
  const k = sourceKey(source);
  sources.set(k, source);
  const st = lists.get(k) ?? EMPTY;
  if (inflight.has(k) || (st.items && !force)) return;
  inflight.add(k);
  // Revalidação (já há itens na tela) é silenciosa: nada de "carregando", nada de render.
  if (!st.items) {
    lists.set(k, { ...st, loading: true });
    notify();
  }
  pickerBackend.api.listPickerMedia(source, null).then(
    (fresh) => {
      inflight.delete(k);
      const cur = lists.get(k) ?? EMPTY;
      const items = reconcile(cur.items, fresh);
      if (items === cur.items && !cur.loading && !cur.error) return;
      lists.set(k, { items, loading: false, error: null });
      notify();
    },
    (e: unknown) => {
      inflight.delete(k);
      const cur = lists.get(k) ?? EMPTY;
      lists.set(k, { items: cur.items, loading: false, error: errText(e) });
      notify();
    },
  );
}

export function loadPacks(force = false): void {
  if (inflight.has("packs") || (packs.packs && !force)) return;
  inflight.add("packs");
  if (!packs.packs) {
    packs = { ...packs, loading: true };
    notify();
  }
  pickerBackend.api.listStickerPacks().then(
    (p) => {
      inflight.delete("packs");
      if (packs.packs && !packs.error && JSON.stringify(packs.packs) === JSON.stringify(p)) return;
      packs = { packs: p, loading: false, error: null };
      notify();
    },
    (e: unknown) => {
      inflight.delete("packs");
      packs = { packs: packs.packs ?? [], loading: false, error: errText(e) };
      notify();
    },
  );
}

/** Revalida o que já foi carregado (chamado ao reabrir o painel). */
export function revalidate(): void {
  for (const [k, src] of sources) if (lists.get(k)?.items) loadList(src, true);
  if (packs.packs) loadPacks(true);
}

export function useList(source: PickerSource | null): ListState {
  const k = source ? sourceKey(source) : "";
  return useSyncExternalStore(subscribe, () => (k ? (lists.get(k) ?? EMPTY) : EMPTY));
}

export function usePacks(): PacksState {
  return useSyncExternalStore(subscribe, () => packs);
}

/** Todas as figurinhas já carregadas (recentes, favoritas e pacotes), sem repetir — base da busca. */
export function allStickers(): PickerMediaItem[] {
  const seen = new Set<string>();
  const out: PickerMediaItem[] = [];
  for (const [k, st] of lists) {
    if (k === "recentGifs" || !st.items) continue;
    for (const it of st.items) {
      if (it.kind !== "sticker" || seen.has(it.id)) continue;
      seen.add(it.id);
      out.push(it);
    }
  }
  return out;
}

/** Muda a favorita na hora (otimista) e desfaz se o backend recusar. */
export async function setFavorite(item: PickerMediaItem, favorite: boolean): Promise<void> {
  const apply = (fav: boolean) => {
    for (const [k, st] of lists) {
      if (!st.items) continue;
      let items = st.items.map((it) => (it.id === item.id ? { ...it, favorite: fav } : it));
      if (k === "favoriteStickers") {
        items = fav ? (items.some((it) => it.id === item.id) ? items : [{ ...item, favorite: true }, ...items]) : items.filter((it) => it.id !== item.id);
      }
      lists.set(k, { ...st, items });
    }
    notify();
  };
  apply(favorite);
  try {
    await pickerBackend.api.setStickerFavorite(item.id, favorite);
  } catch (e) {
    apply(!favorite);
    throw e;
  }
}

/** Depois de enviar: o item sobe para o começo dos recentes do seu tipo. */
export function markUsed(item: PickerMediaItem): void {
  const k = item.kind === "gif" ? "recentGifs" : "recentStickers";
  const st = lists.get(k);
  if (!st?.items) return;
  const used = { ...item, lastUsed: Math.floor(Date.now() / 1000) };
  lists.set(k, { ...st, items: [used, ...st.items.filter((it) => it.id !== item.id)] });
  notify();
}

/** Só para testes. */
export function resetPickerStore(): void {
  lists.clear();
  sources.clear();
  inflight.clear();
  packs = { packs: null, loading: false, error: null };
}
