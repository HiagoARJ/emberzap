/**
 * Fundo da área de mensagens (camada atrás da linha do tempo).
 *
 *   <ChatBackdrop background={bg} />          // preenche o pai (que precisa ser `relative`)
 *   const bg = useChatBackground(jid);        // override da conversa › padrão do tema atual
 *
 * Camadas, de baixo para cima: cor do tema (`--chat-bg`), cor/degradê ou imagem (com desfoque),
 * véu (`dim`: escuro no tema escuro, claro no claro) e os desenhos. Trocar de fundo faz uma
 * transição cruzada curta: a camada nova entra por cima e a antiga sai quando ela termina.
 * Véu, desfoque e desenhos mudam por transição de CSS, sem trocar de camada.
 */
import { useEffect, useMemo, useRef, useState } from "react";
import type { ChatBackground, Jid } from "@/lib/types";
import { useSettings } from "@/stores/settings";
import { useTheme } from "@/stores/theme";
import { backgroundFill, backgroundKey, resolveChatBackground } from "./background";

export function useChatBackground(jid: Jid | null): ChatBackground {
  const theme = useTheme((s) => s.resolved);
  const dark = useSettings((s) => s.settings.chatBackgroundDark);
  const light = useSettings((s) => s.settings.chatBackgroundLight);
  const own = useSettings((s) => (jid ? s.settings.chatBackgroundOverrides[jid] : undefined));
  return useMemo(
    () => resolveChatBackground({ chatBackgroundDark: dark, chatBackgroundLight: light, chatBackgroundOverrides: own && jid ? { [jid]: own } : {} }, jid, theme),
    [dark, light, own, jid, theme],
  );
}

const sameFields = (a: ChatBackground, b: ChatBackground) =>
  (Object.keys(a) as (keyof ChatBackground)[]).every((k) => a[k] === b[k]);

interface Layer {
  key: string;
  bg: ChatBackground;
  /** A primeira camada não anima (abrir a conversa não pisca). */
  enter: boolean;
}

const FADE_MS = 280;

function reducedMotion(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** Espera a imagem decodificar antes de trocar (senão a transição mostraria um quadro vazio). */
function whenReady(bg: ChatBackground, run: () => void): () => void {
  if (bg.kind !== "image" || !bg.imageUrl || typeof Image === "undefined") {
    run();
    return () => undefined;
  }
  let alive = true;
  const img = new Image();
  const go = () => alive && run();
  img.onload = go;
  img.onerror = go;
  img.src = bg.imageUrl;
  const t = setTimeout(go, 1500);
  return () => {
    alive = false;
    clearTimeout(t);
  };
}

export function ChatBackdrop({ background, className }: { background: ChatBackground; className?: string }) {
  const key = backgroundKey(background);
  const [layers, setLayers] = useState<Layer[]>(() => [{ key, bg: background, enter: false }]);
  const top = layers[layers.length - 1]!;
  const prune = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    if (key === top.key) {
      // Mesmo desenho: só véu/desfoque/desenhos mudaram — atualiza a camada de cima no lugar.
      if (!sameFields(background, top.bg)) setLayers((ls) => [...ls.slice(0, -1), { ...ls[ls.length - 1]!, bg: background }]);
      return;
    }
    return whenReady(background, () => {
      const instant = reducedMotion();
      setLayers((ls) => (instant ? [{ key, bg: background, enter: false }] : [...ls.filter((l) => l.key !== key).slice(-1), { key, bg: background, enter: true }]));
      if (prune.current) clearTimeout(prune.current);
      if (!instant) prune.current = setTimeout(() => setLayers((ls) => ls.slice(-1)), FADE_MS + 40);
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, background]);

  useEffect(() => () => void (prune.current && clearTimeout(prune.current)), []);

  return (
    <div className={className ? `fz-backdrop ${className}` : "fz-backdrop"} aria-hidden>
      {layers.map((l) => (
        <BackdropLayer key={l.key} bg={l.bg} enter={l.enter} />
      ))}
    </div>
  );
}

function BackdropLayer({ bg, enter }: { bg: ChatBackground; enter: boolean }) {
  const fill = backgroundFill(bg);
  const image = bg.kind === "image" ? bg.imageUrl : null;
  return (
    <div className={enter ? "fz-backdrop-layer is-entering" : "fz-backdrop-layer"} style={{ animationDuration: `${FADE_MS}ms` }}>
      {fill && <div className="fz-backdrop-fill" style={{ background: fill }} />}
      {image && (
        <img
          className="fz-backdrop-image"
          src={image}
          alt=""
          draggable={false}
          decoding="async"
          style={{ filter: bg.blur ? `blur(${bg.blur}px)` : undefined, transform: bg.blur ? `scale(${1 + Math.min(0.12, bg.blur * 0.006)})` : undefined }}
        />
      )}
      <div className="fz-backdrop-veil" style={{ opacity: bg.dim / 100 }} />
      <div className="fz-doodles" style={{ opacity: bg.doodles ? 1 : 0 }} />
    </div>
  );
}
