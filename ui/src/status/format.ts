/**
 * Formatação pura das seções Status e Canais (testada em `status.test.ts`).
 *
 *   formatStatusTime(ts, now?)   → "Hoje às 21:26" | "Ontem às 18:00" | "12/11 às 09:00"
 *   formatFollowers(n)           → "1 seguidor" | "980 seguidores" | "232 mil seguidores" | "1,2 mi seguidores"
 *   formatCompactCount(n)        → "980" | "12,3 mil" | "232 mil" | "1,2 mi" | "3 bi"
 */
import { formatClock, isSameDay } from "@/lib/format";

const pad2 = (n: number) => String(n).padStart(2, "0");

export function formatStatusTime(ts: number, now: Date = new Date()): string {
  const nowSecs = Math.floor(now.getTime() / 1000);
  const clock = formatClock(ts);
  if (isSameDay(ts, nowSecs)) return `Hoje às ${clock}`;
  const y = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1, 12).getTime() / 1000;
  if (isSameDay(ts, y)) return `Ontem às ${clock}`;
  const d = new Date(ts * 1000);
  return `${pad2(d.getDate())}/${pad2(d.getMonth() + 1)} às ${clock}`;
}

/** Uma casa decimal só abaixo de 100 e sem ",0" ("12,3 mil", "232 mil", "1 mi"). */
function scaled(v: number): string {
  if (v >= 100) return String(Math.floor(v));
  const t = Math.floor(v * 10) / 10;
  return (Number.isInteger(t) ? String(t) : t.toFixed(1)).replace(".", ",");
}

export function formatCompactCount(n: number): string {
  const v = Math.max(0, Math.floor(n));
  if (v < 1000) return String(v);
  if (v < 1_000_000) return `${scaled(v / 1000)} mil`;
  if (v < 1_000_000_000) return `${scaled(v / 1_000_000)} mi`;
  return `${scaled(v / 1_000_000_000)} bi`;
}

export function formatFollowers(n: number | null | undefined): string {
  if (n == null) return "";
  return n === 1 ? "1 seguidor" : `${formatCompactCount(n)} seguidores`;
}
