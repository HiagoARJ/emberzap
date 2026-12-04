/**
 * Menu suspenso / de contexto, em portal.
 *
 * API estável:
 *   <Menu open onClose anchor={el} | at={{x,y}} items={[...]} label="Opções" width={220} align="end|start" />
 *
 *   type MenuEntry =
 *     | { label; icon?; onSelect; hint?; danger?; disabled?; checked?; note? }
 *     | { section: "Título" }      // rótulo de grupo, não focável
 *     | "sep";
 *
 *   - `checked`: mostra a marca de seleção (itens de rádio, ex.: tema) — vira `menuitemradio`.
 *   - `note`: texto curto à direita, ex.: "em breve" num item desabilitado (também vira `title`).
 *   - `hint`: atalho mostrado à direita ("Ctrl+F"); quem trata a tecla é a tela.
 *
 * Teclado: abre focando o 1º item; ↑/↓ (com volta), Home/End; Enter/Espaço escolhem; Esc/Tab
 * fecham; clique fora fecha. Ao fechar, o foco volta para quem abriu.
 * Para o menu de contexto: `at={{ x: e.clientX, y: e.clientY }}` no `onContextMenu`.
 */
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { IconCheck, type IconComponent } from "@/icons";
import { cn } from "@/lib/cn";
import { quick } from "./motion";

export type MenuEntry =
  | {
      label: ReactNode;
      icon?: IconComponent;
      onSelect: () => void;
      hint?: string;
      danger?: boolean;
      disabled?: boolean;
      checked?: boolean;
      note?: string;
    }
  | { section: string }
  | "sep";

export interface MenuProps {
  open: boolean;
  onClose: () => void;
  items: MenuEntry[];
  anchor?: HTMLElement | null;
  at?: { x: number; y: number } | null;
  align?: "start" | "end";
  label?: string;
  width?: number;
}

export function Menu({ open, onClose, items, anchor, at, align = "end", label, width = 232 }: MenuProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ x: number; y: number; origin: string } | null>(null);
  const opener = useRef<HTMLElement | null>(null);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;

  useLayoutEffect(() => {
    if (!open) {
      setPos(null);
      return;
    }
    opener.current = anchor ?? (document.activeElement as HTMLElement | null);
    const h = ref.current?.offsetHeight ?? items.length * 36;
    let x: number;
    let y: number;
    let up = false;
    if (at) {
      x = at.x;
      y = at.y;
      if (y + h > window.innerHeight - 8) {
        y = at.y - h;
        up = true;
      }
    } else if (anchor) {
      const r = anchor.getBoundingClientRect();
      x = align === "start" ? r.left : r.right - width;
      y = r.bottom + 4;
      if (y + h > window.innerHeight - 8) {
        y = r.top - h - 4;
        up = true;
      }
    } else {
      x = window.innerWidth / 2 - width / 2;
      y = window.innerHeight / 3;
    }
    setPos({
      x: Math.max(8, Math.min(window.innerWidth - width - 8, x)),
      y: Math.max(8, Math.min(window.innerHeight - h - 8, y)),
      origin: `${align === "start" || at ? "left" : "right"} ${up ? "bottom" : "top"}`,
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, anchor, at?.x, at?.y, items.length, width, align]);

  useEffect(() => {
    if (!open) return;
    const t = setTimeout(() => focusables()[0]?.focus(), 0);
    const onDown = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node)) closeRef.current();
    };
    const onBlur = () => closeRef.current();
    window.addEventListener("pointerdown", onDown, true);
    window.addEventListener("blur", onBlur);
    window.addEventListener("resize", onBlur);
    return () => {
      clearTimeout(t);
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("resize", onBlur);
      // Só devolve o foco se ele estava no menu: clicar fora num campo não tem o foco roubado.
      const a = document.activeElement;
      if (!a || a === document.body || ref.current?.contains(a)) opener.current?.focus?.();
    };
  }, [open]);

  const focusables = () => [
    ...(ref.current?.querySelectorAll<HTMLElement>("[data-menuitem]:not([aria-disabled=true])") ?? []),
  ];

  const onKey = (e: KeyboardEvent) => {
    const list = focusables();
    const i = list.indexOf(document.activeElement as HTMLElement);
    const go = (n: number) => list[(n + list.length) % list.length]?.focus();
    if (e.key === "ArrowDown") go(i + 1);
    else if (e.key === "ArrowUp") go(i < 0 ? list.length - 1 : i - 1);
    else if (e.key === "Home") go(0);
    else if (e.key === "End") go(list.length - 1);
    else if (e.key === "Escape" || e.key === "Tab") onClose();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  return createPortal(
    <AnimatePresence>
      {open && (
        <motion.div
          ref={ref}
          role="menu"
          aria-label={label}
          initial={{ opacity: 0, scale: 0.96 }}
          animate={{ opacity: pos ? 1 : 0, scale: 1 }}
          exit={{ opacity: 0, scale: 0.97 }}
          transition={quick}
          onKeyDown={onKey}
          onContextMenu={(e) => e.preventDefault()}
          className="fz-popover fixed z-[80] flex max-h-[min(70vh,520px)] flex-col overflow-y-auto rounded-xl py-1.5"
          style={{ left: pos?.x ?? -9999, top: pos?.y ?? -9999, width, transformOrigin: pos?.origin }}
        >
          {items.map((it, i) => {
            if (it === "sep") return <div key={i} role="separator" className="mx-3 my-1 h-px bg-divider" />;
            if ("section" in it)
              return (
                <div key={i} role="presentation" className="px-4 pt-1.5 pb-1 text-[11px] font-semibold tracking-wide text-muted uppercase">
                  {it.section}
                </div>
              );
            const radio = it.checked !== undefined;
            return (
              <button
                key={i}
                type="button"
                data-menuitem
                role={radio ? "menuitemradio" : "menuitem"}
                aria-checked={radio ? it.checked : undefined}
                tabIndex={-1}
                aria-disabled={it.disabled || undefined}
                title={it.note}
                onClick={() => {
                  if (it.disabled) return;
                  onClose();
                  it.onSelect();
                }}
                className={cn(
                  "mx-1.5 flex items-center gap-3 rounded-lg px-2.5 py-2 text-left text-sm transition-colors outline-none",
                  "hover:bg-surface-hover focus-visible:bg-surface-hover",
                  it.danger ? "text-danger" : "text-fg",
                  it.disabled && "cursor-default opacity-45 hover:bg-transparent",
                )}
              >
                {it.icon ? <it.icon size={18} className={cn("shrink-0", !it.danger && "text-muted")} /> : radio ? <span className="w-[18px]" /> : null}
                <span className="min-w-0 flex-1 truncate">{it.label}</span>
                {it.note && <span className="shrink-0 text-[11px] text-muted">{it.note}</span>}
                {it.hint && <kbd className="shrink-0 font-sans text-[11px] text-muted">{it.hint}</kbd>}
                {radio && it.checked && <IconCheck size={16} className="shrink-0 text-accent" />}
              </button>
            );
          })}
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  );
}
