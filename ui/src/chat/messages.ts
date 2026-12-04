// Regras sobre mensagens que não dependem de desenho: prévia, texto para copiar, o que pode ser
// editado ou apagado e nomes de remetentes.
import type { Jid, Media, MediaKind, Message } from "@/lib/types";
import { duration, phoneFromJid } from "./labels";
import { bareJid, type ReplyTarget } from "./store";

/** Alvo da barra "Respondendo a…" a partir da mensagem. */
export function replyTargetOf(m: Message): ReplyTarget {
  const own = m.key.fromMe;
  return { key: m.key, sender: m.sender, name: own ? "Você" : m.senderName, own, summary: summaryOf(m) };
}

/** O WhatsApp só aceita edição nos primeiros 15 minutos. */
export const EDIT_WINDOW_SECS = 15 * 60;

export const MEDIA_LABEL: Record<MediaKind, string> = {
  image: "Foto",
  video: "Vídeo",
  gif: "GIF",
  audio: "Áudio",
  voice: "Mensagem de voz",
  document: "Documento",
  sticker: "Figurinha",
};

/**
 * Resumo de uma mensagem para mostrar numa linha (citação, barra "Respondendo a…", dados da
 * mensagem): o tipo vira ícone vetorial em quem desenha (`Preview.tsx`), nunca emoji no texto.
 */
export type SummaryKind = "text" | MediaKind | "location" | "contactCard" | "revoked" | "system" | "unsupported";

export interface Summary {
  kind: SummaryKind;
  /** Texto ao lado do ícone: legenda, nome do arquivo, rótulo do tipo ou a duração. */
  text: string;
}

export function mediaSummary(media: Media): Summary {
  const caption = media.caption?.trim();
  if (caption) return { kind: media.kind, text: caption };
  if (media.kind === "document" && media.fileName) return { kind: "document", text: media.fileName };
  // Como o WhatsApp: voz mostra só a duração ao lado do microfone.
  if (media.kind === "voice" && media.durationSecs) return { kind: "voice", text: duration(media.durationSecs) };
  if (media.kind === "audio" && media.durationSecs) return { kind: "audio", text: `${MEDIA_LABEL.audio} (${duration(media.durationSecs)})` };
  return { kind: media.kind, text: MEDIA_LABEL[media.kind] };
}

export function summaryOf(m: Message): Summary {
  const c = m.content;
  switch (c.type) {
    case "text":
      return { kind: "text", text: c.text };
    case "media":
      return mediaSummary(c.media);
    case "location":
      return { kind: "location", text: c.name ?? "Localização" };
    case "contactCard":
      return { kind: "contactCard", text: c.displayName };
    case "revoked":
      return { kind: "revoked", text: m.key.fromMe ? "Você apagou esta mensagem" : "Esta mensagem foi apagada" };
    case "system":
      return { kind: "system", text: c.text };
    case "unsupported":
      return { kind: "unsupported", text: "Mensagem não suportada" };
  }
}

/** Prefixos que o backend (`MessageContent::preview` do núcleo) põe na prévia da citação. */
const PREVIEW_PREFIXES: [string, SummaryKind, string][] = [
  ["📷 Foto", "image", "Foto"],
  ["📷", "image", "Foto"],
  ["🎥 Vídeo", "video", "Vídeo"],
  ["🎥", "video", "Vídeo"],
  ["🎞️", "gif", "GIF"],
  ["🎵 Áudio", "audio", "Áudio"],
  ["🎵", "audio", "Áudio"],
  ["🎤 Mensagem de voz", "voice", "Mensagem de voz"],
  ["🎤", "voice", "Mensagem de voz"],
  ["📄 Documento", "document", "Documento"],
  ["📄", "document", "Documento"],
  ["🏷️", "sticker", "Figurinha"],
  ["📍 Localização", "location", "Localização"],
  ["📍", "location", "Localização"],
  ["👤", "contactCard", "Contato"],
  ["🚫 Mensagem apagada", "revoked", "Mensagem apagada"],
  ["GIF", "gif", "GIF"],
  ["Figurinha", "sticker", "Figurinha"],
];

/** Lê a prévia textual de uma citação ("📷 Foto: legenda", "📄 contrato.pdf"…) como resumo. */
export function summaryFromPreview(preview: string): Summary {
  const text = preview.trim();
  for (const [prefix, kind, label] of PREVIEW_PREFIXES) {
    if (!text.startsWith(prefix)) continue;
    const rest = text.slice(prefix.length);
    // "GIF"/"Figurinha" sozinhos são o rótulo inteiro; "GIFs são legais" é texto.
    if (!/[\p{Extended_Pictographic}]/u.test(prefix) && rest && !/^[:\s]/.test(rest)) continue;
    const body = rest.replace(/^[:\s]+/, "").trim();
    return { kind, text: body || label };
  }
  return { kind: "text", text };
}

/** Uma linha de texto puro que resume a mensagem (busca, laboratório). Sem emoji de tipo. */
export function previewOf(m: Message): string {
  const s = summaryOf(m);
  if (s.kind === "voice" && m.content.type === "media" && !m.content.media.caption?.trim() && m.content.media.durationSecs) return `${MEDIA_LABEL.voice} (${s.text})`;
  return s.text;
}

const indexes = new WeakMap<Message[], Map<string, Message>>();

/** Mensagem por id, montado uma vez por versão da lista (a loja troca o array a cada mudança). */
export function messageById(messages: Message[], id: string): Message | undefined {
  let index = indexes.get(messages);
  if (!index) {
    index = new Map(messages.map((m) => [m.key.id, m]));
    indexes.set(messages, index);
  }
  return index.get(id);
}

/** Texto para "Copiar"; vazio quando não há o que copiar. */
export function copyText(m: Message): string {
  const c = m.content;
  switch (c.type) {
    case "text":
      return c.text.replace(/[⁨⁩]/g, "");
    case "media":
      return (c.media.caption ?? "").replace(/[⁨⁩]/g, "");
    case "location":
      return `${c.latitude}, ${c.longitude}`;
    case "contactCard":
      return vcardPhone(c.vcard) ?? c.displayName;
    default:
      return "";
  }
}

/** Texto pesquisável da mensagem. */
export function searchableText(m: Message): string {
  const c = m.content;
  if (c.type === "text") return c.text;
  if (c.type === "media") return [c.media.caption, c.media.fileName].filter(Boolean).join(" ");
  if (c.type === "location") return c.name ?? "";
  if (c.type === "contactCard") return c.displayName;
  return "";
}

export function canEdit(m: Message, nowSecs: number): boolean {
  return m.key.fromMe && m.content.type === "text" && m.status !== "failed" && m.status !== "pending" && nowSecs - m.timestamp <= EDIT_WINDOW_SECS;
}

export function canRevoke(m: Message): boolean {
  return m.key.fromMe && m.content.type !== "revoked" && m.content.type !== "system" && m.status !== "pending" && m.status !== "failed";
}

export function canReact(m: Message): boolean {
  return m.content.type !== "revoked" && m.content.type !== "system" && m.status !== "failed" && m.status !== "pending";
}

export function vcardPhone(vcard: string): string | null {
  const line = vcard.split(/\r?\n/).find((l) => /^(item\d+\.)?TEL/i.test(l));
  if (!line) return null;
  const value = line.slice(line.indexOf(":") + 1).trim();
  return value || null;
}

/** Nome de cada JID: o que as próprias mensagens trazem, por cima da lista de contatos. */
export function namesFrom(messages: Message[], ownJid: Jid | null, contacts?: Map<Jid, string>): Map<Jid, string> {
  const names = new Map<Jid, string>(contacts);
  for (const m of messages) {
    const who = bareJid(m.sender);
    if (m.senderName && !m.key.fromMe) names.set(who, m.senderName);
    for (const r of m.reactions) if (r.senderName) names.set(bareJid(r.sender), r.senderName);
    if (m.quoted?.senderName) names.set(bareJid(m.quoted.sender), m.quoted.senderName);
  }
  if (ownJid) names.set(ownJid, "Você");
  return names;
}

export function nameOf(names: Map<Jid, string>, jid: Jid): string {
  return names.get(bareJid(jid)) ?? phoneFromJid(jid);
}

const EXT_COLORS: [RegExp, string][] = [
  [/^pdf$/, "#e5484d"],
  [/^(docx?|odt|rtf)$/, "#3e7bfa"],
  [/^(xlsx?|ods|csv)$/, "#1fa463"],
  [/^(pptx?|odp|key)$/, "#f07c2b"],
  [/^(zip|rar|7z|tar|gz)$/, "#a1824a"],
  [/^(apk|exe|msi)$/, "#8e6cf0"],
  [/^(txt|md|log|json|xml)$/, "#7f8c94"],
];

export function extOf(name: string | null): string {
  const m = name?.match(/\.([a-z0-9]{1,5})$/i);
  return m ? m[1]!.toLowerCase() : "";
}

export function extColor(ext: string): string {
  return EXT_COLORS.find(([re]) => re.test(ext))?.[1] ?? "var(--accent)";
}

/** Tipo de anexo pela extensão — mesma tabela de `media.rs::kind_for_path`. */
export function kindForName(name: string): MediaKind {
  const ext = extOf(name);
  if (/^(jpe?g|png|webp|gif|bmp|heic)$/.test(ext)) return "image";
  if (/^(mp4|mov|m4v|3gp|mkv|webm|avi)$/.test(ext)) return "video";
  if (/^(mp3|m4a|aac|wav|flac|ogg|oga|opus|amr|wma)$/.test(ext)) return "audio";
  return "document";
}
