// Rótulos em pt-BR — porte de `crates/ui/src/conversation/labels.rs`: datas, horas, tamanhos,
// durações, presença, reações agrupadas e a cor estável de cada remetente.
import type { ChatActivity, ChatKind, Jid, Reaction } from "@/lib/types";

const MONTHS = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
// Sozinho (separador de dia), com maiúscula, como o WhatsApp e a lista de conversas (`lib/format`).
const WEEKDAYS = ["Domingo", "Segunda-feira", "Terça-feira", "Quarta-feira", "Quinta-feira", "Sexta-feira", "Sábado"];

const pad = (n: number) => String(n).padStart(2, "0");

export const toDate = (ts: number) => new Date(ts * 1000);

/** "2026-11-18" no fuso local: identidade do dia para separadores. */
export function dayKey(ts: number): string {
  const d = toDate(ts);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

function startOfDay(d: Date): number {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** Dias de calendário entre `day` e `today` (positivo = passado). Imune a horário de verão. */
export function daysBetween(day: Date, today: Date): number {
  return Math.round((startOfDay(today) - startOfDay(day)) / 86_400_000);
}

/** Separador de dia: "Hoje", "Ontem", o dia da semana na última semana e, antes, a data. */
export function dayLabel(day: Date, today: Date): string {
  const ago = daysBetween(day, today);
  if (ago === 0) return "Hoje";
  if (ago === 1) return "Ontem";
  if (ago >= 2 && ago <= 6) return WEEKDAYS[day.getDay()]!;
  return fullDate(day, today);
}

export function fullDate(day: Date, today: Date): string {
  const base = `${day.getDate()} de ${MONTHS[day.getMonth()]}`;
  return day.getFullYear() === today.getFullYear() ? base : `${base} de ${day.getFullYear()}`;
}

/** "14:05" no fuso local. */
export function timeHM(ts: number): string {
  const d = toDate(ts);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** "18/11/2026 14:05". */
export function dateTime(ts: number): string {
  const d = toDate(ts);
  return `${pad(d.getDate())}/${pad(d.getMonth() + 1)}/${d.getFullYear()} ${timeHM(ts)}`;
}

/** Subtítulo de presença: "online" ou "visto por último hoje às 14:05". */
export function presenceLabel(online: boolean, lastSeen: number | null, now: Date): string | null {
  if (online) return "online";
  if (lastSeen == null || lastSeen <= 0) return null;
  const when = toDate(lastSeen);
  const hm = timeHM(lastSeen);
  const ago = daysBetween(when, now);
  if (ago <= 0) return `visto por último hoje às ${hm}`;
  if (ago === 1) return `visto por último ontem às ${hm}`;
  return `visto por último em ${pad(when.getDate())}/${pad(when.getMonth() + 1)}/${when.getFullYear()} às ${hm}`;
}

/** "1,5 MB", "820 KB", "12 B" — vírgula decimal. */
export function fileSize(bytes: number): string {
  const units = ["KB", "MB", "GB", "TB"];
  if (bytes < 1024) return `${bytes} B`;
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit + 1 < units.length) {
    value /= 1024;
    unit++;
  }
  const text = value >= 100 || unit === 0 ? String(Math.round(value)) : value.toFixed(1).replace(".", ",");
  return `${text} ${units[unit]}`;
}

/** "0:07", "12:30", "1:02:03". */
export function duration(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor(s / 60) % 60;
  const r = s % 60;
  return h > 0 ? `${h}:${pad(m)}:${pad(r)}` : `${m}:${pad(r)}`;
}

export interface ReactionGroup {
  emoji: string;
  senders: { jid: Jid; name: string }[];
}

/** Agrupa por emoji, do mais usado para o menos; empate fica com quem apareceu primeiro. */
export function groupReactions(reactions: Reaction[]): ReactionGroup[] {
  const sorted = reactions.filter((r) => r.emoji !== "").sort((a, b) => a.ts - b.ts);
  const groups: ReactionGroup[] = [];
  for (const r of sorted) {
    const g = groups.find((x) => x.emoji === r.emoji);
    const who = { jid: r.sender, name: r.senderName };
    if (g) g.senders.push(who);
    else groups.push({ emoji: r.emoji, senders: [who] });
  }
  // `sort` é estável: o empate mantém a ordem de chegada.
  return groups.sort((a, b) => b.senders.length - a.senders.length);
}

export const SENDER_COLORS = 10;

/** Índice (0–9) da cor do nome em grupos; FNV-1a sobre o JID, estável entre sessões. */
export function senderColorIndex(jid: Jid): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < jid.length; i++) {
    h ^= jid.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h % SENDER_COLORS;
}

export const senderColor = (jid: Jid) => `var(--sender-${senderColorIndex(jid)})`;

/** "+55 11 98765-4321" a partir de "5511987654321@s.whatsapp.net", para quem não tem nome. */
export function phoneFromJid(jid: Jid): string {
  const user = jid.split("@")[0]?.split(":")[0] ?? jid;
  if (!/^\d+$/.test(user)) return user;
  if (user.startsWith("55") && (user.length === 12 || user.length === 13)) {
    const ddd = user.slice(2, 4);
    const rest = user.slice(4);
    return `+55 ${ddd} ${rest.slice(0, rest.length - 4)}-${rest.slice(-4)}`;
  }
  return `+${user}`;
}

export interface ActiveParticipant {
  jid: Jid;
  activity: ChatActivity;
}

/** "digitando…", "Ana está gravando áudio…", "Ana e mais 2 estão digitando…". */
export function activityLabel(kind: ChatKind, active: ActiveParticipant[], nameOf: (jid: Jid) => string): string | null {
  const list = active.filter((a) => a.activity !== "idle").sort((a, b) => a.jid.localeCompare(b.jid));
  const first = list[0];
  if (!first) return null;
  const verb = first.activity === "recording" ? "gravando áudio…" : "digitando…";
  if (kind !== "group") return verb;
  const name = nameOf(first.jid);
  if (list.length === 1) return `${name} está ${verb}`;
  return `${name} e mais ${list.length - 1} estão ${verb}`;
}

export const STATUS_LABEL = {
  failed: "Falhou",
  pending: "Enviando",
  sent: "Enviada",
  delivered: "Entregue",
  read: "Lida",
  played: "Reproduzida",
} as const;
