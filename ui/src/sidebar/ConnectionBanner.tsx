// Faixa de estado no topo da lista: conectando, sincronizando, sem conexão.
import { AnimatePresence, motion } from "motion/react";
import { Button } from "@/components/Button";
import { Spinner } from "@/components/Spinner";
import { IconRefresh } from "@/icons";
import { api } from "@/lib/ipc";
import type { ConnectionState } from "@/lib/types";
import { useConnection } from "@/stores/connection";
import { reportError } from "@/stores/notify";

export function reconnect() {
  void api.reconnect().catch((e) => reportError("connection", e));
}

function Body({ state }: { state: ConnectionState }) {
  switch (state.state) {
    case "starting":
    case "connecting":
      return (
        <div className="flex items-center gap-3 px-4 py-3 text-sm text-fg">
          <Spinner size={16} className="text-accent" />
          <span>Conectando…</span>
        </div>
      );
    case "syncing":
      return (
        <div className="px-4 pt-3 pb-3 text-sm text-fg">
          <div className="flex items-center gap-3">
            <Spinner size={16} className="text-accent" />
            <span>Sincronizando mensagens…</span>
          </div>
          <div className="fz-progress mt-2.5 h-[3px] rounded-full bg-accent/20" aria-hidden />
        </div>
      );
    case "offline":
      return (
        <div className="flex items-center gap-3 bg-warn-soft px-4 py-2.5 text-sm">
          <span className="h-2 w-2 shrink-0 rounded-full bg-warn" aria-hidden />
          <div className="min-w-0 flex-1">
            <div className="font-medium text-fg">Sem conexão</div>
            {state.reason && <div className="truncate text-xs text-muted">{state.reason}</div>}
          </div>
          <Button size="sm" variant="secondary" icon={IconRefresh} onClick={reconnect}>
            Reconectar
          </Button>
        </div>
      );
    default:
      return null;
  }
}

const VISIBLE = new Set(["starting", "connecting", "syncing", "offline"]);

export function ConnectionBanner() {
  const state = useConnection((s) => s.state);
  const show = VISIBLE.has(state.state);
  return (
    <AnimatePresence initial={false}>
      {show && (
        <motion.div
          key="banner"
          role="status"
          aria-live="polite"
          initial={{ height: 0, opacity: 0 }}
          animate={{ height: "auto", opacity: 1 }}
          exit={{ height: 0, opacity: 0 }}
          transition={{ duration: 0.2, ease: [0.16, 1, 0.3, 1] }}
          className="mx-3 mb-2 shrink-0 overflow-hidden rounded-xl bg-surface/70"
        >
          <Body state={state} />
        </motion.div>
      )}
    </AnimatePresence>
  );
}
