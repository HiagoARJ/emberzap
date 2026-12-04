// Mescla de páginas de mensagens. A recarga depois de `messagesChanged` traz só as últimas;
// o resto do que já foi paginado fica, e mensagens iguais mantêm a mesma referência para que as
// bolhas memorizadas não redesenhem (é isso que evita a "piscada").
import type { Message } from "@/lib/types";

const same = (a: Message, b: Message) => a.key.id === b.key.id && a.key.fromMe === b.key.fromMe;

/** Garante ordem cronológica (o backend entrega assim, mas uma página invertida não quebra nada). */
export function chronological(list: Message[]): Message[] {
  if (list.length > 1 && list[0]!.timestamp > list[list.length - 1]!.timestamp) return [...list].reverse();
  return list;
}

/** Igualdade estrutural de dados JSON (objetos, listas, primitivos). Sem serializar: miniaturas
 *  em base64 de vários KB seriam copiadas e escapadas a cada recarga com `JSON.stringify`. */
export function deepEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a)) {
    if (!Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (!deepEqual(a[i], b[i])) return false;
    return true;
  }
  if (Array.isArray(b)) return false;
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  if (ka.length !== kb.length) return false;
  for (const k of ka) if (!deepEqual((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k])) return false;
  return true;
}

function keepIdentity(fresh: Message[], current: Message[]): Message[] {
  if (!current.length) return fresh;
  const byId = new Map(current.map((m) => [m.key.id, m]));
  return fresh.map((m) => {
    const old = byId.get(m.key.id);
    return old && deepEqual(old, m) ? old : m;
  });
}

export interface MergeResult {
  messages: Message[];
  /** Mensagens novas no fim, recebidas (não nossas). */
  incoming: number;
  /** Alguma mensagem nova no fim é nossa. */
  ours: boolean;
  /** A janela nova não encostou no que já havia (chegou mais que uma página): o histórico
   *  antigo foi descartado e precisa ser paginado de novo. */
  gap: boolean;
}

/** Junta as últimas mensagens (`latest`, cronológicas) ao que já está carregado. */
export function mergeLatest(current: Message[], latestRaw: Message[]): MergeResult {
  const latest = keepIdentity(chronological(latestRaw), current);
  const newestKnown = current[current.length - 1];
  const knownIds = new Set(current.map((m) => m.key.id));
  // Novas são só as que vêm depois da última conhecida; a página pode trazer também mensagens
  // mais antigas que o que estava carregado, e essas não são "novas".
  const after = newestKnown ? latest.findIndex((m) => same(m, newestKnown)) : -1;
  const fresh = !newestKnown
    ? []
    : after >= 0
      ? latest.slice(after + 1)
      : latest.filter((m) => !knownIds.has(m.key.id) && m.timestamp >= newestKnown.timestamp);
  const incoming = fresh.filter((m) => !m.key.fromMe).length;
  const ours = fresh.some((m) => m.key.fromMe);

  const oldestFetched = latest[0];
  if (!oldestFetched) return { messages: current.length ? current : latest, incoming: 0, ours: false, gap: false };
  const pos = current.findIndex((m) => same(m, oldestFetched));
  if (pos < 0) {
    const newest = current[current.length - 1];
    // A página nova é toda posterior ao que estava na tela: chegou mais de uma página.
    if (!newest || (newest.timestamp < oldestFetched.timestamp && !latest.some((m) => knownIds.has(m.key.id)))) {
      return { messages: latest, incoming, ours, gap: current.length > 0 };
    }
    // A âncora sumiu (ex.: apagada do banco): guarda só o que é claramente mais antigo.
    const latestIds = new Set(latest.map((m) => m.key.id));
    const head = current.filter((m) => m.timestamp < oldestFetched.timestamp && !latestIds.has(m.key.id));
    return { messages: [...head, ...latest], incoming, ours, gap: false };
  }
  const merged = [...current.slice(0, pos), ...latest];
  const unchanged = merged.length === current.length && merged.every((m, i) => m === current[i]);
  return { messages: unchanged ? current : merged, incoming, ours, gap: false };
}

/** Página anterior (`older`, cronológica) antes do que já está carregado, sem duplicar. */
export function mergeOlder(older: Message[], current: Message[]): Message[] {
  const ids = new Set(current.map((m) => m.key.id));
  return [...chronological(older).filter((m) => !ids.has(m.key.id)), ...current];
}
