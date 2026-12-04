/**
 * Diálogo modal e a variante de confirmação, em portal.
 *
 * API estável:
 *   <Modal open onClose title? description? icon? width={480} locked? footer? bodyClassName?>
 *     conteúdo
 *   </Modal>
 *   <ConfirmModal open onClose onConfirm title description? confirmLabel="Sair"
 *                 cancelLabel="Cancelar" danger? loading? />
 *
 * Resolvido aqui: guarda e devolve o foco; foca `[data-autofocus]` ou o 1º focável; armadilha de
 * Tab; Esc fecha (menos com `locked`); clique no fundo fecha; animação de entrada e de saída.
 * Atalhos globais devem ignorar teclas com `document.querySelector('[aria-modal="true"]')`.
 */
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useId, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { IconClose, type IconComponent } from "@/icons";
import { cn } from "@/lib/cn";
import { Button, IconButton } from "./Button";
import { panelVariants, pop } from "./motion";

export interface ModalProps {
  open: boolean;
  onClose: () => void;
  title?: ReactNode;
  description?: ReactNode;
  icon?: IconComponent;
  danger?: boolean;
  children?: ReactNode;
  footer?: ReactNode;
  width?: number;
  locked?: boolean;
  bodyClassName?: string;
  /** Sem cabeçalho, rodapé nem margens: o conteúdo desenha tudo (ex.: "Encaminhar mensagem para"). */
  bare?: boolean;
  /** Altura fixa (px) em vez de crescer com o conteúdo; respeita `max-h-[86vh]`. */
  height?: number;
}

const FOCUSABLE =
  "button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], [tabindex]:not([tabindex='-1'])";

export function Modal({ open, onClose, title, description, icon: Icon, danger, children, footer, width = 480, locked, bodyClassName, bare, height }: ModalProps) {
  const ref = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const previous = useRef<HTMLElement | null>(null);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  const lockedRef = useRef(locked);
  lockedRef.current = locked;

  useEffect(() => {
    if (!open) return;
    previous.current = document.activeElement as HTMLElement | null;
    const t = setTimeout(() => {
      const el = ref.current?.querySelector<HTMLElement>("[data-autofocus]") ?? ref.current?.querySelector<HTMLElement>(FOCUSABLE);
      el?.focus();
    }, 30);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !lockedRef.current) {
        e.stopPropagation();
        e.preventDefault();
        closeRef.current();
        return;
      }
      if (e.key !== "Tab" || !ref.current) return;
      const f = [...ref.current.querySelectorAll<HTMLElement>(FOCUSABLE)];
      if (!f.length) return;
      const first = f[0]!;
      const last = f[f.length - 1]!;
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      clearTimeout(t);
      window.removeEventListener("keydown", onKey, true);
      previous.current?.focus?.();
    };
  }, [open]);

  return createPortal(
    <AnimatePresence>
      {open && (
        <motion.div
          className="fixed inset-0 z-[60] flex items-center justify-center p-6"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.15 }}
        >
          <div className="absolute inset-0 bg-black/50 backdrop-blur-[2px]" onClick={() => !locked && onClose()} />
          <motion.div
            ref={ref}
            role="dialog"
            aria-modal="true"
            aria-labelledby={title ? titleId : undefined}
            className="fz-dialog relative flex max-h-[86vh] w-full flex-col overflow-hidden rounded-2xl"
            style={{ maxWidth: width, height }}
            variants={panelVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            transition={pop}
          >
            {bare && children}
            {!bare && (title || Icon) && (
              <div className="flex items-start gap-3 px-6 pt-5 pb-3">
                {Icon && (
                  <div
                    className={cn(
                      "mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-full",
                      danger ? "bg-danger/15 text-danger" : "bg-accent-soft text-accent",
                    )}
                  >
                    <Icon size={19} />
                  </div>
                )}
                <div className="min-w-0 flex-1">
                  {title && (
                    <h2 id={titleId} className="text-lg font-semibold text-fg">
                      {title}
                    </h2>
                  )}
                  {description && <div className="mt-1 text-sm text-muted">{description}</div>}
                </div>
                {!locked && <IconButton icon={IconClose} label="Fechar" onClick={onClose} size={32} className="-mt-1 -mr-2" />}
              </div>
            )}
            {!bare && children && <div className={cn("min-h-0 flex-1 overflow-y-auto px-6 pb-5", bodyClassName)}>{children}</div>}
            {!bare && footer && <div className="flex items-center justify-end gap-2 px-6 pt-1 pb-5">{footer}</div>}
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  );
}

export interface ConfirmModalProps {
  open: boolean;
  onClose: () => void;
  onConfirm: () => void;
  title: ReactNode;
  description?: ReactNode;
  children?: ReactNode;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
  icon?: IconComponent;
  loading?: boolean;
  width?: number;
}

export function ConfirmModal({
  open,
  onClose,
  onConfirm,
  title,
  description,
  children,
  confirmLabel = "Confirmar",
  cancelLabel = "Cancelar",
  danger,
  icon,
  loading,
  width = 420,
}: ConfirmModalProps) {
  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title}
      description={description}
      icon={icon}
      danger={danger}
      locked={loading}
      width={width}
      footer={
        <>
          <Button variant="secondary" onClick={onClose} disabled={loading}>
            {cancelLabel}
          </Button>
          <Button variant={danger ? "danger" : "primary"} onClick={onConfirm} loading={loading} data-autofocus>
            {confirmLabel}
          </Button>
        </>
      }
    >
      {children}
    </Modal>
  );
}
