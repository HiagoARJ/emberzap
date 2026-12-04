/**
 * Segunda linha da conversa na lista, no modelo do WhatsApp: tiques das mensagens próprias,
 * "Você:"/"Nome:" (ou "~Nome:" sem contato salvo) em grupos, ícone de traço + rótulo para mídia
 * ("Foto", "Vídeo", microfone + "0:10"…) e "Mensagem apagada" em itálico. Nunca emoji de mídia.
 *
 * Sem `lastMessage` (backend antigo) cai para `lastPreview`, sem os emoji de mídia do começo.
 */
import { memo } from "react";
import {
  IconAudio,
  IconCamera,
  IconContactCard,
  IconDocument,
  IconGif,
  IconLocation,
  IconMic,
  IconRevoked,
  IconSticker,
  IconStatusDelivered,
  IconStatusFailed,
  IconStatusPending,
  IconStatusRead,
  IconStatusSent,
  IconVideo,
  type IconComponent,
} from "@/icons";
import { cn } from "@/lib/cn";
import { formatPreviewDuration, stripPreviewEmoji } from "@/lib/format";
import type { ChatKind, LastMessage, MessageStatus } from "@/lib/types";

const TICK: Record<MessageStatus, IconComponent> = {
  pending: IconStatusPending,
  failed: IconStatusFailed,
  sent: IconStatusSent,
  delivered: IconStatusDelivered,
  read: IconStatusRead,
  played: IconStatusRead,
};

export function Tick({ status }: { status: MessageStatus }) {
  const I = TICK[status];
  const read = status === "read" || status === "played";
  return (
    <I
      size={status === "pending" || status === "failed" ? 15 : 18}
      className={cn("-ml-px shrink-0", read ? "text-read-tick" : status === "failed" ? "text-danger" : "text-muted")}
      aria-label={STATUS_LABEL[status]}
    />
  );
}

const STATUS_LABEL: Record<MessageStatus, string> = {
  pending: "Pendente",
  failed: "Não enviada",
  sent: "Enviada",
  delivered: "Entregue",
  read: "Lida",
  played: "Reproduzida",
};

interface MediaLabel {
  icon: IconComponent | null;
  label: string;
}

/** Ícone + texto de cada tipo; `text` (legenda, nome do arquivo) vence o rótulo genérico. */
export function describeLast(m: LastMessage): MediaLabel & { italic?: boolean } {
  const t = m.text?.trim() || null;
  switch (m.kind) {
    case "text":
      return { icon: null, label: t ?? "" };
    case "image":
      return { icon: IconCamera, label: t ?? "Foto" };
    case "video":
      return { icon: IconVideo, label: t ?? "Vídeo" };
    case "gif":
      return { icon: IconGif, label: t ?? "GIF" };
    case "audio":
      return { icon: IconAudio, label: formatPreviewDuration(m.durationSecs) ?? t ?? "Áudio" };
    case "voice":
      return { icon: IconMic, label: formatPreviewDuration(m.durationSecs) ?? "Mensagem de voz" };
    case "sticker":
      return { icon: IconSticker, label: "Figurinha" };
    case "document":
      return { icon: IconDocument, label: t ?? "Documento" };
    case "location":
      return { icon: IconLocation, label: t ?? "Localização" };
    case "contactCard":
      return { icon: IconContactCard, label: t ?? "Contato" };
    case "revoked":
      return { icon: IconRevoked, label: m.fromMe ? "Você apagou esta mensagem" : "Mensagem apagada", italic: true };
    case "system":
      return { icon: null, label: t ?? "" };
    case "unsupported":
      return { icon: null, label: t ?? "Mensagem não suportada" };
  }
}

/** Texto plano equivalente (rótulo acessível, testes). */
export function previewText(m: LastMessage, kind: ChatKind): string {
  const d = describeLast(m);
  const who = senderPrefix(m, kind);
  return `${who ? `${who}: ` : ""}${d.label}`;
}

function senderPrefix(m: LastMessage, kind: ChatKind): string | null {
  if (m.kind === "system") return null;
  if (kind !== "group") return null;
  if (m.fromMe) return "Você";
  if (!m.senderName) return null;
  return m.senderSaved === false ? `~${m.senderName}` : m.senderName;
}

export const Preview = memo(function Preview({
  last,
  fallback,
  kind,
  unread,
}: {
  last: LastMessage | null;
  fallback: string | null;
  kind: ChatKind;
  unread: boolean;
}) {
  const tone = unread ? "text-fg/85" : "text-muted";
  if (!last) {
    return <span className={cn("min-w-0 flex-1 truncate", tone)}>{stripPreviewEmoji(fallback ?? "")}</span>;
  }
  const d = describeLast(last);
  const who = senderPrefix(last, kind);
  const tick = last.fromMe && last.kind !== "system" && last.kind !== "revoked";
  return (
    <span className={cn("flex min-w-0 flex-1 items-center gap-[3px]", tone)}>
      {tick && <Tick status={last.status} />}
      {who && <span className="shrink-0">{who}:</span>}
      {d.icon && <d.icon size={17} strokeWidth={1.6} className={cn("shrink-0", who && "ml-[2px]")} />}
      <span className={cn("min-w-0 truncate", d.italic && "italic", (who || d.icon) && "ml-[1px]")}>{d.label}</span>
    </span>
  );
});
