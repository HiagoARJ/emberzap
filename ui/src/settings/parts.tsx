/**
 * Peças das páginas de configurações no painel esquerdo (largura de ~370 px):
 *
 *   <Group title="Iniciar e fechar">…</Group>            // título verde pequeno + itens
 *   <ToggleRow title description checked onChange />     // texto à esquerda, interruptor à direita
 *   <StackRow title description>{controle}</StackRow>    // controle largo embaixo do texto
 *   <ChoiceRow title value options onChange />           // valor atual; clique abre a lista
 *   <NavRow icon title subtitle onClick />               // linha da lista de seções
 *   <InfoRow label value />                              // par rótulo/valor (Conta, Ajuda)
 */
import { useId, useRef, useState, type ReactNode } from "react";
import { Menu } from "@/components/Menu";
import { Switch } from "@/components/controls";
import { IconChevronRight, type IconComponent } from "@/icons";
import { cn } from "@/lib/cn";

export function Group({ title, children, className }: { title?: string; children: ReactNode; className?: string }) {
  return (
    <section className={cn("pt-3 pb-2", className)}>
      {title && <h3 className="px-6 pb-1.5 text-[14px] font-medium text-accent">{title}</h3>}
      <div>{children}</div>
    </section>
  );
}

export function Divider() {
  return <div className="mx-6 my-1 h-px bg-divider" role="separator" />;
}

export function ToggleRow({
  title,
  description,
  checked,
  onChange,
  disabled,
}: {
  title: string;
  description?: ReactNode;
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
}) {
  const id = useId();
  return (
    <div className={cn("flex items-center gap-4 px-6 py-3", disabled && "opacity-50")}>
      <label htmlFor={id} className="min-w-0 flex-1 cursor-pointer">
        <div className="text-[15px] text-fg">{title}</div>
        {description && <div className="mt-0.5 text-[13px] leading-snug text-muted">{description}</div>}
      </label>
      <Switch id={id} label={title} checked={checked} onChange={onChange} disabled={disabled} />
    </div>
  );
}

export function StackRow({ title, description, children }: { title: string; description?: ReactNode; children: ReactNode }) {
  return (
    <div className="px-6 py-3">
      <div className="text-[15px] text-fg">{title}</div>
      {description && <div className="mt-0.5 text-[13px] leading-snug text-muted">{description}</div>}
      <div className="mt-2.5">{children}</div>
    </div>
  );
}

export function NavRow({ icon: Icon, title, subtitle, onClick, danger, trailing }: { icon: IconComponent; title: string; subtitle?: string; onClick: () => void; danger?: boolean; trailing?: ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="mx-[10px] flex w-[calc(100%-20px)] items-center gap-[18px] rounded-[10px] px-[14px] py-[13px] text-left transition-colors hover:bg-row-hover focus-visible:bg-row-hover"
    >
      <Icon size={22} strokeWidth={1.6} className={cn("shrink-0", danger ? "text-danger" : "text-muted")} />
      <span className="min-w-0 flex-1">
        <span className={cn("block truncate text-[16px]", danger ? "text-danger" : "text-fg")}>{title}</span>
        {subtitle && <span className="mt-px block truncate text-[13.5px] text-muted">{subtitle}</span>}
      </span>
      {trailing ?? (!danger && <IconChevronRight size={18} className="shrink-0 text-muted/70" />)}
    </button>
  );
}

export interface Choice<T extends string | number | null> {
  value: T;
  label: string;
}

export function ChoiceRow<T extends string | number | null>({
  title,
  description,
  value,
  options,
  onChange,
  disabled,
}: {
  title: string;
  description?: ReactNode;
  value: T | undefined;
  options: Choice<T>[];
  onChange: (v: T) => void;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLButtonElement>(null);
  const current = options.find((o) => o.value === value);
  return (
    <>
      <button
        ref={ref}
        type="button"
        disabled={disabled}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(true)}
        className="mx-[10px] flex w-[calc(100%-20px)] items-center gap-3 rounded-[10px] px-[14px] py-3 text-left transition-colors hover:bg-row-hover disabled:opacity-50 disabled:hover:bg-transparent"
      >
        <span className="min-w-0 flex-1">
          <span className="block text-[15px] text-fg">{title}</span>
          <span className="mt-0.5 block text-[13.5px] text-muted">{current?.label ?? "…"}</span>
          {description && <span className="mt-1 block text-[12.5px] leading-snug text-muted/85">{description}</span>}
        </span>
        <IconChevronRight size={18} className="shrink-0 text-muted/70" />
      </button>
      <Menu
        open={open}
        onClose={() => setOpen(false)}
        anchor={ref.current}
        align="start"
        width={250}
        label={title}
        items={options.map((o) => ({ label: o.label, checked: o.value === value, onSelect: () => onChange(o.value) }))}
      />
    </>
  );
}

export function InfoRow({ label, value, selectable }: { label: string; value: ReactNode; selectable?: boolean }) {
  return (
    <div className="px-6 py-2.5">
      <div className="text-[13px] text-muted">{label}</div>
      <div className={cn("mt-0.5 text-[15px] break-words text-fg", selectable && "selectable")}>{value}</div>
    </div>
  );
}

export function Note({ icon: Icon, children }: { icon?: IconComponent; children: ReactNode }) {
  return (
    <div className="flex gap-2.5 px-6 py-2.5 text-[13px] leading-relaxed text-muted">
      {Icon && <Icon size={16} className="mt-0.5 shrink-0" />}
      <span>{children}</span>
    </div>
  );
}
