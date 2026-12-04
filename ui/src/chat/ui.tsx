// Peça de interface que só o painel da conversa usa: o popover de conteúdo livre (menu da
// mensagem com a fileira de reações, seletor de emoji, lista de quem reagiu). Botões, avatar,
// diálogo, menu simples, dica e spinner vêm de `@/components`, da casca.
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import type { IconComponent } from "@/icons";
import { cn } from "@/lib/cn";

export const cx = cn;

/** Há menu, diálogo ou visualizador aberto? Esc deles vem antes do Esc das barras do painel. */
export const overlayOpen = () => !!document.querySelector('.fz-popover, [aria-modal="true"], .fz-viewer');

export type Anchor = { x: number; y: number } | DOMRect | HTMLElement | null;

function anchorRect(a: Anchor): { left: number; top: number; right: number; bottom: number } | null {
  if (!a) return null;
  if (a instanceof HTMLElement) return a.getBoundingClientRect();
  if ("width" in a) return a;
  return { left: a.x, top: a.y, right: a.x, bottom: a.y };
}

type Placement = "bottom-start" | "bottom-end" | "top-start" | "top-end";

/**
 * Caixa flutuante presa a um ponto ou elemento. Fecha com Esc e com clique fora; fica dentro da
 * janela (vira para cima ou para a esquerda quando não cabe); ↑/↓ andam pelos `menuitem`.
 */
export function Popover({
  open,
  anchor,
  onClose,
  children,
  placement = "bottom-start",
  className,
  label,
  role = "menu",
  gap = 6,
}: {
  open: boolean;
  anchor: Anchor;
  onClose: () => void;
  children: ReactNode;
  placement?: Placement;
  className?: string;
  label: string;
  role?: string;
  gap?: number;
}) {
  return createPortal(
    <AnimatePresence>
      {open && (
        <PopoverBody anchor={anchor} onClose={onClose} placement={placement} className={className} label={label} role={role} gap={gap}>
          {children}
        </PopoverBody>
      )}
    </AnimatePresence>,
    document.body,
  );
}

function PopoverBody({
  anchor,
  onClose,
  children,
  placement,
  className,
  label,
  role,
  gap,
}: {
  anchor: Anchor;
  onClose: () => void;
  children: ReactNode;
  placement: Placement;
  className?: string;
  label: string;
  role: string;
  gap: number;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number; origin: string } | null>(null);
  const returnFocus = useRef<Element | null>(null);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;

  useLayoutEffect(() => {
    const el = ref.current;
    // `anchor` é recriado a cada render de quem chama: usa o retângulo da abertura, para não pular.
    const r = anchorRect(anchor);
    if (!el || !r) return;
    const place = () => {
      const w = el.offsetWidth;
      const h = el.offsetHeight;
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const wantTop = placement.startsWith("top");
      const alignEnd = placement.endsWith("end");
      let top = wantTop ? r.top - gap - h : r.bottom + gap;
      if (!wantTop && top + h > vh - 8 && r.top - gap - h > 8) top = r.top - gap - h;
      if (wantTop && top < 8 && r.bottom + gap + h < vh - 8) top = r.bottom + gap;
      let left = alignEnd ? r.right - w : r.left;
      left = Math.max(8, Math.min(left, vw - w - 8));
      top = Math.max(8, Math.min(top, vh - h - 8));
      setPos({ left, top, origin: `${alignEnd ? "right" : "left"} ${top < r.top ? "bottom" : "top"}` });
    };
    place();
    // O conteúdo pode crescer depois de aberto (ex.: "+" das reações vira o seletor de emoji):
    // reposiciona para continuar inteiro dentro da janela.
    const ro = new ResizeObserver(place);
    ro.observe(el);
    return () => ro.disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    returnFocus.current = document.activeElement;
    const el = ref.current;
    el?.querySelector<HTMLElement>("[data-autofocus], [role=menuitem], button, input")?.focus({ preventScroll: true });
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        closeRef.current();
        return;
      }
      if ((e.key === "ArrowDown" || e.key === "ArrowUp") && el) {
        const items = Array.from(el.querySelectorAll<HTMLElement>("[role=menuitem]:not([disabled])"));
        if (!items.length) return;
        e.preventDefault();
        const i = items.indexOf(document.activeElement as HTMLElement);
        const next = e.key === "ArrowDown" ? (i + 1) % items.length : (i - 1 + items.length) % items.length;
        items[next]?.focus();
      }
    };
    const onDown = (e: PointerEvent) => {
      if (el && !el.contains(e.target as Node)) closeRef.current();
    };
    const onBlurWindow = () => closeRef.current();
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("pointerdown", onDown, true);
    window.addEventListener("blur", onBlurWindow);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("blur", onBlurWindow);
      const back = returnFocus.current;
      if (back instanceof HTMLElement && document.contains(back)) back.focus({ preventScroll: true });
    };
  }, []);

  return (
    <motion.div
      ref={ref}
      role={role}
      aria-label={label}
      className={cx("fz-popover fz-chat-popover", className)}
      style={{ left: pos?.left ?? -9999, top: pos?.top ?? -9999, transformOrigin: pos?.origin }}
      initial={{ opacity: 0, scale: 0.94 }}
      animate={{ opacity: pos ? 1 : 0, scale: pos ? 1 : 0.94 }}
      exit={{ opacity: 0, scale: 0.96, transition: { duration: 0.1 } }}
      transition={{ type: "spring", stiffness: 520, damping: 34, mass: 0.6 }}
      onContextMenu={(e) => e.preventDefault()}
    >
      {children}
    </motion.div>
  );
}

export function MenuItem({
  icon: Icon,
  children,
  onSelect,
  danger,
  disabled,
}: {
  icon?: IconComponent;
  children: ReactNode;
  onSelect: () => void;
  danger?: boolean;
  disabled?: boolean;
}) {
  return (
    <button type="button" role="menuitem" disabled={disabled} className={cx("fz-menu-item", danger && "is-danger")} onClick={onSelect}>
      {Icon && <Icon size={18} />}
      <span className="min-w-0 flex-1 truncate">{children}</span>
    </button>
  );
}
