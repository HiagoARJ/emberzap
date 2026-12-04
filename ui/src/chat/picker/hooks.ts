import { useLayoutEffect, useState, type RefObject } from "react";

/**
 * Largura do conteúdo de `ref` (sem a barra de rolagem), atualizada por ResizeObserver. Começa
 * com `initial` para a primeira pintura já sair com o número certo de colunas.
 */
export function useContentWidth(ref: RefObject<HTMLElement | null>, initial: number): number {
  const [width, setWidth] = useState(initial);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => {
      const cs = getComputedStyle(el);
      const w = el.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
      if (w > 0) setWidth((old) => (Math.abs(old - w) < 0.5 ? old : w));
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [ref]);
  return width;
}

/** Pressionar e segurar (≥ `ms`) sem arrastar. */
export function longPress(ms: number, onLong: (target: HTMLElement) => void) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let x = 0;
  let y = 0;
  let fired = false;
  return {
    /** Verdadeiro uma vez depois de disparar (o clique que segue deve ser ignorado). */
    consume() {
      const f = fired;
      fired = false;
      return f;
    },
    down(target: HTMLElement | null, e: { clientX: number; clientY: number; button: number }) {
      clearTimeout(timer);
      fired = false;
      if (!target || e.button !== 0) return;
      x = e.clientX;
      y = e.clientY;
      timer = setTimeout(() => {
        fired = true;
        onLong(target);
      }, ms);
    },
    move(e: { clientX: number; clientY: number }) {
      if (Math.abs(e.clientX - x) + Math.abs(e.clientY - y) > 8) clearTimeout(timer);
    },
    cancel() {
      clearTimeout(timer);
    },
  };
}
