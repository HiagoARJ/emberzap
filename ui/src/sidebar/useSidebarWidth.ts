import { useCallback, useEffect, useRef, useState } from "react";

const KEY = "ferrozap.listWidth";
export const SIDEBAR_MIN = 300;
export const SIDEBAR_MAX = 560;
export const SIDEBAR_DEFAULT = 373;

/** A conversa nunca fica mais estreita que isto: a barra lateral cede antes. */
const CHAT_MIN = 360;

export function clampSidebar(w: number, viewport: number): number {
  const max = Math.max(SIDEBAR_MIN, Math.min(SIDEBAR_MAX, viewport - CHAT_MIN));
  return Math.round(Math.max(SIDEBAR_MIN, Math.min(max, w)));
}

function read(): number {
  try {
    const v = Number(localStorage.getItem(KEY));
    return Number.isFinite(v) && v > 0 ? v : SIDEBAR_DEFAULT;
  } catch {
    return SIDEBAR_DEFAULT;
  }
}

function write(w: number) {
  try {
    localStorage.setItem(KEY, String(w));
  } catch {
    /* storage bloqueado: a largura vale só nesta sessão */
  }
}

/** Largura persistida da barra lateral + manipuladores da alça (ponteiro e teclado). */
export function useSidebarWidth() {
  const [stored, setStored] = useState(read);
  const [viewport, setViewport] = useState(() => (typeof window !== "undefined" ? window.innerWidth : 1200));
  const [dragging, setDragging] = useState(false);
  const start = useRef<{ x: number; w: number } | null>(null);
  const width = clampSidebar(stored, viewport);

  useEffect(() => {
    const onResize = () => setViewport(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  const set = useCallback(
    (w: number, persist: boolean) => {
      const c = clampSidebar(w, window.innerWidth);
      setStored(c);
      if (persist) write(c);
    },
    [],
  );

  const handleProps = {
    role: "separator" as const,
    "aria-orientation": "vertical" as const,
    "aria-label": "Redimensionar a lista de conversas",
    "aria-valuemin": SIDEBAR_MIN,
    "aria-valuemax": SIDEBAR_MAX,
    "aria-valuenow": width,
    tabIndex: 0,
    "data-dragging": dragging,
    onPointerDown: (e: React.PointerEvent<HTMLElement>) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.currentTarget.setPointerCapture(e.pointerId);
      start.current = { x: e.clientX, w: width };
      setDragging(true);
    },
    onPointerMove: (e: React.PointerEvent<HTMLElement>) => {
      if (!start.current) return;
      set(start.current.w + e.clientX - start.current.x, false);
    },
    onPointerUp: (e: React.PointerEvent<HTMLElement>) => {
      if (!start.current) return;
      set(start.current.w + e.clientX - start.current.x, true);
      start.current = null;
      setDragging(false);
    },
    onPointerCancel: () => {
      start.current = null;
      setDragging(false);
    },
    onDoubleClick: () => set(SIDEBAR_DEFAULT, true),
    onKeyDown: (e: React.KeyboardEvent<HTMLElement>) => {
      const d = e.key === "ArrowLeft" ? -16 : e.key === "ArrowRight" ? 16 : 0;
      if (!d) return;
      e.preventDefault();
      set(width + d, true);
    },
  };

  return { width, dragging, handleProps };
}
