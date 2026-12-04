/**
 * Estado da seção Status.
 *
 *   useStatusFeed((s) => s.feed)              lista (relida em `statusChanged`, agrupado em ~80 ms)
 *   useStatusFeed.getState().start()          liga os eventos (contado: devolve o desligar)
 *   openStatusViewer(jid, index?)             abre o visualizador num contato (padrão: 1º não visto)
 *   openMyStatus(index?)                      abre os seus status
 *   closeStatusViewer()
 *   openTextComposer() / openMediaComposer()  publicar
 *
 * O visualizador trabalha sobre uma cópia da seção de onde foi aberto ("Recente", "Vistos" ou
 * "Silenciados"): ver um status não faz o contato pular de seção no meio da navegação.
 */
import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage } from "@/lib/ipc";
import type { Jid, MessageKey, Profile, StatusContact, StatusFeed, StatusItem } from "@/lib/types";
import { pickMedia, section, type PickedFile } from "./backend";
import { firstUnviewed, type ViewerPos } from "./playback";

const EMPTY_FEED: StatusFeed = { mine: [], recent: [], viewed: [], muted: [] };

export const sameKey = (a: MessageKey, b: MessageKey) => a.id === b.id && a.chat === b.chat && a.fromMe === b.fromMe;

interface FeedStore {
  feed: StatusFeed;
  loaded: boolean;
  error: string | null;
  profile: Profile | null;
  reload: () => Promise<void>;
  scheduleReload: () => void;
  start: () => () => void;
}

let inflight: Promise<void> | null = null;
let again = false;
let reloadTimer: ReturnType<typeof setTimeout> | null = null;
let users = 0;
let unsubscribe: Promise<() => void> | null = null;

function patchFeedItems(feed: StatusFeed, f: (it: StatusItem) => StatusItem): StatusFeed {
  const contacts = (list: StatusContact[]) =>
    list.map((c) => {
      const items = c.items.map(f);
      return items.some((x, i) => x !== c.items[i]) ? { ...c, items } : c;
    });
  return { mine: feed.mine.map(f), recent: contacts(feed.recent), viewed: contacts(feed.viewed), muted: contacts(feed.muted) };
}

const contactSig = (c: StatusContact) =>
  `${c.displayName}|${c.avatarUrl ?? ""}|${c.muted}|${c.items.map((i) => `${i.key.id}:${i.viewed ? 1 : 0}${i.content.type === "media" ? (i.content.media.localUrl ?? "") : ""}`).join(",")}`;

/** Mantém a identidade dos contatos que não mudaram (as linhas memorizadas não re-renderizam). */
export function reconcileFeed(prev: StatusFeed, next: StatusFeed): StatusFeed {
  const old = new Map<string, StatusContact>();
  for (const c of [...prev.recent, ...prev.viewed, ...prev.muted]) old.set(c.jid, c);
  const keep = (list: StatusContact[]) =>
    list.map((c) => {
      const o = old.get(c.jid);
      return o && contactSig(o) === contactSig(c) ? o : c;
    });
  const sameMine = prev.mine.length === next.mine.length && prev.mine.every((m, i) => m.key.id === next.mine[i]!.key.id);
  return { mine: sameMine ? prev.mine : next.mine, recent: keep(next.recent), viewed: keep(next.viewed), muted: keep(next.muted) };
}

export const useStatusFeed = create<FeedStore>((set, get) => ({
  feed: EMPTY_FEED,
  loaded: false,
  error: null,
  profile: null,

  reload: () => {
    if (inflight) {
      again = true;
      return inflight;
    }
    inflight = (async () => {
      do {
        again = false;
        try {
          const feed = reconcileFeed(get().feed, await section().api.listStatuses());
          set({ feed, loaded: true, error: null });
        } catch (e) {
          set({ loaded: true, error: errorMessage(e) });
          return;
        }
      } while (again);
    })().finally(() => {
      inflight = null;
    });
    return inflight;
  },

  scheduleReload: () => {
    if (reloadTimer) return;
    reloadTimer = setTimeout(() => {
      reloadTimer = null;
      void get().reload();
    }, 80);
  },

  start: () => {
    users++;
    if (users === 1) {
      unsubscribe = section().onEvent((e) => {
        if (e.type === "statusChanged") get().scheduleReload();
        else if (e.type === "mediaDownloaded") {
          const fix = (it: StatusItem): StatusItem =>
            sameKey(it.key, e.key) && it.content.type === "media"
              ? { ...it, content: { type: "media", media: { ...it.content.media, localPath: e.localPath, localUrl: e.localUrl } } }
              : it;
          set({ feed: patchFeedItems(get().feed, fix) });
          useStatusViewer.getState().patchItem(e.key, fix);
        } else if (e.type === "account") {
          void section().api.getProfile().then((profile) => set({ profile })).catch(() => undefined);
        }
      });
      unsubscribe.catch(() => undefined);
      void get().reload();
      void section()
        .api.getProfile()
        .then((profile) => set({ profile }))
        .catch(() => undefined);
    }
    return () => {
      users--;
      if (users === 0 && unsubscribe) {
        void unsubscribe.then((off) => off()).catch(() => undefined);
        unsubscribe = null;
      }
    };
  },
}));

/* ------------------------------------------------------------------------------------------
   Visualizador
   ------------------------------------------------------------------------------------------ */

interface ViewerStore {
  open: boolean;
  mine: boolean;
  queue: StatusContact[];
  pos: ViewerPos;
  go: (pos: ViewerPos) => void;
  patchItem: (key: MessageKey, f: (it: StatusItem) => StatusItem) => void;
  removeItem: (key: MessageKey) => void;
  /** Tira um contato da fila (silenciado). */
  removeContact: (jid: Jid) => void;
}

export const useStatusViewer = create<ViewerStore>((set, get) => ({
  open: false,
  mine: false,
  queue: [],
  pos: { c: 0, i: 0 },
  go: (pos) => set({ pos }),
  patchItem: (key, f) => {
    const { queue } = get();
    let changed = false;
    const next = queue.map((c) => {
      let here = false;
      const items = c.items.map((it) => {
        if (!sameKey(it.key, key)) return it;
        const n = f(it);
        if (n !== it) here = true;
        return n;
      });
      if (!here) return c;
      changed = true;
      return { ...c, items };
    });
    if (changed) set({ queue: next });
  },
  removeItem: (key) => {
    const { queue, pos } = get();
    const next = queue.map((c) => ({ ...c, items: c.items.filter((it) => !sameKey(it.key, key)) }));
    const cur = next[pos.c];
    if (!cur || cur.items.length === 0) {
      set({ open: false, queue: [] });
      return;
    }
    set({ queue: next, pos: { c: pos.c, i: Math.min(pos.i, cur.items.length - 1) } });
  },
  removeContact: (jid) => {
    const { queue, pos } = get();
    const idx = queue.findIndex((c) => c.jid === jid);
    if (idx < 0) return;
    const next = queue.filter((c) => c.jid !== jid);
    if (!next.length) {
      set({ open: false, queue: [] });
      return;
    }
    const c = idx < pos.c ? pos.c - 1 : Math.min(pos.c, next.length - 1);
    set({ queue: next, pos: { c, i: c === pos.c && idx !== pos.c ? pos.i : 0 } });
  },
}));

/** Abre o visualizador no contato `jid` (procura em Recente › Vistos › Silenciados). */
export function openStatusViewer(jid: Jid, index?: number): void {
  const { feed } = useStatusFeed.getState();
  for (const list of [feed.recent, feed.viewed, feed.muted]) {
    const c = list.findIndex((x) => x.jid === jid);
    if (c < 0) continue;
    const contact = list[c]!;
    const i = Math.max(0, Math.min(contact.items.length - 1, index ?? firstUnviewed(contact.items)));
    useStatusViewer.setState({ open: true, mine: false, queue: list.filter((x) => x.items.length > 0), pos: { c: list.slice(0, c).filter((x) => x.items.length > 0).length, i } });
    return;
  }
}

/** Abre o visualizador sobre a lista "Salvos" (os status que o usuário salvou, também os antigos). */
export function openSavedStatusViewer(list: StatusContact[], jid: Jid, index = 0): void {
  const queue = list.filter((x) => x.items.length > 0);
  const c = queue.findIndex((x) => x.jid === jid);
  if (c < 0) return;
  const i = Math.max(0, Math.min(queue[c]!.items.length - 1, index));
  useStatusViewer.setState({ open: true, mine: false, queue, pos: { c, i } });
}

export function openMyStatus(index = 0): void {
  const { feed, profile } = useStatusFeed.getState();
  if (!feed.mine.length) return;
  const me: StatusContact = {
    jid: profile?.jid ?? "me",
    displayName: "Meu status",
    avatarUrl: profile?.avatarUrl ?? null,
    items: feed.mine,
    allViewed: true,
    muted: false,
  };
  useStatusViewer.setState({ open: true, mine: true, queue: [me], pos: { c: 0, i: Math.min(index, feed.mine.length - 1) } });
}

export function closeStatusViewer(): void {
  if (useStatusViewer.getState().open) useStatusViewer.setState({ open: false, queue: [] });
}

/* ------------------------------------------------------------------------------------------
   Publicar
   ------------------------------------------------------------------------------------------ */

interface ComposerStore {
  mode: "text" | "media" | null;
  media: PickedFile | null;
}

export const useStatusComposer = create<ComposerStore>(() => ({ mode: null, media: null }));

export function openTextComposer(): void {
  useStatusComposer.setState({ mode: "text", media: null });
}

export async function openMediaComposer(file?: PickedFile): Promise<void> {
  try {
    const picked = file ?? (await pickMedia("image-video"));
    if (picked) useStatusComposer.setState({ mode: "media", media: picked });
  } catch (e) {
    toast.error("Não foi possível abrir o arquivo", { description: errorMessage(e) });
  }
}

export function closeComposer(): void {
  useStatusComposer.setState({ mode: null, media: null });
}
