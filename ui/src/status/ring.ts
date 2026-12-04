/**
 * Anel segmentado do avatar de status: um arco por atualização, com vãos entre eles.
 *
 *   ringArcs(viewed: boolean[], opts?) → [{ start, end, viewed }]  (graus, 0 = topo, sentido horário)
 *   arcPath(cx, cy, r, start, end)     → atributo `d` de um arco SVG
 *
 * Com um item o anel é contínuo. O vão começa em 6° e encolhe com a quantidade, sem passar de
 * um terço do passo: com muitos itens os arcos viram traços e depois pontos, como no WhatsApp.
 */
export interface RingArc {
  start: number;
  end: number;
  viewed: boolean;
}

export interface RingOptions {
  /** Vão máximo entre arcos, em graus. */
  maxGap?: number;
  /** Arcos não passam disto (acima, os mais antigos são agrupados no primeiro). */
  maxSegments?: number;
}

export function ringGap(count: number, maxGap = 6): number {
  if (count <= 1) return 0;
  const step = 360 / count;
  return Math.min(maxGap, step / 3);
}

export function ringArcs(viewed: readonly boolean[], opts: RingOptions = {}): RingArc[] {
  const maxSegments = opts.maxSegments ?? 120;
  let flags = viewed;
  // Muitos itens: junta os mais antigos (todos visto só se todos vistos) para manter o anel legível.
  if (flags.length > maxSegments) {
    const extra = flags.length - maxSegments + 1;
    const head = flags.slice(0, extra).every(Boolean);
    flags = [head, ...flags.slice(extra)];
  }
  const n = flags.length;
  if (n === 0) return [];
  if (n === 1) return [{ start: 0, end: 360, viewed: Boolean(flags[0]) }];
  const step = 360 / n;
  const gap = ringGap(n, opts.maxGap);
  return flags.map((v, i) => ({ start: i * step + gap / 2, end: (i + 1) * step - gap / 2, viewed: Boolean(v) }));
}

function point(cx: number, cy: number, r: number, deg: number): [number, number] {
  const rad = ((deg - 90) * Math.PI) / 180;
  return [cx + r * Math.cos(rad), cy + r * Math.sin(rad)];
}

const f = (n: number) => Math.round(n * 1000) / 1000;

export function arcPath(cx: number, cy: number, r: number, start: number, end: number): string {
  if (end - start >= 359.999) {
    // Círculo inteiro: dois semicírculos (um arco de 360° não desenha nada).
    return `M ${f(cx)} ${f(cy - r)} A ${r} ${r} 0 1 1 ${f(cx)} ${f(cy + r)} A ${r} ${r} 0 1 1 ${f(cx)} ${f(cy - r)}`;
  }
  const [x1, y1] = point(cx, cy, r, start);
  const [x2, y2] = point(cx, cy, r, end);
  const large = end - start > 180 ? 1 : 0;
  return `M ${f(x1)} ${f(y1)} A ${r} ${r} 0 ${large} 1 ${f(x2)} ${f(y2)}`;
}
