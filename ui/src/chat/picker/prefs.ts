// Preferências locais do painel (só neste computador): emoji recentes, tom escolhido por emoji
// e a última aba usada. Tudo em localStorage dentro de try/catch — numa janela sem armazenamento
// o painel funciona igual, só não lembra.
import { removeTones, toneOf, type Tone } from "./emoji";

/** Mesma chave do seletor antigo, para não perder os recentes de quem já usava. */
export const RECENT_KEY = "emberzap.recentEmoji";
export const TONES_KEY = "emberzap.emojiTones";
export const TAB_KEY = "emberzap.picker.tab";
export const RECENT_MAX = 36;

type Store = Pick<Storage, "getItem" | "setItem">;

function storage(): Store | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

function readJson(key: string): unknown {
  try {
    const raw = storage()?.getItem(key);
    return raw ? (JSON.parse(raw) as unknown) : null;
  } catch {
    return null;
  }
}

function writeJson(key: string, value: unknown) {
  try {
    storage()?.setItem(key, JSON.stringify(value));
  } catch {
    // Sem armazenamento (janela privada, cota cheia): só não persiste.
  }
}

/** Muda a cada gravação; o painel compara ao reabrir para saber se precisa refazer as linhas. */
let version = 0;
export const prefsVersion = () => version;

export function readRecent(): string[] {
  const list = readJson(RECENT_KEY);
  return Array.isArray(list) ? list.filter((x): x is string => typeof x === "string" && x.length > 0).slice(0, RECENT_MAX) : [];
}

/** Põe o emoji no começo dos recentes (o mesmo emoji com outro tom substitui o anterior). */
export function rememberEmoji(emoji: string): string[] {
  const base = removeTones(emoji);
  const list = [emoji, ...readRecent().filter((e) => removeTones(e) !== base)].slice(0, RECENT_MAX);
  writeJson(RECENT_KEY, list);
  version++;
  return list;
}

export function readTones(): Record<string, Tone> {
  const raw = readJson(TONES_KEY);
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return {};
  const out: Record<string, Tone> = {};
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (typeof v === "number" && v >= 1 && v <= 5) out[k] = v as Tone;
  }
  return out;
}

/** Guarda o tom escolhido para o emoji-base (tom 0 apaga a preferência). */
export function rememberTone(emoji: string): Record<string, Tone> {
  const base = removeTones(emoji);
  const tone = toneOf(emoji);
  const map = readTones();
  if (tone) map[base] = tone;
  else delete map[base];
  writeJson(TONES_KEY, map);
  version++;
  return map;
}

export type PickerTab = "emoji" | "gif" | "sticker";

export function readTab(): PickerTab {
  try {
    const v = storage()?.getItem(TAB_KEY);
    return v === "gif" || v === "sticker" ? v : "emoji";
  } catch {
    return "emoji";
  }
}

export function writeTab(tab: PickerTab) {
  try {
    storage()?.setItem(TAB_KEY, tab);
  } catch {
    // idem
  }
}
