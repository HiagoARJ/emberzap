// Células de mídia do painel. Parado, nada anima: a figurinha aparece como o PRIMEIRO QUADRO
// (desenhado uma vez num <canvas>), o GIF como a miniatura. Só o item sob o ponteiro ganha o
// <img>/<video> de verdade, por cima do quadro parado — sem piscar e sem 40 animações ao mesmo tempo.
import { memo, useLayoutEffect, useRef } from "react";
import type { Media } from "@/lib/types";

const decoded = new Map<string, HTMLImageElement>();
const pending = new Map<string, Promise<HTMLImageElement>>();
const MAX_CACHE = 400;

function loadImage(url: string): Promise<HTMLImageElement> {
  const hit = decoded.get(url);
  if (hit) return Promise.resolve(hit);
  let p = pending.get(url);
  if (!p) {
    p = new Promise<HTMLImageElement>((resolve, reject) => {
      const img = new Image();
      img.decoding = "async";
      img.onload = () => {
        const done = () => {
          pending.delete(url);
          decoded.set(url, img);
          if (decoded.size > MAX_CACHE) decoded.delete(decoded.keys().next().value!);
          resolve(img);
        };
        img.decode().then(done, done);
      };
      img.onerror = () => {
        pending.delete(url);
        reject(new Error("imagem"));
      };
      img.src = url;
    });
    pending.set(url, p);
  }
  return p;
}

function draw(canvas: HTMLCanvasElement, img: HTMLImageElement, fit: "contain" | "cover") {
  const cw = canvas.clientWidth || 100;
  const ch = canvas.clientHeight || 100;
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  const W = Math.round(cw * dpr);
  const H = Math.round(ch * dpr);
  if (canvas.width !== W) canvas.width = W;
  if (canvas.height !== H) canvas.height = H;
  const iw = img.naturalWidth || W;
  const ih = img.naturalHeight || H;
  const s = fit === "contain" ? Math.min(W / iw, H / ih) : Math.max(W / iw, H / ih);
  const w = iw * s;
  const h = ih * s;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.clearRect(0, 0, W, H);
  ctx.drawImage(img, (W - w) / 2, (H - h) / 2, w, h);
}

/** Primeiro quadro de uma imagem (animada ou não), num canvas. Desenha na hora se já decodificada. */
export function StillFrame({ url, fit = "contain", fallback }: { url: string; fit?: "contain" | "cover"; fallback?: string | null }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const fb = useRef<HTMLImageElement>(null);
  useLayoutEffect(() => {
    const c = ref.current;
    if (!c) return;
    const ready = decoded.get(url);
    if (ready) {
      draw(c, ready, fit);
      if (fb.current) fb.current.hidden = true;
      return;
    }
    let alive = true;
    loadImage(url).then(
      (img) => {
        if (!alive || !ref.current) return;
        draw(ref.current, img, fit);
        if (fb.current) fb.current.hidden = true;
      },
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [url, fit]);
  return (
    <>
      {fallback && <img ref={fb} className="fz-xp-fill" src={fallback} alt="" draggable={false} loading="lazy" decoding="async" />}
      <canvas ref={ref} className="fz-xp-fill" aria-hidden />
    </>
  );
}

/** Figurinha: quadro parado; com `playing`, o arquivo animado por cima. */
export const StickerArt = memo(function StickerArt({ media, playing }: { media: Media; playing: boolean }) {
  const { localUrl, thumbnail } = media;
  if (!localUrl) {
    return thumbnail ? (
      <img className="fz-xp-fill" src={thumbnail} alt="" draggable={false} loading="lazy" decoding="async" />
    ) : (
      <span className="fz-xp-ph" aria-hidden />
    );
  }
  return (
    <>
      <StillFrame url={localUrl} fallback={thumbnail} />
      {playing && <img className="fz-xp-fill fz-xp-live" src={localUrl} alt="" draggable={false} decoding="async" />}
    </>
  );
});

const isVideo = (m: Media) => m.mime.startsWith("video/");

/** GIF: miniatura parada; com `playing`, o vídeo/GIF de verdade por cima. */
export const GifArt = memo(function GifArt({ media, playing }: { media: Media; playing: boolean }) {
  const { localUrl, thumbnail } = media;
  let still;
  if (thumbnail) still = <img className="fz-xp-fill fz-xp-cover" src={thumbnail} alt="" draggable={false} loading="lazy" decoding="async" />;
  else if (localUrl && !isVideo(media)) still = <StillFrame url={localUrl} fit="cover" />;
  else if (localUrl) still = <video className="fz-xp-fill fz-xp-cover" src={localUrl} muted playsInline preload="metadata" />;
  else still = <span className="fz-xp-ph" aria-hidden />;
  return (
    <>
      {still}
      {playing && localUrl &&
        (isVideo(media) ? (
          <video className="fz-xp-fill fz-xp-cover fz-xp-live" src={localUrl} autoPlay loop muted playsInline />
        ) : (
          <img className="fz-xp-fill fz-xp-cover fz-xp-live" src={localUrl} alt="" draggable={false} decoding="async" />
        ))}
    </>
  );
});
