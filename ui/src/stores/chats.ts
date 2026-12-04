/**
 * Lista de conversas, contatos e atividade ("digitando…") por conversa.
 *
 *   const chats = useChats((s) => s.chats);            // todas, ordenadas (fixadas › recentes)
 *   const chat = useChats((s) => s.byJid.get(jid));
 *   const act = useChats((s) => s.activity[jid]);       // { activity, participant, expiresAt } | undefined
 *   useChats.getState().scheduleReload();               // em `chatsChanged`/`contactsChanged`
 *
 * A lista só é relida por evento (agrupado em ~60 ms) e nunca por render. Os objetos de conversa
 * que não mudaram mantêm a identidade entre recargas, então as linhas memorizadas não re-renderizam.
 * As funções puras (filtro, ordenação, contagem, atividade) são exportadas e testadas.
 */
import { create } from "zustand";
import { api } from "@/lib/ipc";
import { normalizeText, queryMatcher } from "@/lib/format";
import type { BackendEvent, Chat, ChatActivity, ChatList, Contact, Jid } from "@/lib/types";
import { reportError } from "./notify";

/** Chips da lista: Tudo / Não lidas / Favoritas e, no "▾", Grupos / Canais / Contatos. */
export type ChatFilter = "all" | "unread" | "favorites" | "groups" | "channels" | "contacts" | `list:${string}`;

/** Filtro de uma lista do usuário (`ChatList.id`). */
export const listFilter = (id: string): ChatFilter => `list:${id}`;
export const listIdOf = (f: ChatFilter): string | null => (f.startsWith("list:") ? f.slice(5) : null);

/** Máximo de conversas fixadas, como no WhatsApp. */
export const MAX_PINNED = 3;

export interface ActivityEntry {
  activity: Exclude<ChatActivity, "idle">;
  participant: Jid;
  /** ms (Date.now()). Sem novo aviso, a atividade some sozinha. */
  expiresAt: number;
}

export type ActivityMap = Readonly<Record<Jid, ActivityEntry>>;

export const ACTIVITY_TTL_MS = 10_000;

/* ------------------------------------------------------------------------------------------
   Funções puras
   ------------------------------------------------------------------------------------------ */

export function sortChats(chats: Chat[]): Chat[] {
  return [...chats].sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.lastTs - a.lastTs || a.displayName.localeCompare(b.displayName));
}

export function isMuted(chat: Chat, nowSecs: number): boolean {
  return chat.mutedUntil != null && chat.mutedUntil > nowSecs;
}

export function isGroupLike(chat: Chat): boolean {
  return chat.kind === "group";
}

export interface ChatQuery {
  query: string;
  filter: ChatFilter;
  /** `null` = arquivadas e não arquivadas (a busca acha as duas, como no WhatsApp). */
  archived: boolean | null;
  /** Conversas favoritas (`settings.favoriteChats`), para o filtro "Favoritas". */
  favorites?: ReadonlySet<Jid>;
}

/**
 * Canais ficam na seção Canais, como no WhatsApp: na lista de conversas só aparecem pelo filtro
 * "Canais" (▾) ou na busca.
 */
export function passesFilter(c: Chat, filter: ChatFilter, favorites?: ReadonlySet<Jid>): boolean {
  switch (filter) {
    case "all":
      return c.kind !== "newsletter";
    case "unread":
      return c.unread > 0 && c.kind !== "newsletter";
    case "favorites":
      return !!favorites?.has(c.jid);
    case "groups":
      return isGroupLike(c);
    case "channels":
      return c.kind === "newsletter";
    case "contacts":
      return c.kind === "direct";
    default: {
      const id = listIdOf(filter);
      return id !== null && (c.lists ?? []).includes(id);
    }
  }
}

/** Nome normalizado por objeto de conversa (a reconciliação mantém a identidade: cache barato). */
const normCache = new WeakMap<Chat, string>();
function normName(c: Chat): string {
  let n = normCache.get(c);
  if (n === undefined) normCache.set(c, (n = normalizeText(c.displayName)));
  return n;
}

export function filterChats(chats: Chat[], q: ChatQuery): Chat[] {
  const match = queryMatcher(q.query);
  // Buscando em "Tudo", os canais entram também (como arquivadas com `archived: null`).
  const filter = match && q.filter === "all" ? null : q.filter;
  return chats.filter((c) => {
    if (q.archived !== null && c.archived !== q.archived) return false;
    if (filter && !passesFilter(c, filter, q.favorites)) return false;
    return !match || match(normName(c), c.jid);
  });
}

/** Conversas fixadas fora das arquivadas (o limite de 3 vale para elas). */
export function pinnedCount(chats: Chat[]): number {
  let n = 0;
  for (const c of chats) if (c.pinned && !c.archived) n++;
  return n;
}

/**
 * Total do selo da barra de tarefas e do título: mensagens não lidas das conversas que
 * notificam — arquivadas, silenciadas e canais ficam de fora, como no WhatsApp.
 */
export function countUnread(chats: Chat[], nowSecs: number): number {
  let n = 0;
  for (const c of chats) if (!c.archived && c.kind !== "newsletter" && !isMuted(c, nowSecs)) n += c.unread;
  return n;
}

export function archivedSummary(chats: Chat[]): { count: number; unreadChats: number } {
  let count = 0;
  let unreadChats = 0;
  for (const c of chats) {
    if (!c.archived) continue;
    count++;
    if (c.unread > 0) unreadChats++;
  }
  return { count, unreadChats };
}

export function applyActivity(
  map: ActivityMap,
  ev: { chat: Jid; participant: Jid; activity: ChatActivity },
  nowMs: number,
): ActivityMap {
  if (ev.activity === "idle") {
    if (!(ev.chat in map)) return map;
    // Num grupo, o "parou" de um participante não apaga o "digitando" de outro.
    if (map[ev.chat]!.participant !== ev.participant) return map;
    const rest = { ...map };
    delete rest[ev.chat];
    return rest;
  }
  return { ...map, [ev.chat]: { activity: ev.activity, participant: ev.participant, expiresAt: nowMs + ACTIVITY_TTL_MS } };
}

export function pruneActivity(map: ActivityMap, nowMs: number): ActivityMap {
  let changed = false;
  const out: Record<Jid, ActivityEntry> = {};
  for (const [jid, a] of Object.entries(map)) {
    if (a.expiresAt > nowMs) out[jid] = a;
    else changed = true;
  }
  return changed ? out : map;
}

function sameLast(a: Chat["lastMessage"], b: Chat["lastMessage"]): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.fromMe === b.fromMe &&
    a.senderName === b.senderName &&
    a.senderSaved === b.senderSaved &&
    a.status === b.status &&
    a.kind === b.kind &&
    a.text === b.text &&
    a.durationSecs === b.durationSecs
  );
}

function sameChat(a: Chat, b: Chat): boolean {
  return (
    sameLast(a.lastMessage, b.lastMessage) &&
    a.disappearingSecs === b.disappearingSecs &&
    (a.lists ?? []).join(",") === (b.lists ?? []).join(",") &&
    a.displayName === b.displayName &&
    a.lastTs === b.lastTs &&
    a.lastPreview === b.lastPreview &&
    a.unread === b.unread &&
    a.archived === b.archived &&
    a.pinned === b.pinned &&
    a.mutedUntil === b.mutedUntil &&
    a.avatarUrl === b.avatarUrl &&
    a.kind === b.kind
  );
}

/** Reaproveita o objeto anterior quando nada mudou (mantém o `memo` das linhas efetivo). */
export function reconcileChats(prev: ReadonlyMap<Jid, Chat>, next: Chat[]): Chat[] {
  return next.map((c) => {
    const old = prev.get(c.jid);
    return old && sameChat(old, c) ? old : c;
  });
}

/* ------------------------------------------------------------------------------------------
   Store
   ------------------------------------------------------------------------------------------ */

interface ChatsStore {
  chats: Chat[];
  byJid: ReadonlyMap<Jid, Chat>;
  loaded: boolean;
  contacts: ReadonlyMap<Jid, Contact>;
  activity: ActivityMap;
  /** Listas do usuário ("Adicionar à lista"), relidas junto com as conversas. */
  lists: ChatList[];
  reloadLists: () => Promise<void>;
  reload: () => Promise<void>;
  scheduleReload: () => void;
  reloadContacts: () => Promise<void>;
  onActivity: (ev: Extract<BackendEvent, { type: "activity" }>) => void;
  /** Pede a foto uma vez por JID (só se a conversa ainda não tem `avatarUrl`). */
  requestAvatar: (jid: Jid) => void;
  /** Esvazia tudo (ex.: depois de sair da conta). */
  reset: () => void;
}

let inflight: Promise<void> | null = null;
let again = false;
let reloadTimer: ReturnType<typeof setTimeout> | null = null;
let pruneTimer: ReturnType<typeof setInterval> | null = null;
const avatarAsked = new Set<Jid>();
const avatarQueue: Jid[] = [];
let avatarTimer: ReturnType<typeof setTimeout> | null = null;

export const useChats = create<ChatsStore>((set, get) => ({
  chats: [],
  byJid: new Map(),
  loaded: false,
  contacts: new Map(),
  activity: {},
  lists: [],

  reload: () => {
    if (inflight) {
      again = true;
      return inflight;
    }
    inflight = (async () => {
      do {
        again = false;
        try {
          const list = sortChats(await api.listChats());
          const chats = reconcileChats(get().byJid, list);
          set({ chats, byJid: new Map(chats.map((c) => [c.jid, c])), loaded: true });
        } catch (e) {
          reportError("sync", e);
          set({ loaded: true });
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
      void get().reloadLists();
    }, 60);
  },

  reloadLists: async () => {
    try {
      const lists = await api.listChatLists();
      const prev = get().lists;
      const same = prev.length === lists.length && prev.every((l, i) => l.id === lists[i]!.id && l.name === lists[i]!.name && l.color === lists[i]!.color && l.chatCount === lists[i]!.chatCount);
      if (!same) set({ lists });
    } catch {
      /* backend sem listas: o menu só não mostra nenhuma */
    }
  },

  reloadContacts: async () => {
    try {
      const list = await api.listContacts();
      set({ contacts: new Map(list.map((c) => [c.jid, c])) });
    } catch {
      /* contatos só enriquecem o "Fulano está digitando"; sem eles a lista funciona. */
    }
  },

  onActivity: (ev) => {
    const next = applyActivity(get().activity, ev, Date.now());
    if (next === get().activity) return;
    set({ activity: next });
    if (!pruneTimer && Object.keys(next).length) {
      pruneTimer = setInterval(() => {
        const pruned = pruneActivity(get().activity, Date.now());
        if (pruned !== get().activity) set({ activity: pruned });
        if (!Object.keys(pruned).length && pruneTimer) {
          clearInterval(pruneTimer);
          pruneTimer = null;
        }
      }, 1000);
    }
  },

  requestAvatar: (jid) => {
    if (avatarAsked.has(jid)) return;
    avatarAsked.add(jid);
    avatarQueue.push(jid);
    // Agrupa: rolar a lista monta dezenas de linhas de uma vez, e cada uma pediria na hora.
    avatarTimer ??= setTimeout(() => {
      avatarTimer = null;
      const batch = avatarQueue.splice(0, avatarQueue.length);
      for (const j of batch) void api.fetchAvatar(j).catch(() => undefined);
    }, 250);
  },

  reset: () => {
    avatarAsked.clear();
    set({ chats: [], byJid: new Map(), contacts: new Map(), activity: {}, lists: [] });
  },
}));
