/**
 * Indicador de carregamento (anel girando, cor do texto atual).
 *
 * API estável: <Spinner size={16} className? label? />
 * Sem `label` é decorativo (`aria-hidden`); com `label` vira `role="status"`.
 */
import { cn } from "@/lib/cn";

export function Spinner({ size = 16, className, label }: { size?: number; className?: string; label?: string }) {
  const stroke = Math.max(1.5, size / 9);
  const r = size / 2 - stroke;
  const c = 2 * Math.PI * r;
  return (
    <svg
      width={size}
      height={size}
      viewBox={`0 0 ${size} ${size}`}
      className={cn("shrink-0 animate-spin", className)}
      style={{ animationDuration: "0.9s" }}
      role={label ? "status" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
    >
      <circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke="currentColor" strokeOpacity={0.2} strokeWidth={stroke} />
      <circle
        cx={size / 2}
        cy={size / 2}
        r={r}
        fill="none"
        stroke="currentColor"
        strokeWidth={stroke}
        strokeLinecap="round"
        strokeDasharray={`${c * 0.3} ${c}`}
      />
    </svg>
  );
}
