// Cartão do link numa mensagem de texto, como o WhatsApp: com imagem grande, ela vai em cima e
// título/descrição/domínio embaixo; sem ela, miniatura à esquerda. Clicar abre o link.
import { memo } from "react";
import { IconLink } from "@/icons";
import type { LinkPreview } from "@/lib/types";
import { SafeImg } from "./Media";
import { openUrl } from "./RichText";
import { cx } from "./ui";

export const LinkCard = memo(function LinkCard({ preview }: { preview: LinkPreview }) {
  const image = preview.imageUrl ?? preview.thumbnail;
  const open = (e: React.MouseEvent) => {
    e.stopPropagation();
    openUrl(preview.url);
  };
  const text = (
    <span className="fz-link-text">
      {preview.title && <span className="fz-link-title">{preview.title}</span>}
      {preview.description && <span className="fz-link-desc">{preview.description}</span>}
      <span className="fz-link-domain">{preview.domain}</span>
    </span>
  );
  if (preview.large) {
    return (
      <button type="button" className="fz-link is-large" onClick={open} title={preview.url}>
        <span className={cx("fz-link-image", !preview.imageUrl && "is-thumb")}>
          <SafeImg src={image} alt="" loading="lazy" fallback={<IconLink size={36} />} />
        </span>
        {text}
      </button>
    );
  }
  return (
    <button type="button" className="fz-link is-small" onClick={open} title={preview.url}>
      {image && (
        <span className="fz-link-thumb">
          <SafeImg src={image} alt="" loading="lazy" fallback={null} />
        </span>
      )}
      {text}
    </button>
  );
});
