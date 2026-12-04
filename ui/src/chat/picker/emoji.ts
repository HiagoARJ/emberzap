// Índice de emoji do painel: carrega `emoji-data.ts` sob demanda (um `import()` só, guardado),
// monta as seções e o índice de busca uma vez, e oferece busca, tons de pele e nomes.
import type { EmojiGroupId } from "./emoji-data";

export interface EmojiEntry {
  /** O caractere (sem tom). */
  e: string;
  /** Nome em pt-BR (dica e rótulo acessível). */
  name: string;
  /** Aceita tom de pele. */
  tone: boolean;
  /** Índice da seção em `EmojiData.groups`. */
  group: number;
  /** Nome normalizado, com espaço na frente (busca por prefixo de palavra). */
  nameKey: string;
  /** Nome + palavras extras, normalizados, com espaço na frente. */
  key: string;
}

export interface EmojiGroup {
  id: EmojiGroupId;
  label: string;
  items: EmojiEntry[];
}

export interface EmojiData {
  groups: EmojiGroup[];
  all: EmojiEntry[];
  /** Emoji (sem tom e sem FE0F) → entrada. */
  byChar: Map<string, EmojiEntry>;
}

type DataModule = typeof import("./emoji-data");

export const normalize = (s: string) =>
  s
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .replace(/[^\p{L}\p{N}#*]+/gu, " ")
    .trim();

const stripVs = (s: string) => s.replace(/️/g, "");

/** Emoji de bandeira de um código ISO de duas letras ("BR" → 🇧🇷). */
export function flagOf(region: string): string {
  return String.fromCodePoint(...[...region.toUpperCase()].map((c) => 0x1f1e6 + c.charCodeAt(0) - 65));
}

function parseLines(raw: string, group: number, out: EmojiEntry[]) {
  for (const line of raw.split("\n")) {
    const cut = line.indexOf(" ");
    if (cut <= 0) continue;
    let e = line.slice(0, cut);
    const tone = e.length > 1 && e.endsWith("*");
    if (tone) e = e.slice(0, -1);
    const rest = line.slice(cut + 1);
    const semi = rest.indexOf(";");
    const name = (semi < 0 ? rest : rest.slice(0, semi)).trim();
    const extra = semi < 0 ? "" : rest.slice(semi + 1);
    const nameKey = " " + normalize(name);
    out.push({ e, name, tone, group, nameKey, key: nameKey + " " + normalize(extra) });
  }
}

/** Monta seções e índice a partir do módulo de dados (puro; os testes chamam direto). */
export function buildEmojiData(mod: DataModule): EmojiData {
  const groups: EmojiGroup[] = [];
  const all: EmojiEntry[] = [];
  for (const [id, label, raw] of mod.EMOJI_GROUPS) {
    const items: EmojiEntry[] = [];
    parseLines(raw, groups.length, items);
    groups.push({ id, label, items });
    all.push(...items);
  }
  const flags: EmojiEntry[] = [];
  const g = groups.length;
  parseLines(mod.SPECIAL_FLAGS, g, flags);
  let names: Intl.DisplayNames | null = null;
  try {
    names = new Intl.DisplayNames(["pt-BR"], { type: "region", fallback: "code" });
  } catch {
    names = null;
  }
  const countries: EmojiEntry[] = [];
  for (const code of mod.FLAG_REGIONS.split(" ")) {
    const name = `bandeira: ${names?.of(code) ?? code}`;
    const nameKey = " " + normalize(name);
    countries.push({ e: flagOf(code), name, tone: false, group: g, nameKey, key: `${nameKey} ${code.toLowerCase()} pais` });
  }
  countries.sort((a, b) => a.name.localeCompare(b.name, "pt-BR"));
  flags.push(...countries);
  groups.push({ id: "flags", label: "Bandeiras", items: flags });
  all.push(...flags);

  const byChar = new Map<string, EmojiEntry>();
  for (const it of all) if (!byChar.has(stripVs(it.e))) byChar.set(stripVs(it.e), it);
  return { groups, all, byChar };
}

let loaded: EmojiData | null = null;
let loading: Promise<EmojiData> | null = null;

/** Dados já carregados, ou `null` (o painel mostra o esqueleto e espera `loadEmojiData`). */
export const emojiDataSync = (): EmojiData | null => loaded;

/** Carrega uma vez (import dinâmico) e devolve sempre o mesmo objeto. */
export function loadEmojiData(): Promise<EmojiData> {
  loading ??= import("./emoji-data").then((mod) => (loaded = buildEmojiData(mod)));
  return loading;
}

/**
 * Busca por prefixo de palavra, sem acento e sem diferenciar maiúsculas; todos os termos precisam
 * casar. Quem casa pelo nome vem antes de quem casa só pelas palavras extras. Um emoji digitado
 * na busca encontra a si mesmo.
 */
export function searchEmoji(data: EmojiData, query: string, limit = 600): EmojiEntry[] {
  const q = query.trim();
  if (!q) return [];
  const direct = data.byChar.get(stripVs(removeTones(q)));
  const terms = normalize(q)
    .split(" ")
    .filter(Boolean)
    .map((t) => " " + t);
  if (!terms.length) return direct ? [direct] : [];
  const byName: EmojiEntry[] = [];
  const byExtra: EmojiEntry[] = [];
  for (const it of data.all) {
    let all = true;
    let name = true;
    for (const t of terms) {
      if (!it.key.includes(t)) {
        all = false;
        break;
      }
      if (name && !it.nameKey.includes(t)) name = false;
    }
    if (!all) continue;
    (name ? byName : byExtra).push(it);
    if (byName.length >= limit) break;
  }
  const out = byName.concat(byExtra).slice(0, limit);
  if (direct && !out.includes(direct)) out.unshift(direct);
  return out;
}

// ---------------------------------------------------------------------------------------------
// Tons de pele

export const TONE_MODIFIERS = ["", "\u{1F3FB}", "\u{1F3FC}", "\u{1F3FD}", "\u{1F3FE}", "\u{1F3FF}"] as const;
export type Tone = 0 | 1 | 2 | 3 | 4 | 5;
const TONE_RE = /[\u{1F3FB}-\u{1F3FF}]/gu;

export const removeTones = (s: string) => s.replace(TONE_RE, "");

/**
 * Aplica o tom ao emoji: o modificador entra logo depois do primeiro caractere (a pessoa ou a
 * mão), tirando o FE0F que vinha ali — `✌️` → `✌🏽`, `🧑‍⚕️` → `🧑🏽‍⚕️`. Tom 0 = amarelo padrão.
 */
export function applyTone(emoji: string, tone: Tone): string {
  const base = removeTones(emoji);
  if (!tone) return base;
  const cps = [...base];
  const first = cps.shift();
  if (!first) return base;
  if (cps[0] === "️") cps.shift();
  return first + TONE_MODIFIERS[tone] + cps.join("");
}

/** Tom presente no emoji (0 se nenhum). */
export function toneOf(emoji: string): Tone {
  const m = emoji.match(TONE_RE);
  return m ? (TONE_MODIFIERS.indexOf(m[0] as (typeof TONE_MODIFIERS)[number]) as Tone) : 0;
}

/** Nome do emoji (com ou sem tom), para a dica; `null` se desconhecido. */
export function emojiName(data: EmojiData, emoji: string): string | null {
  return data.byChar.get(stripVs(removeTones(emoji)))?.name ?? null;
}
