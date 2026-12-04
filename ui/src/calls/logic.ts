/**
 * Regras puras da seção de ligações (sem DOM, sem store) — tudo aqui tem teste em `logic.test.ts`.
 *
 *   callKind(entry)              → "missed" | "incoming" | "outgoing"
 *   callLabel(kind)              → "Ligação perdida" | "Ligação recebida" | "Ligação efetuada"
 *   groupCalls(entries)          → linhas da lista "Recentes" (ligações seguidas viram uma, com `count`)
 *   formatCallTime(ts, now?)     → "21:39" | "Ontem" | "segunda-feira" | "03/11/2026"
 *   outcomeText(entry)           → "4 min 12 s" | "Não atendida" | "Recusada" | ...
 *   formatCallDuration(secs)     → "45 s" | "3 min 5 s" | "1 h 2 min"
 *   formatElapsed(startedAt, ms) → "00:07" | "12:45" | "1:02:03" (cronômetro da ligação)
 *   createTicker(startedAt, cb)  → chama `cb("mm:ss")` a cada segundo novo; devolve o desligar
 *   deviceChoices(devices, cur)  → opções do menu de microfone/alto-falante
 */
import { formatChatTime, isSameDay } from "@/lib/format";
import type { ActiveCall, AudioDevice, CallLogEntry, Jid } from "@/lib/types";

export type CallKind = "missed" | "incoming" | "outgoing";

/** Recebida e não atendida aqui nem em outro aparelho (inclui a recusada, como no WhatsApp). */
export function callKind(e: Pick<CallLogEntry, "direction" | "outcome">): CallKind {
  if (e.direction === "outgoing") return "outgoing";
  return e.outcome === "missed" || e.outcome === "declined" ? "missed" : "incoming";
}

export function callLabel(kind: CallKind): string {
  return kind === "missed" ? "Ligação perdida" : kind === "incoming" ? "Ligação recebida" : "Ligação efetuada";
}

/** Linha da lista "Recentes": uma ou mais ligações seguidas do mesmo contato, tipo e dia. */
export interface CallGroup {
  /** Id da ligação mais recente do grupo. */
  id: string;
  peer: Jid;
  peerName: string;
  avatarUrl: string | null;
  video: boolean;
  kind: CallKind;
  /** Unix em segundos da mais recente. */
  timestamp: number;
  /** Soma dos `count` (o backend já pode ter agrupado algumas). */
  count: number;
  /** Da mais recente para a mais antiga. */
  items: CallLogEntry[];
}

/**
 * Agrupa como o WhatsApp: ligações consecutivas (na ordem do tempo) do mesmo contato, mesmo tipo
 * (voz/vídeo), mesma categoria (perdida/recebida/efetuada) e mesmo dia viram uma linha "(N)".
 * Aceita a lista já agrupada pelo backend (`count > 1`) e em qualquer ordem.
 */
export function groupCalls(entries: readonly CallLogEntry[]): CallGroup[] {
  const sorted = [...entries].sort((a, b) => b.timestamp - a.timestamp || (a.id < b.id ? 1 : -1));
  const out: CallGroup[] = [];
  for (const e of sorted) {
    const kind = callKind(e);
    const last = out[out.length - 1];
    if (last && last.peer === e.peer && last.video === e.video && last.kind === kind && isSameDay(last.timestamp, e.timestamp)) {
      last.items.push(e);
      last.count += Math.max(1, e.count);
      if (!last.avatarUrl && e.avatarUrl) last.avatarUrl = e.avatarUrl;
      continue;
    }
    out.push({
      id: e.id,
      peer: e.peer,
      peerName: e.peerName,
      avatarUrl: e.avatarUrl,
      video: e.video,
      kind,
      timestamp: e.timestamp,
      count: Math.max(1, e.count),
      items: [e],
    });
  }
  return out;
}

const WEEKDAY = /^(Domingo|Segunda-feira|Terça-feira|Quarta-feira|Quinta-feira|Sexta-feira|Sábado)$/;

/** Hora da lista de ligações: hoje a hora, "Ontem", dia da semana em minúsculas, depois a data. */
export function formatCallTime(ts: number, now: Date = new Date()): string {
  const s = formatChatTime(ts, now);
  return WEEKDAY.test(s) ? s.toLowerCase() : s;
}

export function formatCallDuration(secs: number): string {
  const s = Math.max(0, Math.round(secs));
  if (s < 60) return `${s} s`;
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (h) return m ? `${h} h ${m} min` : `${h} h`;
  const r = s % 60;
  return r ? `${m} min ${r} s` : `${m} min`;
}

/** Texto à direita de cada ligação no painel de detalhes. */
export function outcomeText(e: Pick<CallLogEntry, "direction" | "outcome" | "durationSecs">): string {
  switch (e.outcome) {
    case "answered":
      return e.durationSecs != null && e.durationSecs > 0 ? formatCallDuration(e.durationSecs) : "Atendida";
    case "missed":
      return e.direction === "incoming" ? "Perdida" : "Não atendida";
    case "declined":
      return "Recusada";
    case "unanswered":
      return "Não atendida";
    case "elsewhere":
      return "Atendida em outro aparelho";
  }
}

const pad2 = (n: number) => String(n).padStart(2, "0");

/** Cronômetro "mm:ss" (com horas quando passar de 1 h) desde `startedAt` (Unix em segundos). */
export function formatElapsed(startedAt: number, nowMs: number = Date.now()): string {
  const total = Math.max(0, Math.floor(nowMs / 1000 - startedAt));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  return h ? `${h}:${pad2(m)}:${pad2(s)}` : `${pad2(m)}:${pad2(s)}`;
}

/**
 * Relógio da ligação: chama `onTick` já com o valor atual e de novo a cada segundo que vira.
 * Confere 4x/s (não 1x) para não atrasar quase um segundo quando o intervalo escorrega.
 */
export function createTicker(startedAt: number, onTick: (text: string) => void, now: () => number = Date.now): () => void {
  let last = "";
  const tick = () => {
    const t = formatElapsed(startedAt, now());
    if (t !== last) {
      last = t;
      onTick(t);
    }
  };
  tick();
  const id = setInterval(tick, 250);
  return () => clearInterval(id);
}

/** Opção do menu de dispositivo (microfone/alto-falante) da janela da ligação. */
export interface DeviceChoice {
  /** `null` = padrão do Windows. */
  id: string | null;
  label: string;
  note: string | undefined;
  checked: boolean;
}

/**
 * Opções do menu: "Padrão do Windows" (marcado quando `current` é `null` ou some da lista — o
 * backend volta para o padrão) e cada dispositivo, com a nota "padrão" no que o Windows usa hoje.
 */
export function deviceChoices(devices: readonly AudioDevice[], current: string | null): DeviceChoice[] {
  const known = current != null && devices.some((d) => d.id === current);
  return [
    { id: null, label: "Padrão do Windows", note: undefined, checked: !known },
    ...devices.map((d) => ({ id: d.id, label: d.name, note: d.isDefault ? "padrão" : undefined, checked: known && d.id === current })),
  ];
}

/** Linha de estado da janela da ligação. `elapsed` = valor atual do cronômetro. */
export function callStatusText(call: Pick<ActiveCall, "state" | "direction" | "endReason">, elapsed: string | null): string {
  switch (call.state) {
    case "ringing":
      return call.direction === "incoming" ? "Ligação recebida" : "Tocando…";
    case "calling":
      return "Chamando…";
    case "connecting":
      return "Conectando…";
    case "active":
      return elapsed ?? "00:00";
    case "ended":
      return call.endReason || "Ligação encerrada";
  }
}
