/**
 * Receitas de movimento da casa (mesma régua do Relay).
 *
 * Mola para o que o usuário empurra (menu, painel, pílula que desliza); curva curta para o que só
 * aparece e some. Anime só `transform`/`opacity`. Movimento reduzido é tratado uma vez só, pelo
 * `<MotionConfig reducedMotion="user">` do `App`.
 *
 * API: snappy, slide, pop, EASE_OUT, quick, viewSwap, panelVariants, tap, tapIcon.
 */
import type { Transition, Variants } from "motion/react";

/** Botão, interruptor, bolinha que desliza. */
export const snappy: Transition = { type: "spring", stiffness: 600, damping: 34 };
/** Indicador ativo (`layoutId`), troca de painel lateral. */
export const slide: Transition = { type: "spring", stiffness: 500, damping: 38 };
/** Diálogo, menu, popover. */
export const pop: Transition = { type: "spring", stiffness: 380, damping: 30 };

export const EASE_OUT = [0.16, 1, 0.3, 1] as const;
export const quick: Transition = { duration: 0.12 };
export const viewSwap: Transition = { duration: 0.2, ease: EASE_OUT };

export const panelVariants: Variants = {
  initial: { opacity: 0, y: 12, scale: 0.97 },
  animate: { opacity: 1, y: 0, scale: 1 },
  exit: { opacity: 0, y: 8, scale: 0.98 },
};

export const tap = { scale: 0.97 } as const;
export const tapIcon = { scale: 0.9 } as const;
