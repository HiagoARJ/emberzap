/**
 * Controles de formulário.
 *
 * API estável:
 *   <Switch checked onChange={(v) => …} label="Texto acessível" disabled? />
 *   <Segmented value options={[{ value, label, icon? }]} onChange label="Grupo" />
 *   <SettingRow title description? control={<Switch …/>} disabled? />   // linha de configuração
 *   <TextField value onChange placeholder icon? onClear? inputRef? ...props de <input> />
 *   <Slider value min max step? onChange onCommit? label format? disabled? />
 *       `onChange` a cada passo (arrastando); `onCommit` ao soltar / tecla solta.
 *   <ColorInput value="#rrggbb" onChange label disabled? size? />  // bolinha com o seletor do sistema
 */
import { motion } from "motion/react";
import { useId, type InputHTMLAttributes, type ReactNode, type Ref } from "react";
import { IconClose, type IconComponent } from "@/icons";
import { cn } from "@/lib/cn";
import { slide, snappy } from "./motion";

export function Switch({
  checked,
  onChange,
  label,
  disabled,
  id,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  disabled?: boolean;
  id?: string;
}) {
  return (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cn(
        "relative inline-flex h-[22px] w-10 shrink-0 items-center rounded-full border transition-colors disabled:cursor-not-allowed disabled:opacity-45",
        checked ? "border-transparent bg-accent" : "border-muted/60 bg-transparent",
      )}
    >
      <motion.span
        layout
        transition={snappy}
        className={cn("block h-3.5 w-3.5 rounded-full", checked ? "ml-[21px] bg-on-accent" : "ml-[3px] bg-muted")}
      />
    </button>
  );
}

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
  icon?: IconComponent;
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: SegmentedOption<T>[];
  onChange: (v: T) => void;
  label: string;
}) {
  const group = useId();
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex rounded-full bg-surface p-0.5">
      {options.map((o) => {
        const on = o.value === value;
        return (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={on}
            onClick={() => onChange(o.value)}
            onKeyDown={(e) => {
              const i = options.findIndex((x) => x.value === value);
              const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
              if (!d) return;
              e.preventDefault();
              const next = options[(i + d + options.length) % options.length]!;
              onChange(next.value);
              (e.currentTarget.parentElement?.querySelectorAll<HTMLElement>("[role=radio]")[options.indexOf(next)])?.focus();
            }}
            tabIndex={on ? 0 : -1}
            className={cn(
              "relative flex h-8 items-center gap-1.5 rounded-full px-3.5 text-[13px] transition-colors",
              on ? "text-chip-on-text" : "text-muted hover:text-fg",
            )}
          >
            {on && <motion.span layoutId={`seg-${group}`} transition={slide} className="absolute inset-0 rounded-full bg-chip-on shadow-sm" />}
            {o.icon && <o.icon size={15} className="relative" />}
            <span className="relative">{o.label}</span>
          </button>
        );
      })}
    </div>
  );
}

export function SettingRow({
  title,
  description,
  control,
  disabled,
  htmlFor,
}: {
  title: ReactNode;
  description?: ReactNode;
  control: ReactNode;
  disabled?: boolean;
  htmlFor?: string;
}) {
  return (
    <div className={cn("flex items-center gap-4 py-3", disabled && "opacity-55")}>
      <div className="min-w-0 flex-1">
        <label htmlFor={htmlFor} className="block text-[15px] text-fg">
          {title}
        </label>
        {description && <div className="mt-0.5 text-[13px] leading-snug text-muted">{description}</div>}
      </div>
      <div className="shrink-0">{control}</div>
    </div>
  );
}

export interface TextFieldProps extends Omit<InputHTMLAttributes<HTMLInputElement>, "onChange"> {
  value: string;
  onChange: (v: string) => void;
  icon?: IconComponent;
  onClear?: () => void;
  inputRef?: Ref<HTMLInputElement>;
}

export function TextField({ value, onChange, icon: Icon, onClear, inputRef, className, ...rest }: TextFieldProps) {
  return (
    <div
      className={cn(
        "flex h-9 items-center gap-2 rounded-lg bg-surface px-3 transition-shadow focus-within:ring-2 focus-within:ring-accent/70",
        className,
      )}
    >
      {Icon && <Icon size={17} className="shrink-0 text-muted" />}
      <input
        ref={inputRef}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="min-w-0 flex-1 bg-transparent text-sm text-fg outline-none placeholder:text-muted"
        {...rest}
      />
      {onClear && value && (
        <button
          type="button"
          aria-label="Limpar"
          title="Limpar (Esc)"
          onClick={onClear}
          className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-muted hover:bg-surface-hover hover:text-fg"
        >
          <IconClose size={15} />
        </button>
      )}
    </div>
  );
}

export function Slider({
  value,
  min,
  max,
  step = 1,
  onChange,
  onCommit,
  label,
  format,
  disabled,
  className,
}: {
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (v: number) => void;
  onCommit?: (v: number) => void;
  label: string;
  /** Texto do valor à direita (ex.: `(v) => `${v}%``); sem ele, nada é mostrado. */
  format?: (v: number) => string;
  disabled?: boolean;
  className?: string;
}) {
  const pct = max > min ? ((value - min) / (max - min)) * 100 : 0;
  const commit = (e: { currentTarget: HTMLInputElement }) => onCommit?.(Number(e.currentTarget.value));
  return (
    <div className={cn("flex items-center gap-3", disabled && "opacity-45", className)}>
      <input
        type="range"
        className="fz-slider min-w-0 flex-1"
        aria-label={label}
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        style={{ "--fill": `${pct}%` } as React.CSSProperties}
        onChange={(e) => onChange(Number(e.target.value))}
        onPointerUp={commit}
        onKeyUp={commit}
      />
      {format && <span className="w-11 shrink-0 text-right text-[13px] text-muted tabular-nums">{format(value)}</span>}
    </div>
  );
}

export function ColorInput({
  value,
  onChange,
  label,
  disabled,
  size = 32,
}: {
  value: string;
  onChange: (v: string) => void;
  label: string;
  disabled?: boolean;
  size?: number;
}) {
  return (
    <label
      className={cn(
        "fz-color relative inline-flex shrink-0 cursor-pointer items-center justify-center rounded-full focus-within:ring-2 focus-within:ring-accent focus-within:ring-offset-2 focus-within:ring-offset-panel",
        disabled && "cursor-not-allowed opacity-45",
      )}
      style={{ width: size, height: size, background: value }}
      title={`${label}: ${value}`}
    >
      <input
        type="color"
        aria-label={label}
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value)}
        className="absolute inset-0 h-full w-full cursor-pointer opacity-0 disabled:cursor-not-allowed"
      />
    </label>
  );
}
