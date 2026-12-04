/**
 * Botões.
 *
 * API estável:
 *   <Button variant="primary|secondary|ghost|danger|link" size="sm|md|lg" icon={IconX}
 *           loading? disabled? ...props de <button>>Rótulo</Button>
 *   <IconButton icon={IconX} label="Texto acessível" size={36} tone="ghost|accent|danger"
 *               active? ...props de <button> />
 *
 * `label` do IconButton vira `aria-label` e `title` (botão sem texto precisa de rótulo).
 * Envolvido num `<Tooltip>`, passe `noTitle` para não aparecerem duas dicas.
 */
import { motion, type HTMLMotionProps } from "motion/react";
import { forwardRef, type ReactNode } from "react";
import type { IconComponent } from "@/icons";
import { cn } from "@/lib/cn";
import { snappy, tap, tapIcon } from "./motion";
import { Spinner } from "./Spinner";

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger" | "link";
export type ButtonSize = "sm" | "md" | "lg";

export interface ButtonProps extends Omit<HTMLMotionProps<"button">, "children"> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  icon?: IconComponent;
  loading?: boolean;
  children?: ReactNode;
}

const VARIANTS: Record<ButtonVariant, string> = {
  primary: "bg-accent text-on-accent hover:brightness-110 shadow-[0_6px_18px_-10px_var(--accent)]",
  secondary: "bg-surface text-fg border border-divider hover:bg-surface-hover",
  ghost: "bg-transparent text-fg hover:bg-surface-hover",
  danger: "bg-danger text-white hover:brightness-110 shadow-[0_6px_18px_-10px_var(--danger)]",
  link: "bg-transparent text-accent hover:underline px-0! h-auto!",
};

const SIZES: Record<ButtonSize, string> = {
  sm: "h-8 px-3 text-[13px] gap-1.5 rounded-lg",
  md: "h-9 px-4 text-sm gap-2 rounded-full",
  lg: "h-11 px-6 text-[15px] gap-2 rounded-full",
};

const ICON: Record<ButtonSize, number> = { sm: 15, md: 16, lg: 18 };

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = "secondary", size = "md", icon: Icon, loading, disabled, className, children, ...rest },
  ref,
) {
  const locked = disabled || loading;
  return (
    <motion.button
      ref={ref}
      type="button"
      whileTap={locked || variant === "link" ? undefined : tap}
      transition={snappy}
      disabled={locked}
      aria-busy={loading || undefined}
      className={cn(
        "inline-flex shrink-0 cursor-pointer items-center justify-center font-medium whitespace-nowrap select-none",
        "transition-[background-color,color,filter,opacity,border-color] disabled:cursor-not-allowed disabled:opacity-50 disabled:shadow-none",
        VARIANTS[variant],
        SIZES[size],
        className,
      )}
      {...rest}
    >
      {loading ? <Spinner size={ICON[size]} /> : Icon ? <Icon size={ICON[size]} className="shrink-0" /> : null}
      {children}
    </motion.button>
  );
});

export interface IconButtonProps extends Omit<HTMLMotionProps<"button">, "children"> {
  icon: IconComponent;
  label: string;
  /** Lado da caixa em px (padrão 36). O ícone tem ~55% disso. */
  size?: number;
  iconSize?: number;
  tone?: "ghost" | "accent" | "danger";
  /** Estado ligado (menu aberto, filtro ativo). */
  active?: boolean;
  /** Não põe o `title` nativo (quando há um `<Tooltip>` em volta). */
  noTitle?: boolean;
}

export const IconButton = forwardRef<HTMLButtonElement, IconButtonProps>(function IconButton(
  { icon: Icon, label, size = 36, iconSize, tone = "ghost", active, noTitle, className, style, ...rest },
  ref,
) {
  const tones = {
    ghost: "text-muted hover:bg-surface-hover hover:text-fg",
    accent: "text-accent hover:bg-accent-soft",
    danger: "text-danger hover:bg-danger/10",
  };
  return (
    <motion.button
      ref={ref}
      type="button"
      aria-label={label}
      title={noTitle ? undefined : label}
      whileTap={rest.disabled ? undefined : tapIcon}
      transition={snappy}
      className={cn(
        "inline-flex shrink-0 cursor-pointer items-center justify-center rounded-full transition-colors disabled:cursor-not-allowed disabled:opacity-40",
        tones[tone],
        active && "bg-surface-hover text-fg",
        className,
      )}
      style={{ width: size, height: size, ...style }}
      {...rest}
    >
      <Icon size={iconSize ?? Math.round(size * 0.55)} />
    </motion.button>
  );
});
