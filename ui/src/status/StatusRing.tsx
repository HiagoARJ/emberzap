/**
 * Avatar com o anel segmentado de status.
 *
 *   <StatusRing viewed={[true, false, false]} size={54}> <Avatar … size={44}/> </StatusRing>
 *   <StatusRing viewed={[]} …>  // sem anel (só o espaço)
 *
 * Arcos não vistos na cor de destaque; vistos em cinza. Memorizado pelo padrão de vistos.
 */
import { memo, useMemo, type ReactNode } from "react";
import { arcPath, ringArcs } from "./ring";

export interface StatusRingProps {
  viewed: readonly boolean[];
  size?: number;
  stroke?: number;
  /** Força todos os arcos na cor de visto (seção silenciada). */
  dim?: boolean;
  children: ReactNode;
}

export const StatusRing = memo(
  function StatusRing({ viewed, size = 54, stroke = 2.5, dim, children }: StatusRingProps) {
    const r = size / 2 - stroke / 2;
    const arcs = useMemo(() => ringArcs(viewed), [viewed]);
    return (
      <span className="relative flex shrink-0 items-center justify-center" style={{ width: size, height: size }}>
        {arcs.length > 0 && (
          <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} className="absolute inset-0" aria-hidden>
            {arcs.map((a, i) => (
              <path
                key={i}
                d={arcPath(size / 2, size / 2, r, a.start, a.end)}
                fill="none"
                strokeWidth={stroke}
                strokeLinecap={arcs.length > 40 ? "round" : "butt"}
                stroke={a.viewed || dim ? "color-mix(in srgb, var(--text-muted) 70%, transparent)" : "var(--accent)"}
              />
            ))}
          </svg>
        )}
        {children}
      </span>
    );
  },
  (a, b) => a.size === b.size && a.dim === b.dim && a.stroke === b.stroke && a.children === b.children && a.viewed.join() === b.viewed.join(),
);
