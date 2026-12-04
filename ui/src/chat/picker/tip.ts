// Uma dica só para o painel inteiro: em vez de um <Tooltip> (com portal e motion) por célula, um
// único elemento que segue o `[data-tip]` sob o ponteiro, por delegação e sem re-render do React.
// Texto: `data-tip` ou, se vazio, o `aria-label` do mesmo elemento.
import { useEffect, type RefObject } from "react";

const DELAY = 450;

export function useSharedTip(root: RefObject<HTMLElement | null>, tip: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const host = root.current;
    const el = tip.current;
    if (!host || !el) return;
    let current: HTMLElement | null = null;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const hide = () => {
      clearTimeout(timer);
      current = null;
      delete el.dataset.show;
    };

    const show = (target: HTMLElement) => {
      const text = target.dataset.tip || target.getAttribute("aria-label") || "";
      if (!text || !target.isConnected) return;
      el.textContent = text;
      const hr = host.getBoundingClientRect();
      const tr = target.getBoundingClientRect();
      const w = el.offsetWidth;
      const h = el.offsetHeight;
      let x = tr.left - hr.left + tr.width / 2 - w / 2;
      let y = tr.top - hr.top - h - 6;
      if (y < 4) y = tr.bottom - hr.top + 6;
      x = Math.max(6, Math.min(hr.width - w - 6, x));
      el.style.transform = `translate(${Math.round(x)}px, ${Math.round(y)}px)`;
      el.dataset.show = "1";
    };

    const over = (e: PointerEvent) => {
      if (e.pointerType === "touch") return;
      const t = (e.target as Element | null)?.closest?.<HTMLElement>("[data-tip]") ?? null;
      if (t === current) return;
      hide();
      if (!t || !host.contains(t)) return;
      current = t;
      timer = setTimeout(() => current === t && show(t), DELAY);
    };
    const leave = () => hide();

    host.addEventListener("pointerover", over);
    host.addEventListener("pointerleave", leave);
    host.addEventListener("pointerdown", leave, true);
    host.addEventListener("scroll", leave, true);
    host.addEventListener("wheel", leave, { passive: true });
    host.addEventListener("keydown", leave, true);
    return () => {
      hide();
      host.removeEventListener("pointerover", over);
      host.removeEventListener("pointerleave", leave);
      host.removeEventListener("pointerdown", leave, true);
      host.removeEventListener("scroll", leave, true);
      host.removeEventListener("wheel", leave);
      host.removeEventListener("keydown", leave, true);
    };
  }, [root, tip]);
}
