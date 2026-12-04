// Linhas da linha do tempo: separadores de dia e mensagens agrupadas por remetente — porte de
// `crates/ui/src/conversation/rows.rs`.
import type { Message } from "@/lib/types";
import { dayKey, dayLabel, toDate } from "./labels";

export type Row =
  | { type: "day"; key: string; label: string }
  | {
      type: "msg";
      key: string;
      index: number;
      /** Primeira de uma sequência do mesmo remetente: ganha o "rabinho", mais espaço acima e,
       *  em grupos, o nome de quem enviou. */
      firstOfRun: boolean;
      /** Última da sequência: em grupos, é onde fica o avatar do remetente. */
      lastOfRun: boolean;
      day: string;
      /** Álbum: índices de todas as mídias da bolha, em ordem (`index` é o último). */
      album?: number[];
    };

export const isSystem = (m: Message) => m.content.type === "system";

function startsRun(prev: Message | undefined, m: Message): boolean {
  if (!prev) return true;
  if (isSystem(prev) || isSystem(m)) return true;
  if (prev.key.fromMe !== m.key.fromMe) return true;
  return !m.key.fromMe && prev.sender !== m.sender;
}

/** Intervalo máximo entre duas mídias seguidas para caírem no mesmo álbum. */
export const ALBUM_GAP_SECS = 120;
/** A partir de quantas mídias seguidas vira álbum (2–3 lado a lado; 4+ em 2×2 com "+N"). */
export const ALBUM_MIN = 2;

/** Foto ou vídeo que pode entrar num álbum (figurinha, GIF, citação e apagadas, não). */
export function albumable(m: Message): boolean {
  if (m.content.type !== "media" || m.quoted || m.status === "failed") return false;
  const k = m.content.media.kind;
  return k === "image" || k === "video";
}

function sameAlbum(a: Message, b: Message): boolean {
  return (
    albumable(a) &&
    albumable(b) &&
    a.key.fromMe === b.key.fromMe &&
    (a.key.fromMe || a.sender === b.sender) &&
    b.timestamp - a.timestamp <= ALBUM_GAP_SECS &&
    b.timestamp >= a.timestamp &&
    dayKey(a.timestamp) === dayKey(b.timestamp)
  );
}

/**
 * Índices das mídias agrupadas em álbuns: `start → [i, j, …]`. Não há campo de álbum no contrato,
 * então vale a heurística do WhatsApp: fotos/vídeos seguidos do mesmo remetente, sem nada entre
 * eles, até `ALBUM_GAP_SECS` um do outro.
 */
export function findAlbums(messages: readonly Message[]): Map<number, number[]> {
  const out = new Map<number, number[]>();
  let i = 0;
  while (i < messages.length) {
    let j = i;
    while (j + 1 < messages.length && sameAlbum(messages[j]!, messages[j + 1]!)) j++;
    if (j - i + 1 >= ALBUM_MIN) out.set(i, Array.from({ length: j - i + 1 }, (_, k) => i + k));
    i = j + 1;
  }
  return out;
}

export function buildRows(messages: Message[], today: Date): Row[] {
  const rows: Row[] = [];
  const albums = findAlbums(messages);
  let lastDay: string | null = null;
  let lastLabel = "";
  let prev: Message | undefined;
  let prevRow: Extract<Row, { type: "msg" }> | undefined;
  for (let index = 0; index < messages.length; index++) {
    const m = messages[index]!;
    const day = dayKey(m.timestamp);
    const newDay = day !== lastDay;
    if (newDay) {
      lastLabel = dayLabel(toDate(m.timestamp), today);
      rows.push({ type: "day", key: `day-${day}`, label: lastLabel });
      lastDay = day;
    }
    const firstOfRun = newDay || startsRun(prev, m);
    if (prevRow && firstOfRun) prevRow.lastOfRun = true;
    const album = albums.get(index);
    // O álbum é uma linha só: a chave é a do primeiro item; `index` aponta o último (hora,
    // tiques e status da bolha são dele).
    const last = album ? album[album.length - 1]! : index;
    const row: Extract<Row, { type: "msg" }> = { type: "msg", key: m.key.id, index: last, firstOfRun, lastOfRun: false, day: lastLabel };
    if (album) row.album = album;
    rows.push(row);
    prev = messages[last];
    prevRow = row;
    index = last;
  }
  if (prevRow) prevRow.lastOfRun = true;
  return rows;
}

/** Linha que contém a mensagem `id` (também dentro de um álbum). */
export function rowIndexOf(rows: readonly Row[], messages: readonly Message[], id: string): number {
  return rows.findIndex((r) => r.key === id || (r.type === "msg" && !!r.album?.some((i) => messages[i]?.key.id === id)));
}
