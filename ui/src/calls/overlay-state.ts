/**
 * Máquina de estados da sobreposição de ligação (pura; testada em `overlay-state.test.ts`).
 *
 *   hidden ──ringing (recebida)──▶ incoming ──aceita──▶ ongoing ──ended──▶ ended ──2 s──▶ hidden
 *     └──calling/connecting/active──▶ ongoing                  incoming ──ended──▶ ended
 *
 * Só uma ligação por vez (o backend só faz voz 1:1): enquanto uma está na tela, eventos de outra
 * são ignorados — a não ser que a da tela já tenha terminado.
 */
import type { ActiveCall } from "@/lib/types";

export type OverlayState =
  | { phase: "hidden" }
  | { phase: "incoming"; call: ActiveCall }
  | { phase: "ongoing"; call: ActiveCall }
  | { phase: "ended"; call: ActiveCall };

export type OverlayAction =
  /** Evento `call` do backend (ou resposta de `activeCall` ao montar). */
  | { type: "call"; call: ActiveCall }
  /** Ajuste local imediato (ex.: silenciar) antes do backend confirmar. */
  | { type: "patch"; id: string; patch: Partial<ActiveCall> }
  /** Fim dos 2 s mostrando o motivo do encerramento. */
  | { type: "dismiss"; id: string };

export const HIDDEN: OverlayState = { phase: "hidden" };
/** Tempo que o motivo do encerramento fica na tela. */
export const ENDED_LINGER_MS = 2000;

export function phaseFor(call: ActiveCall): Exclude<OverlayState["phase"], "hidden"> {
  if (call.state === "ended") return "ended";
  if (call.state === "ringing" && call.direction === "incoming") return "incoming";
  return "ongoing";
}

export function overlayReducer(state: OverlayState, action: OverlayAction): OverlayState {
  switch (action.type) {
    case "call": {
      const call = action.call;
      const current = state.phase === "hidden" ? null : state.call;
      const same = current?.id === call.id;
      if (current && !same && state.phase !== "ended") return state; // ocupado com outra
      if (call.state === "ended") {
        // Fim de uma ligação que nunca apareceu (ou de outra): nada a mostrar.
        if (!same) return state;
        return { phase: "ended", call };
      }
      // Depois de encerrada, a mesma ligação não "ressuscita" com um evento atrasado.
      if (same && state.phase === "ended") return state;
      return { phase: phaseFor(call), call } as OverlayState;
    }
    case "patch": {
      if (state.phase === "hidden" || state.call.id !== action.id) return state;
      const call = { ...state.call, ...action.patch };
      return { phase: phaseFor(call), call } as OverlayState;
    }
    case "dismiss":
      return state.phase === "ended" && state.call.id === action.id ? HIDDEN : state;
  }
}

/** O toque só soa enquanto a ligação recebida espera resposta. */
export const shouldRing = (s: OverlayState) => s.phase === "incoming";
