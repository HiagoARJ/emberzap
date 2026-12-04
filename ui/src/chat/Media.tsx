import { memo, useState, type ReactNode } from "react";
import { toast } from "sonner";
import { IconDocument, IconDownload, IconImage, IconRefresh, IconMuted, IconSticker, IconUnmuted, IconVideo } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { Media, Message } from "@/lib/types";
import { backend } from "./backend";
import { openViewer } from "./ImageViewer";
import { duration, fileSize } from "./labels";
import { extColor, extOf } from "./messages";
import { download, playStickerSound, useChatStore, type DownloadState } from "./store";
import { Spinner } from "@/components";
import { cx } from "./ui";

export const MEDIA_MAX_W = 330;
const MEDIA_MAX_H = 340;

/** Caixa da mídia na bolha, respeitando a proporção; recortes extremos ficam com `cover`. */
export function mediaBox(media: Media): { w: number; h: number } {
  const ratio = media.width && media.height ? media.width / media.height : 4 / 3;
  let w = MEDIA_MAX_W;
  let h = w / ratio;
  if (h > MEDIA_MAX_H) {
    h = MEDIA_MAX_H;
    w = h * ratio;
  }
  return { w: Math.round(Math.max(160, Math.min(w, MEDIA_MAX_W))), h: Math.round(Math.max(110, Math.min(h, MEDIA_MAX_H))) };
}

export function runOrToast(p: Promise<unknown>, what: string) {
  p.catch((e) => toast.error(what, { description: errorMessage(e) }));
}

export const openFile = (path: string) => runOrToast(backend.api.openPath(path), "Não deu para abrir o arquivo");
export const revealFile = (path: string) => runOrToast(backend.api.revealPath(path), "Não deu para mostrar o arquivo na pasta");

/**
 * `src` que o WebView consegue carregar. Miniaturas vêm como data URL; um data URL vazio ou um
 * texto qualquer viraria o ícone de "imagem quebrada" do navegador por trás da mídia.
 */
export function isLoadableSrc(src: string | null | undefined): src is string {
  if (!src) return false;
  if (src.startsWith("data:")) {
    const comma = src.indexOf(",");
    return comma > 5 && src.length - comma > 16 && /^data:(image|video)\//.test(src);
  }
  return /^(https?:|blob:|asset:|file:|tauri:)/.test(src);
}

/** `<img>` que nunca mostra o ícone quebrado: sem `src` válido, ou se falhar, mostra `fallback`. */
export function SafeImg({ src, fallback, ...rest }: Omit<React.ImgHTMLAttributes<HTMLImageElement>, "src" | "onError"> & { src: string | null | undefined; fallback: ReactNode }) {
  const [failed, setFailed] = useState<string | null>(null);
  if (!isLoadableSrc(src) || failed === src) return <>{fallback}</>;
  return <img src={src} draggable={false} decoding="async" {...rest} onError={() => setFailed(src)} />;
}

/** Anel de progresso indeterminado sobre fundo escuro (download em andamento). */
export function ProgressRing({ size = 48, label = "Baixando" }: { size?: number; label?: string }) {
  return (
    <span className="fz-ring" style={{ width: size, height: size }} role="status" aria-label={label}>
      <Spinner size={Math.round(size * 0.62)} />
    </span>
  );
}

function DownloadPill({ state, size, onClick, dark }: { state: DownloadState | undefined; size: number | null; onClick: () => void; dark?: boolean }) {
  if (state?.state === "loading") return <ProgressRing />;
  if (state?.state === "failed") {
    return (
      <button
        type="button"
        className={cx("fz-dl-pill", dark && "is-dark")}
        title={state.message}
        onClick={(e) => {
          e.stopPropagation();
          onClick();
        }}
      >
        <IconRefresh size={18} />
        Tentar de novo
      </button>
    );
  }
  return (
    <button
      type="button"
      className={cx("fz-dl-pill", dark && "is-dark", !size && "is-round")}
      aria-label={size ? `Baixar (${fileSize(size)})` : "Baixar"}
      title="Baixar"
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
    >
      <IconDownload size={size ? 18 : 22} />
      {size ? fileSize(size) : null}
    </button>
  );
}

export function useDownload(message: Message) {
  return useChatStore((s) => s.downloads[message.key.id]);
}

const KIND_NAME: Record<string, string> = { image: "imagem", video: "vídeo", gif: "GIF", sticker: "figurinha" };

/** Imagem, vídeo e GIF. `overlay` é a hora/tiques por cima da mídia quando não há legenda. */
export const VisualMedia = memo(function VisualMedia({ message, media, overlay }: { message: Message; media: Media; overlay?: ReactNode }) {
  const dl = useDownload(message);
  const [broken, setBroken] = useState<string | null>(null);
  const { w, h } = mediaBox(media);
  const src = isLoadableSrc(media.localUrl) && broken !== media.localUrl ? media.localUrl : null;
  const thumb = isLoadableSrc(media.thumbnail) ? media.thumbnail : null;
  const kind = media.kind;
  const onBroken = () => setBroken(media.localUrl);
  // Abrir uma mídia não baixada abre o visualizador, que já pede o download (como no WhatsApp).
  const open = () => openViewer(message.key.id);
  const name = KIND_NAME[kind] ?? "mídia";

  let body: ReactNode;
  if (src && (kind === "image" || (kind === "gif" && media.mime === "image/gif"))) {
    body = (
      <button type="button" className="fz-media-hit" aria-label={`Abrir ${name}`} onClick={open}>
        <img src={src} alt={media.caption ?? (kind === "gif" ? "GIF" : "Imagem")} className="fz-media-fill" draggable={false} decoding="async" loading="lazy" onError={onBroken} />
      </button>
    );
  } else if (src && kind === "gif") {
    body = (
      <button type="button" className="fz-media-hit" aria-label="Abrir GIF" onClick={open}>
        <video src={src} className="fz-media-fill" autoPlay loop muted playsInline poster={thumb ?? undefined} onError={onBroken} />
      </button>
    );
  } else if (src && kind === "video") {
    body = <video src={src} className="fz-media-fill bg-black" controls preload="metadata" poster={thumb ?? undefined} onError={onBroken} />;
  } else {
    body = (
      <>
        <SafeImg
          src={thumb}
          alt=""
          className="fz-media-fill fz-media-thumb"
          fallback={<span className="fz-media-fill fz-media-empty">{kind === "image" ? <IconImage size={40} /> : <IconVideo size={40} />}</span>}
        />
        <button type="button" className="fz-media-hit" aria-label={`Abrir ${name}`} onClick={open} />
        <span className="fz-media-center">
          <DownloadPill state={dl} size={media.size} onClick={() => void download(message.key)} dark />
        </span>
      </>
    );
  }

  return (
    <div className="fz-media" style={{ width: w, aspectRatio: `${w} / ${h}` }}>
      {body}
      {kind === "gif" && !src && <span className="fz-media-badge left-2 top-2">GIF</span>}
      {kind === "video" && !src && (
        <span className="fz-media-badge bottom-1.5 left-2 flex items-center gap-1">
          <IconVideo size={14} />
          {media.durationSecs ? duration(media.durationSecs) : ""}
        </span>
      )}
      {overlay && !(kind === "video" && src) && <span className="fz-media-meta">{overlay}</span>}
    </div>
  );
});

/**
 * Figurinha sem bolha (~190 px), como no WhatsApp; WebP animado toca sozinho no `<img>`. Sem
 * arquivo e sem miniatura válida: quadrado cinza com o ícone de figurinha (nunca um `<img>`
 * quebrado). `meta` é a pílula da hora, embaixo à direita.
 */
export const StickerMedia = memo(function StickerMedia({ message, media, meta }: { message: Message; media: Media; meta?: ReactNode }) {
  const dl = useDownload(message);
  const loading = dl?.state === "loading";
  const failed = dl?.state === "failed";
  const get = () => (loading ? undefined : void download(message.key));
  const square = (
    <button
      type="button"
      className={cx("fz-sticker-empty", failed && "is-failed")}
      onClick={get}
      aria-label={failed ? "Tentar baixar a figurinha de novo" : "Baixar figurinha"}
      title={dl?.state === "failed" ? `Falha no download — ${dl.message}. Clique para tentar de novo.` : "Figurinha"}
    >
      {loading ? <Spinner size={34} /> : failed ? <IconRefresh size={30} /> : <IconSticker size={48} strokeWidth={1.4} />}
    </button>
  );
  const thumbOrSquare = (
    <SafeImg
      src={media.thumbnail}
      alt="Figurinha"
      className="fz-sticker-img is-thumb"
      onClick={get}
      fallback={square}
    />
  );
  return (
    <>
      <div className="fz-sticker">
        {media.localUrl ? (
          <SafeImg src={media.localUrl} alt="Figurinha" className="fz-sticker-img" loading="lazy" onClick={() => openViewer(message.key.id)} fallback={thumbOrSquare} />
        ) : (
          thumbOrSquare
        )}
        {!media.localUrl && isLoadableSrc(media.thumbnail) && (loading || failed) && (
          <span className="fz-media-center">{loading ? <ProgressRing size={44} /> : <DownloadPill state={dl} size={null} onClick={get} dark />}</span>
        )}
        {media.hasAudio && <StickerSoundButton message={message} />}
      </div>
      {meta && <div className="fz-sticker-foot">{meta}</div>}
    </>
  );
});

/** Figurinha com som: chega muda, como no WhatsApp (alto-falante cortado); o clique toca o som
 *  três vezes com o alto-falante ligado, e outro clique silencia. */
function StickerSoundButton({ message }: { message: Message }) {
  const on = useChatStore((s) => s.stickerSound?.id === message.key.id);
  return (
    <button
      type="button"
      className="fz-sticker-sound"
      data-on={on || undefined}
      aria-pressed={on}
      aria-label={on ? "Silenciar a figurinha" : "Tocar o som da figurinha"}
      title={on ? "Silenciar" : "Tocar o som"}
      onClick={(e) => {
        e.stopPropagation();
        void playStickerSound(message.key);
      }}
    >
      {on ? <IconUnmuted size={16} /> : <IconMuted size={16} />}
    </button>
  );
}

/**
 * Documento como no WhatsApp: caixa com ícone, nome em até duas linhas e "XLSX • 8 KB"; a hora
 * embaixo à direita; um divisor e um botão só, verde — "Baixar" ou, já baixado, "Abrir".
 * "Mostrar na pasta" fica no menu da mensagem.
 */
export const DocumentCard = memo(function DocumentCard({ message, media, caption, meta }: { message: Message; media: Media; caption?: ReactNode; meta: ReactNode }) {
  const dl = useDownload(message);
  const name = media.fileName ?? "Documento";
  const ext = extOf(name);
  const path = media.localPath;
  const loading = dl?.state === "loading";
  const details = [ext.toUpperCase() || "Arquivo", media.size ? fileSize(media.size) : null].filter(Boolean).join(" • ");
  const act = () => (path ? openFile(path) : loading ? undefined : void download(message.key));
  return (
    <div className="fz-doc">
      <button type="button" className="fz-doc-box" onClick={act} title={path ? `Abrir ${name}` : `Baixar ${name}`}>
        {isLoadableSrc(media.thumbnail) && (
          <span className="fz-doc-preview">
            <SafeImg src={media.thumbnail} alt="" loading="lazy" fallback={null} />
          </span>
        )}
        <span className="fz-doc-row">
          <span className="fz-doc-icon" style={{ background: extColor(ext) }} aria-hidden>
            {ext ? <span className="fz-doc-ext">{ext.slice(0, 4)}</span> : <IconDocument size={20} />}
          </span>
          <span className="min-w-0 flex-1 text-left">
            <span className="fz-doc-name">{name}</span>
            <span className="block text-[12.5px] text-[var(--meta)]">{details}</span>
          </span>
        </span>
      </button>
      {caption}
      <div className="fz-doc-meta">{meta}</div>
      {dl?.state === "failed" && <div className="px-1.5 pb-1 text-[12px] text-danger">Falha no download — {dl.message}</div>}
      <button type="button" className="fz-doc-btn" onClick={act} disabled={loading}>
        {loading ? (
          <>
            <Spinner size={16} />
            Baixando…
          </>
        ) : path ? (
          "Abrir"
        ) : dl?.state === "failed" ? (
          "Tentar de novo"
        ) : (
          "Baixar"
        )}
      </button>
    </div>
  );
});
