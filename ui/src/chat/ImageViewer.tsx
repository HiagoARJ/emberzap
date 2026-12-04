// Visualizador de imagens em tela cheia, no molde do `ImageViewer` do Relay: zoom pela roda em
// volta do cursor, arrastar quando ampliada, duplo clique alterna ajuste/2×, setas navegam entre
// as imagens da conversa carregadas, Esc fecha. Zoom e deslocamento são valores de movimento,
// então arrastar não passa pelo React.
import { AnimatePresence, animate, motion, useMotionValue } from "motion/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { create } from "zustand";
import { toast } from "sonner";
import { IconChevronLeft, IconChevronRight, IconClose, IconDownload, IconExternal, IconFolder, IconImage, IconRefresh, IconSticker, IconVideo, IconWarning } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { Media, Message } from "@/lib/types";
import { useSettings } from "@/stores/settings";
import { shouldAutoDownload } from "./autoDownload";
import { backend } from "./backend";
import { dateTime } from "./labels";
import { isLoadableSrc, ProgressRing } from "./Media";
import { download, ensureDownloaded, useChatStore } from "./store";
import { Avatar, Button, IconButton } from "@/components";

const ZOOM = { min: 1, max: 8 } as const;

export const useViewer = create<{ id: string | null }>(() => ({ id: null }));
export const openViewer = (id: string) => useViewer.setState({ id });
const closeViewer = () => useViewer.setState({ id: null });

const VISUAL = new Set(["image", "video", "gif"]);
const isVisual = (m: Message) => m.content.type === "media" && VISUAL.has(m.content.media.kind);
const mediaOf = (m: Message | undefined) => (m?.content.type === "media" ? m.content.media : null);

export function ImageViewer() {
  const id = useViewer((s) => s.id);
  const messages = useChatStore((s) => s.messages);
  // Fotos, vídeos e GIFs da conversa, em ordem; uma figurinha abre sozinha (sem setas).
  const gallery = useMemo(() => {
    const opened = id ? messages.find((m) => m.key.id === id) : undefined;
    if (opened && mediaOf(opened)?.kind === "sticker") return [opened];
    return messages.filter(isVisual);
  }, [messages, id]);
  const index = id ? gallery.findIndex((m) => m.key.id === id) : -1;
  const current = index >= 0 ? gallery[index]! : null;

  useEffect(() => {
    if (id && index < 0) closeViewer();
  }, [id, index]);

  // Abrir (ou navegar para) uma mídia não baixada já pede a original, mesmo que tenha falhado
  // antes; a anterior e a próxima são pré-baixadas (vídeo só se a regra automática deixar).
  const settings = useSettings((s) => s.settings);
  useEffect(() => {
    if (!current) return;
    ensureDownloaded(current.key, true);
    for (const step of [1, -1]) {
      const near = gallery[index + step];
      const m = mediaOf(near);
      if (!near || !m || m.localUrl) continue;
      if (m.kind !== "video" || shouldAutoDownload(m, settings, near.key.chat)) ensureDownloaded(near.key);
    }
    // Só quando muda a mídia aberta.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [current?.key.id]);

  const go = useCallback(
    (step: number) => {
      if (index < 0) return;
      const next = gallery[index + step];
      if (next) useViewer.setState({ id: next.key.id });
    },
    [gallery, index],
  );

  return createPortal(
    <AnimatePresence>{current && <Stage key="stage" message={current} index={index} total={gallery.length} onNavigate={go} />}</AnimatePresence>,
    document.body,
  );
}

function Stage({ message, index, total, onNavigate }: { message: Message; index: number; total: number; onNavigate: (step: number) => void }) {
  const media = message.content.type === "media" ? message.content.media : null;
  const dl = useChatStore((s) => s.downloads[message.key.id]);
  const stage = useRef<HTMLDivElement>(null);
  const scale = useMotionValue(1);
  const dx = useMotionValue(0);
  const dy = useMotionValue(0);
  const [zoomed, setZoomed] = useState(false);
  const dragged = useRef(false);

  useEffect(() => scale.on("change", (v) => setZoomed(v > 1.01)), [scale]);

  // Área útil do palco (sem o respiro), para a miniatura ocupar o tamanho que a foto terá.
  const [stageSize, setStageSize] = useState<Size | null>(null);
  useEffect(() => {
    const el = stage.current;
    if (!el) return;
    const measure = () => {
      const cs = getComputedStyle(el);
      const px = (v: string) => parseFloat(v) || 0;
      setStageSize({ w: el.clientWidth - px(cs.paddingLeft) - px(cs.paddingRight), h: el.clientHeight - px(cs.paddingTop) - px(cs.paddingBottom) });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Vídeo tocando não amplia (a roda e o duplo clique ficam com os controles dele).
  const zoomable = useRef(true);
  zoomable.current = !(media && media.localUrl && (media.kind === "video" || (media.kind === "gif" && media.mime !== "image/gif")));

  const reset = useCallback(
    (animated = true) => {
      for (const [mv, v] of [
        [scale, 1],
        [dx, 0],
        [dy, 0],
      ] as const) {
        if (animated) void animate(mv, v, { type: "spring", stiffness: 420, damping: 36 });
        else mv.set(v);
      }
    },
    [scale, dx, dy],
  );

  useEffect(() => reset(false), [message.key.id, reset]);

  /** Zoom mantendo fixo o ponto sob o cursor: t' = s·(1 − k) + t·k, com k = z'/z. */
  const zoomTo = useCallback(
    (target: number, point = { x: 0, y: 0 }, animated = true) => {
      const z = scale.get();
      const z2 = Math.min(ZOOM.max, Math.max(ZOOM.min, target));
      if (z2 === z) return;
      const k = z2 / z;
      const tx = z2 === 1 ? 0 : point.x * (1 - k) + dx.get() * k;
      const ty = z2 === 1 ? 0 : point.y * (1 - k) + dy.get() * k;
      if (animated) {
        const spring = { type: "spring", stiffness: 420, damping: 36 } as const;
        void animate(scale, z2, spring);
        void animate(dx, tx, spring);
        void animate(dy, ty, spring);
      } else {
        scale.set(z2);
        dx.set(tx);
        dy.set(ty);
      }
    },
    [scale, dx, dy],
  );

  // Ouvinte nativo e não passivo: o `onWheel` do React é passivo e não impediria a conversa de
  // rolar por trás.
  useEffect(() => {
    const el = stage.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      if (!zoomable.current) return;
      const r = el.getBoundingClientRect();
      const point = { x: e.clientX - (r.left + r.width / 2), y: e.clientY - (r.top + r.height / 2) };
      const steps = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY;
      zoomTo(scale.get() * Math.exp(-steps * 0.0018), point, false);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [zoomTo, scale]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const keys = ["Escape", "ArrowLeft", "ArrowRight", "+", "=", "-", "0"];
      if (!keys.includes(e.key)) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") closeViewer();
      else if (e.key === "ArrowLeft") onNavigate(-1);
      else if (e.key === "ArrowRight") onNavigate(1);
      else if (e.key === "+" || e.key === "=") zoomTo(scale.get() * 1.5);
      else if (e.key === "-") zoomTo(scale.get() / 1.5);
      else reset();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onNavigate, zoomTo, reset, scale]);

  const onPointerDown = (e: React.PointerEvent) => {
    if (scale.get() <= 1.01 || e.button !== 0) return;
    e.preventDefault();
    dragged.current = false;
    const target = e.currentTarget as HTMLElement;
    target.setPointerCapture(e.pointerId);
    const start = { x: e.clientX, y: e.clientY, tx: dx.get(), ty: dy.get() };
    const move = (ev: PointerEvent) => {
      if (Math.abs(ev.clientX - start.x) + Math.abs(ev.clientY - start.y) > 4) dragged.current = true;
      dx.set(start.tx + ev.clientX - start.x);
      dy.set(start.ty + ev.clientY - start.y);
    };
    const up = () => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      target.removeEventListener("pointercancel", up);
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
    target.addEventListener("pointercancel", up);
  };

  const onDoubleClick = (e: React.MouseEvent) => {
    if (!zoomable.current) return;
    const r = stage.current?.getBoundingClientRect();
    if (scale.get() > 1.01) reset();
    else zoomTo(2.5, r ? { x: e.clientX - (r.left + r.width / 2), y: e.clientY - (r.top + r.height / 2) } : undefined);
  };

  if (!media) return null;
  const path = media.localPath;
  const run = (p: Promise<void>, what: string) => p.catch((err) => toast.error(what, { description: errorMessage(err) }));
  const kindLabel = media.kind === "video" ? "Vídeo" : media.kind === "gif" ? "GIF" : media.kind === "sticker" ? "Figurinha" : "Imagem";

  return (
    <motion.div
      className="fz-viewer"
      role="dialog"
      aria-modal="true"
      aria-label={`${kindLabel} ${index + 1} de ${total}`}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.16 }}
    >
      <div className="fz-viewer-bar">
        <div className="flex min-w-0 items-center gap-3">
          <Avatar name={message.key.fromMe ? "Você" : message.senderName} jid={message.sender} size={40} />
          <div className="min-w-0">
            <div className="truncate text-[15px] text-fg">{message.key.fromMe ? "Você" : message.senderName}</div>
            <div className="text-[13px] text-muted">{dateTime(message.timestamp)}</div>
          </div>
        </div>
        <div className="flex items-center gap-1">
          <span className="mr-2 text-[13px] text-muted tabular-nums">
            {index + 1} de {total}
          </span>
          {path ? (
            <>
              <IconButton icon={IconExternal} label="Abrir no aplicativo padrão" size={40} onClick={() => void run(backend.api.openPath(path), "Não deu para abrir o arquivo")} />
              <IconButton icon={IconFolder} label="Mostrar na pasta" size={40} onClick={() => void run(backend.api.revealPath(path), "Não deu para mostrar o arquivo")} />
            </>
          ) : (
            <IconButton icon={IconDownload} label="Baixar" size={40} disabled={dl?.state === "loading"} onClick={() => void download(message.key)} />
          )}
          <IconButton icon={IconClose} label="Fechar (Esc)" size={40} onClick={closeViewer} />
        </div>
      </div>

      <div
        ref={stage}
        className="fz-viewer-stage"
        style={{ cursor: zoomed ? "grab" : "zoom-in" }}
        onPointerDown={onPointerDown}
        onDoubleClick={onDoubleClick}
        onClick={(e) => {
          if (dragged.current) {
            dragged.current = false;
            return;
          }
          if (e.detail === 1 && !(e.target as HTMLElement).closest("[data-viewer-content]")) closeViewer();
        }}
      >
        <motion.div className="flex h-full w-full items-center justify-center" style={{ scale, x: dx, y: dy }}>
          <ViewerMedia key={message.key.id} media={media} stage={stageSize} />
        </motion.div>
        {!media.localUrl && (
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
            {dl?.state === "failed" ? (
              <div className="fz-viewer-error pointer-events-auto" data-viewer-content role="alert">
                <IconWarning size={22} />
                <div className="min-w-0">
                  <div className="text-[15px] text-fg">Não deu para baixar {media.kind === "video" ? "o vídeo" : media.kind === "gif" ? "o GIF" : media.kind === "sticker" ? "a figurinha" : "a foto"}</div>
                  <div className="mt-0.5 text-[13px] text-muted">{dl.message}</div>
                </div>
                <Button size="sm" variant="secondary" icon={IconRefresh} onClick={(e) => (e.stopPropagation(), void download(message.key))}>
                  Tentar de novo
                </Button>
              </div>
            ) : (
              <ProgressRing size={64} label="Baixando a mídia" />
            )}
          </div>
        )}
        {index > 0 && (
          <button type="button" className="fz-viewer-nav left-4" aria-label="Anterior" title="Anterior (←)" onClick={(e) => (e.stopPropagation(), onNavigate(-1))}>
            <IconChevronLeft size={26} />
          </button>
        )}
        {index < total - 1 && (
          <button type="button" className="fz-viewer-nav right-4" aria-label="Próxima" title="Próxima (→)" onClick={(e) => (e.stopPropagation(), onNavigate(1))}>
            <IconChevronRight size={26} />
          </button>
        )}
      </div>
      {media.caption && <div className="fz-viewer-caption">{media.caption}</div>}
    </motion.div>
  );
}

type Size = { w: number; h: number };

/** Cabe `dims` em `box` mantendo a proporção; `grow` deixa ampliar (miniatura pequena). */
function fit(dims: Size, box: Size, grow: boolean): Size {
  const k = Math.min(box.w / dims.w, box.h / dims.h, grow ? Infinity : 1);
  return { w: Math.max(1, Math.round(dims.w * k)), h: Math.max(1, Math.round(dims.h * k)) };
}

/**
 * A mídia no palco. Enquanto a original não chega, a miniatura (desfocada) ocupa o tamanho que a
 * foto terá; quando `mediaDownloaded` preenche `localUrl`, troca no lugar, sem fechar o
 * visualizador. Sem miniatura válida, um quadro cinza com o ícone do tipo.
 */
function ViewerMedia({ media, stage }: { media: Media; stage: Size | null }) {
  const [natural, setNatural] = useState<Size | null>(null);
  const [broken, setBroken] = useState<string | null>(null);
  const local = isLoadableSrc(media.localUrl) && broken !== media.localUrl ? media.localUrl : null;
  const thumb = isLoadableSrc(media.thumbnail) && broken !== media.thumbnail ? media.thumbnail : null;
  const known = media.width && media.height ? { w: media.width, h: media.height } : null;
  const dims = known ?? natural ?? { w: 4, h: 3 };
  const box = stage ? fit(dims, stage, !local) : null;
  const style = box ? { width: box.w, height: box.h } : undefined;
  const onLoad = (e: React.SyntheticEvent<HTMLImageElement | HTMLVideoElement>) => {
    const el = e.currentTarget;
    const w = el instanceof HTMLVideoElement ? el.videoWidth : el.naturalWidth;
    const h = el instanceof HTMLVideoElement ? el.videoHeight : el.naturalHeight;
    if (w && h && (!natural || natural.w !== w || natural.h !== h)) setNatural({ w, h });
  };

  if (local && (media.kind === "video" || (media.kind === "gif" && media.mime !== "image/gif"))) {
    const gif = media.kind === "gif";
    return (
      <video
        data-viewer-content
        src={local}
        poster={thumb ?? undefined}
        className="fz-viewer-img"
        style={style}
        controls={!gif}
        autoPlay
        loop={gif}
        muted={gif}
        playsInline
        onLoadedMetadata={onLoad}
        onError={() => setBroken(local)}
      />
    );
  }
  const src = local ?? thumb;
  if (!src) {
    const Icon = media.kind === "video" || media.kind === "gif" ? IconVideo : media.kind === "sticker" ? IconSticker : IconImage;
    return (
      <div data-viewer-content className="fz-viewer-img fz-viewer-empty" style={style}>
        <Icon size={64} strokeWidth={1.2} />
      </div>
    );
  }
  return (
    <img
      data-viewer-content
      src={src}
      alt={media.caption ?? "Mídia da conversa"}
      draggable={false}
      className={local ? "fz-viewer-img" : "fz-viewer-img is-thumb"}
      style={style}
      onLoad={local ? onLoad : known ? undefined : onLoad}
      onError={() => setBroken(src)}
    />
  );
}
