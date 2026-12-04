// Laboratório da seção Ligações: painel + área da direita + sobreposição, sobre `mock-calls.ts`.
// Tudo vem pela URL — nada de simular teclado ou mouse:
//   ?theme=light|dark   ?ring=1 (ligação recebida)   ?active=1 (ligação ativa)   ?detail=1|N
//   ?callfail=1 (start_call rejeita → toast)   ?noanswer=1   ?empty=1 (sem histórico nem favoritos)
//   ?devices=input|output (com ?active=1: menu do microfone/alto-falante aberto)   ?outdev=out-headset
//   ?picker=1 (seletor de contato aberto)   ?call=1 (inicia uma ligação de saída pela API simulada)   ?width=520   ?still=1
import { MotionGlobalConfig } from "motion";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { toast, Toaster } from "sonner";
import "../styles.css";
import type { BackendEvent, Jid } from "@/lib/types";
import { useSettings, withDefaults } from "@/stores/settings";
import { useTheme } from "@/stores/theme";
import { installCallsBackend, type CallsApi } from "./backend";
import { CallOverlay, CallsHome, CallsPanel } from "./index";
import { createMockCalls, MOCK_AUDIO_DEVICES, MOCK_CALL_CONTACTS, MOCK_FAVORITES } from "./mock-calls";
import { useCallOverlayUi } from "./overlay-ui";
import { placeCall, useCallsStore } from "./store";
import { ContactPicker } from "./ui";
import { IconCall } from "@/icons";

const q = new URLSearchParams(location.search);
if (q.get("still") ?? /Headless/i.test(navigator.userAgent)) MotionGlobalConfig.skipAnimations = true;
const theme = q.get("theme") === "light" ? "light" : "dark";
useTheme.getState().setMode(theme);

const handlers = new Set<(e: BackendEvent) => void>();
const emit = (ev: BackendEvent) => handlers.forEach((h) => h(ev));
const cmds = createMockCalls(emit);
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const run = async <T,>(cmd: string, args: Record<string, unknown> = {}): Promise<T> => {
  await sleep(20 + Math.random() * 40);
  return (await cmds[cmd]!(args)) as T;
};
if (q.get("empty")) await run("clear_call_log");

const api: CallsApi = {
  listCalls: () => run("list_calls"),
  activeCall: () => run("active_call"),
  startCall: (jid) => run("start_call", { jid }),
  acceptCall: (id) => run("accept_call", { id }),
  rejectCall: (id) => run("reject_call", { id }),
  endCall: (id) => run("end_call", { id }),
  setCallMuted: (id, muted) => run("set_call_muted", { id, muted }),
  clearCallLog: () => run("clear_call_log"),
  listContacts: async () => structuredClone(MOCK_CALL_CONTACTS),
  listAudioDevices: async () => structuredClone(MOCK_AUDIO_DEVICES),
};
installCallsBackend({
  api,
  onBackendEvent: async (h) => {
    handlers.add(h);
    return () => void handlers.delete(h);
  },
});

// Configurações em memória (a gravação ainda passa pelo backend simulado da casca, que aceita).
useSettings.setState({ settings: withDefaults({ theme, outputDevice: q.get("outdev"), favoriteCallContacts: q.get("empty") ? [] : MOCK_FAVORITES }), loaded: true });

const detail = q.get("detail");
if (detail) {
  const pickDetail = () => {
    const g = useCallsStore.getState().groups;
    if (!g.length) return void setTimeout(pickDetail, 50);
    useCallsStore.getState().select(g[Math.max(0, (Number(detail) || 1) - 1)]?.id ?? null);
  };
  pickDetail();
}
if (q.get("call")) setTimeout(() => void placeCall(MOCK_CALL_CONTACTS[3]!.jid), 600);

const devMenu = q.get("devices");
if (devMenu === "input" || devMenu === "output") setTimeout(() => useCallOverlayUi.getState().setDeviceMenu(devMenu), 900);

const width = Number(q.get("width")) || 470;
const openChat = (jid: Jid) => toast(`Abrir conversa com ${MOCK_CALL_CONTACTS.find((c) => c.jid === jid)?.displayName ?? jid}`);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <div className="flex h-screen bg-app">
      <aside className="flex h-full shrink-0 flex-col bg-chrome" style={{ width }}>
        <CallsPanel onOpenChat={openChat} />
      </aside>
      <main className="relative min-w-0 flex-1 overflow-hidden rounded-tl-xl border-t border-l border-divider bg-chat">
        <CallsHome />
      </main>
    </div>
    <CallOverlay />
    {q.get("picker") && <ContactPicker open onClose={() => undefined} title="Nova ligação" actionLabel="Ligar para" actionIcon={IconCall} onPick={(jid) => void placeCall(jid)} />}
    <Toaster theme={theme} position="top-center" />
  </StrictMode>,
);
