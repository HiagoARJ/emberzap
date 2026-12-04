// Formatação do WhatsApp — porte de `crates/ui/src/conversation/format.rs`, mais a parte de
// blocos (listas "- ", "1. ", citação "> " e bloco ``` de várias linhas). Só produz dados;
// quem desenha é `RichText.tsx`, sem HTML cru.

export interface Style {
  bold: boolean;
  italic: boolean;
  strike: boolean;
  mono: boolean;
}

export interface Span {
  text: string;
  style: Style;
  /** URL pronta para abrir (com esquema), quando o trecho é um link. */
  link?: string;
}

export type Block =
  | { type: "para"; lines: Span[][] }
  | { type: "list"; ordered: boolean; items: { marker: string; spans: Span[] }[] }
  | { type: "quote"; lines: Span[][] }
  | { type: "pre"; text: string };

const PLAIN: Style = { bold: false, italic: false, strike: false, mono: false };

type Marker = "bold" | "italic" | "strike" | "code" | "block";

const MARKER_CHAR: Record<Marker, string> = { bold: "*", italic: "_", strike: "~", code: "`", block: "`" };

const ALNUM = /[\p{L}\p{N}]/u;
const SPACE = /\s/u;
const isAlnum = (c: string | undefined) => c !== undefined && ALNUM.test(c);
const isSpace = (c: string | undefined) => c !== undefined && SPACE.test(c);

function isTriple(chars: string[], i: number): boolean {
  return chars[i] === "`" && chars[i + 1] === "`" && chars[i + 2] === "`";
}

function markerAt(chars: string[], i: number): Marker | null {
  switch (chars[i]) {
    case "*":
      return "bold";
    case "_":
      return "italic";
    case "~":
      return "strike";
    case "`":
      return isTriple(chars, i) ? "block" : "code";
    default:
      return null;
  }
}

const markerLen = (m: Marker) => (m === "block" ? 3 : 1);
const isRaw = (m: Marker) => m === "code" || m === "block";

interface Link {
  start: number;
  end: number;
  url: string;
}

const inLink = (links: Link[], i: number) => links.find((l) => i >= l.start && i < l.end);

/**
 * Regras do WhatsApp: a abertura não pode vir colada em letra ou número nem ser seguida de
 * espaço; o fechamento não pode ser precedido de espaço nem seguido de letra ou número; o
 * conteúdo não fica vazio e, salvo o bloco de três crases, não atravessa linhas.
 */
function findClose(chars: string[], open: number, marker: Marker, limit: number, links: Link[]): number | null {
  const len = markerLen(marker);
  if (open > 0 && isAlnum(chars[open - 1])) return null;
  const first = open + len;
  const next = chars[first];
  if (next === undefined || isSpace(next)) return null;
  for (let j = first + 1; j + len <= limit; j++) {
    const c = chars[j]!;
    if (c === "\n" && marker !== "block") return null;
    const candidate =
      c === MARKER_CHAR[marker] &&
      (marker === "block" ? isTriple(chars, j) : marker === "code" ? !isTriple(chars, j) : true) &&
      !inLink(links, j);
    if (candidate && !isSpace(chars[j - 1]) && !isAlnum(chars[j + len])) return j;
  }
  return null;
}

function styleOf(stack: [Marker, number][]): Style {
  const s = { ...PLAIN };
  for (const [m] of stack) {
    if (m === "bold") s.bold = true;
    else if (m === "italic") s.italic = true;
    else if (m === "strike") s.strike = true;
    else s.mono = true;
  }
  return s;
}

const sameStyle = (a: Style, b: Style) =>
  a.bold === b.bold && a.italic === b.italic && a.strike === b.strike && a.mono === b.mono;

function push(out: Span[], c: string, style: Style, link: string | undefined) {
  const last = out[out.length - 1];
  if (last && sameStyle(last.style, style) && last.link === link) {
    last.text += c;
    return;
  }
  out.push(link ? { text: c, style, link } : { text: c, style });
}

/** Quebra uma linha em trechos com estilo. Marcadores sem par ficam como texto comum. */
export function parseInline(text: string): Span[] {
  const chars = Array.from(text);
  const links = findLinks(chars);
  const out: Span[] = [];
  const stack: [Marker, number][] = [];
  let i = 0;
  while (i < chars.length) {
    const top = stack[stack.length - 1];
    if (top && top[1] === i) {
      stack.pop();
      i += markerLen(top[0]);
      continue;
    }
    const link = inLink(links, i);
    if (!link) {
      const marker = markerAt(chars, i);
      if (marker && !stack.some(([m]) => m === marker)) {
        const limit = top ? top[1] : chars.length;
        const close = findClose(chars, i, marker, limit, links);
        if (close !== null) {
          if (isRaw(marker)) {
            const style = { ...styleOf(stack), mono: true };
            for (let k = i + markerLen(marker); k < close; k++) push(out, chars[k]!, style, undefined);
            i = close + markerLen(marker);
          } else {
            stack.push([marker, close]);
            i += markerLen(marker);
          }
          continue;
        }
      }
    }
    push(out, chars[i]!, styleOf(stack), link?.url);
    i++;
  }
  return out;
}

/** Texto sem os marcadores. */
export function plain(spans: Span[]): string {
  return spans.map((s) => s.text).join("");
}

const LINK_PREFIXES = ["https://", "http://", "www."];

function startsWithAt(lower: string[], i: number, prefix: string): boolean {
  for (let k = 0; k < prefix.length; k++) if (lower[i + k] !== prefix[k]) return false;
  return true;
}

/** Links `http(s)://…` e `www.…`, sem a pontuação final que costuma colar neles. */
function findLinks(chars: string[]): Link[] {
  const lower = chars.map((c) => c.toLowerCase());
  const links: Link[] = [];
  let from = 0;
  while (from < chars.length) {
    let at = -1;
    let prefixLen = 0;
    for (let j = from; j < chars.length && at < 0; j++) {
      for (const p of LINK_PREFIXES) {
        if (startsWithAt(lower, j, p)) {
          at = j;
          prefixLen = p.length;
          break;
        }
      }
    }
    if (at < 0) break;
    const prev = chars[at - 1];
    const boundaryOk = prev === undefined || (!isAlnum(prev) && prev !== "@" && prev !== ".");
    let end = at;
    while (end < chars.length && !isSpace(chars[end]) && !'<>"'.includes(chars[end]!)) end++;
    end = trimLinkEnd(chars, at, end);
    if (boundaryOk && end > at + prefixLen + 1) {
      const raw = chars.slice(at, end).join("");
      const url = raw.toLowerCase().startsWith("www.") ? `https://${raw}` : raw;
      links.push({ start: at, end, url });
      from = end;
    } else {
      from = at + 1;
    }
  }
  return links;
}

function trimLinkEnd(chars: string[], start: number, end: number): number {
  while (end > start) {
    const last = chars[end - 1]!;
    let trim = ".,;:!?'*_~".includes(last);
    if (last === ")") {
      const slice = chars.slice(start, end);
      trim = slice.filter((c) => c === "(").length < slice.filter((c) => c === ")").length;
    }
    if (!trim) break;
    end--;
  }
  return end;
}

/* ---------------------------------------------------------------------------------------------
   Blocos
   --------------------------------------------------------------------------------------------- */

interface Region {
  text: string;
  pre: boolean;
}

/** Separa os blocos ``` que atravessam linhas; ``` de uma linha só fica para o `parseInline`. */
function splitFences(text: string): Region[] {
  const regions: Region[] = [];
  let from = 0;
  let cursor = 0;
  while (cursor < text.length) {
    const open = text.indexOf("```", cursor);
    if (open < 0) break;
    const close = text.indexOf("```", open + 3);
    if (close < 0) break;
    const body = text.slice(open + 3, close);
    const boundary = open === 0 || !ALNUM.test(text[open - 1]!);
    if (boundary && body.includes("\n") && body.trim() !== "") {
      if (open > from) regions.push({ text: text.slice(from, open).replace(/\n$/, ""), pre: false });
      regions.push({ text: body.replace(/^\n/, "").replace(/\n$/, ""), pre: true });
      from = close + 3;
      if (text[from] === "\n") from++;
      cursor = from;
    } else {
      cursor = close + 3;
    }
  }
  if (from < text.length) regions.push({ text: text.slice(from), pre: false });
  return regions;
}

const BULLET = /^[-*•] (.*)$/s;
const ORDERED = /^(\d{1,3})\. (.*)$/s;
const QUOTE = /^> (.*)$/s;

/** Mensagem inteira em blocos, na ordem. */
export function parseMessage(text: string): Block[] {
  const blocks: Block[] = [];
  for (const region of splitFences(text)) {
    if (region.pre) {
      blocks.push({ type: "pre", text: region.text });
      continue;
    }
    for (const line of region.text.split("\n")) {
      const last = blocks[blocks.length - 1];
      let m: RegExpMatchArray | null;
      if ((m = line.match(BULLET)) || (m = line.match(ORDERED))) {
        const ordered = m.length === 3;
        const marker = ordered ? `${m[1]}.` : "•";
        const spans = parseInline(ordered ? m[2]! : m[1]!);
        if (last?.type === "list" && last.ordered === ordered) last.items.push({ marker, spans });
        else blocks.push({ type: "list", ordered, items: [{ marker, spans }] });
      } else if ((m = line.match(QUOTE))) {
        const spans = parseInline(m[1]!);
        if (last?.type === "quote") last.lines.push(spans);
        else blocks.push({ type: "quote", lines: [spans] });
      } else {
        const spans = parseInline(line);
        if (last?.type === "para") last.lines.push(spans);
        else blocks.push({ type: "para", lines: [spans] });
      }
    }
  }
  return blocks;
}

/* ---------------------------------------------------------------------------------------------
   Só emoji
   --------------------------------------------------------------------------------------------- */

const segmenter = typeof Intl !== "undefined" && "Segmenter" in Intl ? new Intl.Segmenter("pt-BR", { granularity: "grapheme" }) : null;
const PICTO = /\p{Extended_Pictographic}|\p{Regional_Indicator}|⃣/u;
const EMOJI_PARTS = /^(?:\p{Extended_Pictographic}|\p{Emoji_Component}|\p{Emoji_Modifier}|\p{Regional_Indicator}|‍|️|︎|⃣|[\u{e0020}-\u{e007f}])+$/u;

/** Mensagem só com até três emoji, que o WhatsApp mostra em tamanho grande. */
export function isEmojiOnly(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed || !segmenter) return false;
  let count = 0;
  for (const { segment } of segmenter.segment(trimmed)) {
    if (SPACE.test(segment)) continue;
    if (!PICTO.test(segment) || !EMOJI_PARTS.test(segment)) return false;
    if (++count > 3) return false;
  }
  return count > 0;
}
