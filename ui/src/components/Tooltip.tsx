/**
 * Dica de ferramenta própria, em portal (não é cortada por contêiner com `overflow`).
 *
 * API estável:
 *   <Tooltip content="Texto" side="top|bottom|left|right" delay={350}>
 *     <button>…</button>
 *   </Tooltip>
 *
 * Abre no hover e no foco do filho; `content` vazio/null só devolve o filho.
 * O filho fica dentro de um `<span class="inline-flex">` (passe `className` para mudar).
 */
import { AnimatePresence, motion } from "motion/react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { quick } from "./motion";

export interface TooltipProps {
  content: ReactNode;
  children: ReactNode;
  side?: "top" | "bottom" | "right" | "left";
  delay?: number;
  className?: string;
  maxWidth?: number;
}

export function Tooltip({ content, children, side = "top", delay = 350, className, maxWidth = 280 }: TooltipProps) {
  const anchor = useRef<HTMLSpanElement>(null);
  const tip = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<{ x: number; y: number } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const show = useCallback(() => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setOpen(true), delay);
  }, [delay]);

  const hide = useCallback(() => {
    clearTimeout(timer.current);
    setOpen(false);
    setPos(null);
  }, []);

  useEffect(() => () => clearTimeout(timer.current), []);

  useLayoutEffect(() => {
    if (!open || !anchor.current) return;
    const r = anchor.current.getBoundingClientRect();
    const w = tip.current?.offsetWidth ?? 160;
    const h = tip.current?.offsetHeight ?? 28;
    let x: number;
    let y: number;
    if (side === "left" || side === "right") {
      x = side === "right" ? r.right + 8 : r.left - w - 8;
      y = r.top + r.height / 2 - h / 2;
    } else {
      x = r.left + r.width / 2 - w / 2;
      y = side === "top" ? r.top - h - 8 : r.bottom + 8;
      if (y < 4) y = r.bottom + 8;
      if (y + h > window.innerHeight - 4) y = r.top - h - 8;
    }
    setPos({
      x: Math.max(8, Math.min(window.innerWidth - w - 8, x)),
      y: Math.max(4, Math.min(window.innerHeight - h - 4, y)),
    });
  }, [open, side, content]);

  if (content == null || content === "" || content === false) return <>{children}</>;

  return (
    <>
      <span
        ref={anchor}
        className={className ?? "inline-flex min-w-0"}
        onPointerEnter={show}
        onPointerLeave={hide}
        onPointerDown={hide}
        onFocus={show}
        onBlur={hide}
      >
        {children}
      </span>
      {createPortal(
        <AnimatePresence>
          {open && (
            <motion.div
              ref={tip}
              role="tooltip"
              initial={{ opacity: 0, y: side === "top" ? 3 : -3 }}
              // Só aparece depois de medir; senão pisca no canto da tela.
              animate={{ opacity: pos ? 1 : 0, y: 0 }}
              exit={{ opacity: 0 }}
              transition={quick}
              className="fz-popover pointer-events-none fixed z-[90] rounded-md px-2.5 py-1.5 text-xs whitespace-pre-line text-fg"
              style={{ left: pos?.x ?? -9999, top: pos?.y ?? -9999, maxWidth }}
            >
              {content}
            </motion.div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </>
  );
}
