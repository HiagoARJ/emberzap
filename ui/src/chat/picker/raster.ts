// Desenho de um emoji num quadrado de `cell` px (usado pelo worker das folhas de sprites e, para
// os poucos que faltarem nelas — tons escolhidos —, na thread principal).

import { EMOJI_FAMILY } from "@/lib/emojiFont";

/** A fonte embutida primeiro (ver `lib/emojiFont.ts`); as do sistema só se ela falhar. */
export const EMOJI_FONT = `"${EMOJI_FAMILY}", "Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", sans-serif`;
/** Tamanho do glifo em CSS px (o mesmo `font-size` do texto de reserva em picker.css). */
export const GLYPH_FONT_CSS = 30;
/** Lado do quadrado de cada emoji na folha, em CSS px. */
export const GLYPH_BOX_CSS = 36;

type Ctx = OffscreenCanvasRenderingContext2D | CanvasRenderingContext2D;

/** Desenha `e` centrado no quadrado (x, y, cell), encolhendo se a tinta não couber (bandeiras como letras). */
export function rasterGlyph(ctx: Ctx, e: string, x: number, y: number, cell: number, fontPx: number) {
  ctx.font = `${fontPx}px ${EMOJI_FONT}`;
  ctx.textAlign = "left";
  ctx.textBaseline = "alphabetic";
  const m = ctx.measureText(e);
  const left = m.actualBoundingBoxLeft;
  const w = left + m.actualBoundingBoxRight;
  const asc = m.actualBoundingBoxAscent;
  const h = asc + m.actualBoundingBoxDescent;
  const room = cell * 0.98;
  const s = w > 0 && h > 0 ? Math.min(1, room / w, room / h) : 1;
  ctx.save();
  ctx.translate(x + cell / 2, y + cell / 2);
  if (s < 1) ctx.scale(s, s);
  ctx.fillText(e, -w / 2 + left, -h / 2 + asc);
  ctx.restore();
}
