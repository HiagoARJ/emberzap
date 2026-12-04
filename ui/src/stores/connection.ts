/**
 * Conexão, conta e informações de arranque.
 *
 *   const state = useConnection((s) => s.state);       // ConnectionState
 *   const account = useConnection((s) => s.account);
 *   const deadline = useConnection((s) => s.codeDeadline); // ms (Date.now()) em que o QR/código vence
 */
import { create } from "zustand";
import type { Account, ConnectionState, LaunchInfo } from "@/lib/types";

/** Estados em que a tela de pareamento faz sentido (quando ainda não há conversas). */
export const PAIRING_STATES = new Set<ConnectionState["state"]>(["starting", "waitingForQr", "pairingCode", "loggedOut"]);

/** Prazo absoluto do código atual: o backend manda "vence em N s", que envelhece. */
export function codeDeadline(s: ConnectionState, nowMs: number): number | null {
  return s.state === "waitingForQr" || s.state === "pairingCode" ? nowMs + s.expiresInSecs * 1000 : null;
}

interface ConnectionStore {
  state: ConnectionState;
  /** Já recebemos o estado inicial do backend? Antes disso a casca mostra a abertura. */
  known: boolean;
  account: Account | null;
  launch: LaunchInfo | null;
  codeDeadline: number | null;
  setState: (s: ConnectionState) => void;
  setAccount: (a: Account | null) => void;
  setLaunch: (l: LaunchInfo) => void;
}

export const useConnection = create<ConnectionStore>((set) => ({
  state: { state: "starting" },
  known: false,
  account: null,
  launch: null,
  codeDeadline: null,
  setState: (s) =>
    set((prev) => ({
      state: s,
      known: true,
      codeDeadline: codeDeadline(s, Date.now()),
      account: s.state === "loggedOut" ? null : prev.account,
    })),
  setAccount: (account) => set({ account }),
  setLaunch: (launch) => set({ launch }),
}));
