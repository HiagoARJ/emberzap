// Simulação pura de `list_gallery` e `delete_for_me`, para o backend simulado da casca
// (`lib/mock.ts`) e o laboratório da galeria (`lab.tsx`). Não guarda estado: recebe todas as
// mensagens e devolve a página pedida, com a mesma regra de cursor do backend real.
import { normalizeText } from "@/lib/format";
import type { GalleryItem, GalleryQuery, MediaKind, Message, MessageKey } from "@/lib/types";

/** Mensagens de uma conversa com o nome dela (a galeria mostra "remetente · conversa"). */
export interface GallerySource {
  chatName: string;
  messages: readonly Message[];
}

const MEDIA_TAB_KINDS: ReadonlySet<MediaKind> = new Set(["image", "video", "gif", "sticker"]);

const URL_RE = /\b(?:https?:\/\/|www\.)[^\s<>"']+/i;

/** Primeira URL de um texto, sem a pontuação colada no fim ("veja x.com/a." → "x.com/a"). */
export function firstUrl(text: string): string | null {
  const m = URL_RE.exec(text);
  if (!m) return null;
  let url = m[0];
  // Fecha-parênteses só sai se sobrar (links da Wikipédia têm parênteses balanceados).
  const count = (s: string, ch: string) => s.split(ch).length - 1;
  for (;;) {
    const last = url.at(-1)!;
    const open = last === ")" ? "(" : last === "]" ? "[" : null;
    if (/[.,;:!?…]/.test(last) || (open && count(url, last) > count(url, open))) url = url.slice(0, -1);
    else break;
  }
  return /^(?:https?:\/\/|www\.)./i.test(url) ? url : null;
}

/** Item da galeria para a aba pedida, ou `null` se a mensagem não entra nela. */
export function toGalleryItem(m: Message, chatName: string, tab: GalleryQuery["tab"]): GalleryItem | null {
  const base = { key: m.key, chatName, senderName: m.key.fromMe ? "Você" : m.senderName, timestamp: m.timestamp };
  const c = m.content;
  if (tab === "links") {
    const text = c.type === "text" ? c.text : c.type === "media" ? c.media.caption : null;
    const url = text ? firstUrl(text) : null;
    return url ? { ...base, media: null, url, text } : null;
  }
  if (c.type !== "media") return null;
  const ok = tab === "documents" ? c.media.kind === "document" : MEDIA_TAB_KINDS.has(c.media.kind);
  return ok ? { ...base, media: c.media, url: null, text: c.media.caption } : null;
}

function matches(it: GalleryItem, needle: string): boolean {
  const hay = [it.media?.caption, it.media?.fileName, it.url, it.text, it.senderName];
  return hay.some((s) => s && normalizeText(s).includes(needle));
}

const sameKey = (a: MessageKey, b: MessageKey) => a.chat === b.chat && a.id === b.id && a.fromMe === b.fromMe;

/** Desempate estável entre itens do mesmo instante (o id é único dentro da conversa). */
const tie = (a: GalleryItem, b: GalleryItem) => (a.key.chat === b.key.chat ? (a.key.id < b.key.id ? -1 : a.key.id > b.key.id ? 1 : 0) : a.key.chat < b.key.chat ? -1 : 1);

export function compareGallery(sort: GalleryQuery["sort"], tab: GalleryQuery["tab"]) {
  const newest = (a: GalleryItem, b: GalleryItem) => b.timestamp - a.timestamp || -tie(a, b);
  if (sort === "oldest") return (a: GalleryItem, b: GalleryItem) => a.timestamp - b.timestamp || tie(a, b);
  if (sort === "largest" && tab === "documents") return (a: GalleryItem, b: GalleryItem) => (b.media?.size ?? 0) - (a.media?.size ?? 0) || newest(a, b);
  return newest;
}

/**
 * `list_gallery` simulado. Página de até `limit` itens depois do `cursor` (o último item da página
 * anterior); cursor que não existe mais devolve página vazia, como o backend real.
 */
export function mockGallery(query: GalleryQuery, sources: Iterable<GallerySource>): GalleryItem[] {
  const needle = query.search ? normalizeText(query.search) : "";
  const all: GalleryItem[] = [];
  for (const src of sources) {
    for (const m of src.messages) {
      if (query.chat && m.key.chat !== query.chat) continue;
      const it = toGalleryItem(m, src.chatName, query.tab);
      if (it && (!needle || matches(it, needle))) all.push(it);
    }
  }
  all.sort(compareGallery(query.sort, query.tab));
  let start = 0;
  if (query.cursor) {
    const i = all.findIndex((it) => sameKey(it.key, query.cursor!));
    if (i < 0) return [];
    start = i + 1;
  }
  return all.slice(start, start + Math.max(0, query.limit));
}

/** `delete_for_me` simulado: a lista sem as mensagens apagadas (a mesma, se nada saiu). */
export function withoutMessages(messages: readonly Message[], keys: readonly MessageKey[]): Message[] {
  if (!keys.length) return messages as Message[];
  const drop = new Set(keys.map((k) => `${k.chat}\u0001${k.id}\u0001${k.fromMe ? 1 : 0}`));
  const out = messages.filter((m) => !drop.has(`${m.key.chat}\u0001${m.key.id}\u0001${m.key.fromMe ? 1 : 0}`));
  return out.length === messages.length ? (messages as Message[]) : out;
}
