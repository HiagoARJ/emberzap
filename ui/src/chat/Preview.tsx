// Linha de resumo de uma mensagem com o tipo em ícone vetorial, como o WhatsApp: "[câmera] Foto",
// "[microfone] 0:14", "[documento] contrato.pdf". Usada na citação, na barra de resposta e nos
// dados da mensagem — nunca emoji de tipo no texto.
import { memo } from "react";
import { IconAudio, IconCamera, IconContactCard, IconDocument, IconGif, IconLocation, IconMic, IconRevoked, IconSticker, IconVideo, type IconComponent } from "@/icons";
import type { Summary, SummaryKind } from "./messages";
import { cx } from "./ui";

const KIND_ICON: Partial<Record<SummaryKind, IconComponent>> = {
  image: IconCamera,
  video: IconVideo,
  gif: IconGif,
  audio: IconAudio,
  voice: IconMic,
  document: IconDocument,
  sticker: IconSticker,
  location: IconLocation,
  contactCard: IconContactCard,
  revoked: IconRevoked,
};

export function kindIcon(kind: SummaryKind): IconComponent | null {
  return KIND_ICON[kind] ?? null;
}

export const PreviewLine = memo(function PreviewLine({ summary, className, iconSize = 15 }: { summary: Summary; className?: string; iconSize?: number }) {
  const Icon = kindIcon(summary.kind);
  return (
    <span className={cx("fz-preview-line", summary.kind === "revoked" && "is-revoked", className)}>
      {Icon && <Icon size={iconSize} className="fz-preview-icon" />}
      <span className="fz-preview-text">{summary.text}</span>
    </span>
  );
});
