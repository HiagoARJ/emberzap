/**
 * Formatação pura (sem DOM, sem store): datas pt-BR, busca sem acento, cor estável por JID,
 * telefone e código de pareamento. Tudo aqui tem teste em `format.test.ts`.
 *
 * API estável (outros agentes usam):
 *   formatClock(ts)                 → "14:05"
 *   formatChatTime(ts, now?)        → "14:05" | "Ontem" | "Segunda-feira" | "03/11/2026"
 *   formatDayLabel(ts, now?)        → "Hoje" | "Ontem" | "Segunda-feira" | "3 de novembro de 2026"
 *   isSameDay(a, b)
 *   normalizeText(s)                → minúsculas, sem acento, espaços colapsados
 *   matchesQuery(name, jid, query)
 *   queryMatcher(query)             → (nomeNormalizado, jid) => boolean | null (listas grandes)
 *   jidFromTypedNumber(raw)         → "5511912345678@s.whatsapp.net" | null
 *   formatPreviewDuration(secs)     → "0:10" | null
 *   stripPreviewEmoji(preview)      → "Foto" (tira "📷 " do começo, também depois de "Nome: ")
 *   avatarColor(jid) / AVATAR_COLORS
 *   initials(name)
 *   phoneFromJid(jid)               → "+55 11 91234-5678" (ou null se não for número)
 *   formatPhoneInput(raw)           → máscara simples do campo de telefone
 *   formatPairingCode(code)         → "ABCD-EFGH"
 *   formatCountdown(secs)           → "0:42"
 *   formatUnread(n)                 → "3" | "999+"
 *   formatBytes(n)                  → "1,2 MB"
 *   formatDuration(secs)            → "1:05" | "1:02:03"
 */

const WEEKDAYS = ["Domingo", "Segunda-feira", "Terça-feira", "Quarta-feira", "Quinta-feira", "Sexta-feira", "Sábado"];
const MONTHS = [
  "janeiro",
  "fevereiro",
  "março",
  "abril",
  "maio",
  "junho",
  "julho",
  "agosto",
  "setembro",
  "outubro",
  "novembro",
  "dezembro",
];

const pad2 = (n: number) => String(n).padStart(2, "0");

function startOfDay(d: Date): number {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** Diferença em dias de calendário (hora local), não em blocos de 24 h. */
function dayDiff(ts: number, now: Date): number {
  // Math.round absorve a hora a mais/a menos dos dias de horário de verão.
  return Math.round((startOfDay(now) - startOfDay(new Date(ts * 1000))) / 86_400_000);
}

export function isSameDay(a: number, b: number): boolean {
  return startOfDay(new Date(a * 1000)) === startOfDay(new Date(b * 1000));
}

/** "14:05". */
export function formatClock(ts: number): string {
  const d = new Date(ts * 1000);
  return `${pad2(d.getHours())}:${pad2(d.getMinutes())}`;
}

/** Hora/data da lista de conversas, como o WhatsApp: hoje a hora, ontem, dia da semana, data. */
export function formatChatTime(ts: number, now: Date = new Date()): string {
  if (!ts) return "";
  const diff = dayDiff(ts, now);
  if (diff <= 0) return formatClock(ts);
  if (diff === 1) return "Ontem";
  const d = new Date(ts * 1000);
  if (diff < 7) return WEEKDAYS[d.getDay()]!;
  return `${pad2(d.getDate())}/${pad2(d.getMonth() + 1)}/${d.getFullYear()}`;
}

/** Separador de dia dentro da conversa. */
export function formatDayLabel(ts: number, now: Date = new Date()): string {
  const diff = dayDiff(ts, now);
  if (diff <= 0) return "Hoje";
  if (diff === 1) return "Ontem";
  const d = new Date(ts * 1000);
  if (diff < 7) return WEEKDAYS[d.getDay()]!;
  return `${d.getDate()} de ${MONTHS[d.getMonth()]} de ${d.getFullYear()}`;
}

/** Minúsculas, sem acentos e com espaços colapsados — base da busca. */
export function normalizeText(s: string): string {
  return s
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/\s+/g, " ")
    .trim();
}

const digitsOf = (s: string) => s.replace(/\D/g, "");

/**
 * A conversa casa com a busca? Compara o nome sem acento/maiúsculas e, se a busca tiver
 * dígitos suficientes, também o número do JID (com ou sem DDI, espaços, traços).
 */
export function matchesQuery(name: string, jid: string, query: string): boolean {
  const m = queryMatcher(query);
  return !m || m(normalizeText(name), jid);
}

/**
 * Versão para listas grandes: normaliza a busca uma vez e recebe o nome já normalizado
 * (quem chama guarda o `normalizeText(nome)` em cache). `null` = busca vazia, tudo casa.
 */
export function queryMatcher(query: string): ((normalizedName: string, jid: string) => boolean) | null {
  const q = normalizeText(query);
  if (!q) return null;
  const qd = digitsOf(q);
  // Só compara número quando a busca é "numérica": senão "a1" casaria com todo JID com 1.
  const numeric = qd.length >= 3 && qd.length >= q.replace(/[\s()+\-.]/g, "").length;
  return (name, jid) => {
    if (name.includes(q)) return true;
    if (!numeric) return false;
    return digitsOf(jid.split("@")[0] ?? "").includes(qd);
  };
}

/** Número que o usuário digitou na busca de "nova conversa", como JID; `null` se não parece um. */
export function jidFromTypedNumber(raw: string): string | null {
  if (/[a-z]/i.test(raw)) return null;
  const d = digitsOf(raw);
  if (d.length < 10 || d.length > 15) return null;
  return `${d}@s.whatsapp.net`;
}

/** Emoji de mídia que backends antigos punham no começo da prévia ("📷 Foto" → "Foto"). */
const PREVIEW_EMOJI = /^(?:📷|🎥|📹|🎧|🎤|🎙️?|📄|📎|📍|👤|🚫|🖼️?|🎬|🎵)️?\s*/u;

export function stripPreviewEmoji(preview: string): string {
  // Em grupo vem "Nome: 📷 Foto": tira o emoji depois do prefixo também.
  const i = preview.indexOf(": ");
  if (i > 0 && i < 40) {
    const rest = preview.slice(i + 2);
    const cut = rest.replace(PREVIEW_EMOJI, "");
    if (cut !== rest) return `${preview.slice(0, i + 2)}${cut}`;
  }
  return preview.replace(PREVIEW_EMOJI, "");
}

/** "0:10" para a prévia de áudio/voz/vídeo. */
export function formatPreviewDuration(secs: number | null): string | null {
  if (secs == null || !Number.isFinite(secs) || secs < 0) return null;
  return formatDuration(secs);
}

/** Paleta das iniciais: tons médios que funcionam nos dois temas com texto branco. */
export const AVATAR_COLORS = [
  "#e5736b",
  "#d9825b",
  "#c9a24a",
  "#7fa650",
  "#3fa77a",
  "#2fa3a0",
  "#3b95c4",
  "#5b7fd6",
  "#8a6fd1",
  "#b166c2",
  "#c9609a",
  "#8a8f98",
] as const;

/** FNV-1a de 32 bits: estável entre execuções e máquinas (a cor do contato não "pula"). */
export function hashString(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

export function avatarColor(jid: string): string {
  return AVATAR_COLORS[hashString(jid) % AVATAR_COLORS.length]!;
}

/** Até duas iniciais. Nome que é só número/símbolo devolve "" (o avatar mostra o boneco). */
export function initials(name: string): string {
  const words = name
    .replace(/[^\p{L}\p{N}\s]/gu, " ")
    .split(/\s+/)
    .filter((w) => w && /\p{L}/u.test(w[0]!));
  if (words.length === 0) return "";
  const first = [...words[0]!][0]!;
  const last = words.length > 1 ? [...words[words.length - 1]!][0]! : "";
  return (first + last).toUpperCase();
}

/** Número legível a partir do JID de usuário (`5511912345678@s.whatsapp.net`). */
export function phoneFromJid(jid: string): string | null {
  const [user, server] = jid.split("@");
  if (!user || (server !== "s.whatsapp.net" && server !== "c.us")) return null;
  const d = digitsOf(user.split(":")[0]!);
  if (d.length < 8) return null;
  return formatPhoneDigits(d);
}

function formatPhoneDigits(d: string): string {
  if (d.startsWith("55") && d.length >= 12) {
    const ddd = d.slice(2, 4);
    const rest = d.slice(4);
    const cut = rest.length - 4;
    return `+55 ${ddd} ${rest.slice(0, cut)}-${rest.slice(cut)}`;
  }
  // Fora do Brasil: DDI de até 3 dígitos não dá para adivinhar sem tabela; agrupa de 3 em 3.
  return `+${d.replace(/(\d{1,3})(?=(\d{3})+$)/g, "$1 ")}`;
}

/** Máscara enquanto digita: "+55 11 91234-5678". Aceita colar com parênteses e traços. */
export function formatPhoneInput(raw: string): string {
  const d = digitsOf(raw).slice(0, 15);
  if (!d) return "";
  if (d.startsWith("55")) {
    const ddd = d.slice(2, 4);
    const rest = d.slice(4);
    let out = "+55";
    if (ddd) out += ` ${ddd}`;
    if (rest) {
      const head = rest.length > 8 ? 5 : 4;
      out += ` ${rest.slice(0, head)}`;
      if (rest.length > head) out += `-${rest.slice(head)}`;
    }
    return out;
  }
  return `+${d}`;
}

/** Só os dígitos do telefone, no formato que o `request_pairing_code` espera. */
export function phoneDigits(raw: string): string {
  return digitsOf(raw);
}

/** "ABCDEFGH" → "ABCD-EFGH". Já com traço, só normaliza. */
export function formatPairingCode(code: string): string {
  const c = code.replace(/[^0-9a-z]/gi, "").toUpperCase();
  return c.length === 8 ? `${c.slice(0, 4)}-${c.slice(4)}` : c;
}

export function formatCountdown(secs: number): string {
  const s = Math.max(0, Math.ceil(secs));
  return `${Math.floor(s / 60)}:${pad2(s % 60)}`;
}

export function formatUnread(n: number): string {
  return n > 999 ? "999+" : String(n);
}

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  const txt = v >= 100 ? Math.round(v).toString() : v.toFixed(1).replace(".", ",").replace(",0", "");
  return `${txt} ${units[i]}`;
}

export function formatDuration(secs: number): string {
  const s = Math.max(0, Math.round(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h ? `${h}:${pad2(m)}:${pad2(s % 60)}` : `${m}:${pad2(s % 60)}`;
}
