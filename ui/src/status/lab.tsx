// Laboratório das seções Status e Canais: monta os dois painéis lado a lado sobre os simuladores
// `mock-status.ts` + `mock-channels.ts`, sem depender da casca. Tudo pela URL (sem simular teclado/mouse):
//   ?theme=light|dark
//   ?viewer=1 | text | video | many | mine     abre o visualizador (1 = 1º contato de "Recente")
//   ?compose=text | media                       abre o editor de publicação
//   ?mine=1                                     já publica um status seu (anel em "Meu status")
//   ?dialog=create | discover | info            diálogos dos canais
//   ?search=texto                               busca já digitada nos canais (3+ letras consulta o diretório)
//   ?pause=1                                    visualizador já pausado
//   ?still=1                                    sem animações (automático no navegador headless)
import { MotionGlobalConfig } from "motion";
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Toaster } from "sonner";
import "../styles.css";
import type { BackendEvent, Chat, Jid, Profile } from "@/lib/types";
import type { Invoker } from "@/lib/ipc";
import { useChats } from "@/stores/chats";
import { ChannelInfoModal } from "@/channels/parts";
import { createMockChannels } from "@/channels/mock-channels";
import { ChannelsPanel } from "@/channels";
import { avatarArt, sceneArt } from "./art";
import { backendFromInvoker, installSectionBackend, rememberLocalUrl, section } from "./backend";
import { createMockStatus } from "./mock-status";
import { openMediaComposer, openMyStatus, openStatusViewer, openTextComposer, useStatusFeed, useStatusViewer } from "./store";
import { StatusPanel } from "./index";
import type { ChannelInfo } from "@/lib/types";

const q = new URLSearchParams(location.search);
if (q.get("still") ?? /Headless/i.test(navigator.userAgent)) MotionGlobalConfig.skipAnimations = true;
const theme = q.get("theme") === "light" ? "light" : "dark";
document.documentElement.dataset.theme = theme;
document.documentElement.style.setProperty("--titlebar-h", "0px");

/* ---------------------------------- simulação ---------------------------------- */

const listeners = new Set<(e: BackendEvent) => void>();
const emit = (e: BackendEvent) => setTimeout(() => listeners.forEach((l) => l(e)), 0);
const status = createMockStatus(emit);
const channels = createMockChannels(emit);
const muted = new Map<Jid, number | null>();
const PROFILE: Profile = { jid: "5511900000000@s.whatsapp.net", pushName: "Renato Lima", about: "Disponível", avatarUrl: avatarArt("Renato Lima") };

const extras: Record<string, (a: any) => Promise<unknown>> = { // eslint-disable-line @typescript-eslint/no-explicit-any
  get_profile: async () => PROFILE,
  list_chats: async () => {
    const list = await channels.__merge_chats({ chats: [] });
    return list.map((c) => (muted.has(c.jid) ? { ...c, mutedUntil: muted.get(c.jid) ?? null } : c));
  },
  set_muted: async (a: { chat: Jid; untilSecs: number | null }) => {
    muted.set(a.chat, a.untilSecs);
    emit({ type: "chatsChanged" });
  },
  save_temp: async (a: { fileName: string }) => `C:\\lab\\temp\\${Date.now()}-${a.fileName}`,
  download_media: async () => {
    throw new Error("Sem download no laboratório.");
  },
  reveal_path: async () => undefined,
};
const commands = { ...status, ...channels, ...extras };

const invoke: Invoker = async <T,>(cmd: string, args?: Record<string, unknown>) => {
  await new Promise((r) => setTimeout(r, 10 + Math.random() * 30));
  const h = commands[cmd];
  if (!h) throw new Error(`laboratório: comando ${cmd} não simulado`);
  return (await h(args ?? {})) as T;
};

installSectionBackend(
  backendFromInvoker(invoke, async (h) => {
    listeners.add(h);
    return () => listeners.delete(h);
  }),
);

// A store de conversas da casca, alimentada pelo simulador (a casca real relê em `chatsChanged`).
async function fillChats() {
  const list = (await section().api.listChats()) as Chat[];
  const chats = [...list].sort((a, b) => b.lastTs - a.lastTs);
  useChats.setState({ chats, byJid: new Map(chats.map((c) => [c.jid, c])), loaded: true });
}
listeners.add((e) => {
  if (e.type === "chatsChanged") void fillChats();
});

/* ---------------------------------- ações por URL ---------------------------------- */

let ran = false;
async function runQuery() {
  if (ran) return; // StrictMode monta duas vezes
  ran = true;
  if (q.get("mine")) await status.post_text_status!({ text: "Trabalhando no ferrozap hoje 🚀", backgroundColor: "#00897b", font: 0 });
  await useStatusFeed.getState().reload();
  const feed = useStatusFeed.getState().feed;
  const v = q.get("viewer");
  if (v) {
    if (v === "mine") {
      if (!feed.mine.length) {
        await status.post_text_status!({ text: "Trabalhando no ferrozap hoje 🚀", backgroundColor: "#00897b", font: 0 });
        await useStatusFeed.getState().reload();
      }
      openMyStatus();
    } else {
      const all = [...feed.recent, ...feed.viewed];
      const find = (pred: (c: (typeof all)[number]) => number) => {
        for (const c of all) {
          const i = pred(c);
          if (i >= 0) return { c, i };
        }
        return null;
      };
      const hit =
        v === "text"
          ? find((c) => c.items.findIndex((it) => it.content.type === "text"))
          : v === "video"
            ? find((c) => c.items.findIndex((it) => it.content.type === "media" && it.content.media.kind === "video"))
            : v === "many"
              ? find((c) => (c.items.length > 10 ? c.items.findIndex((it) => !it.viewed) : -1))
              : find((c) => c.items.findIndex((it) => !it.viewed && it.content.type === "media"));
      if (hit) openStatusViewer(hit.c.jid, hit.i);
    }
    if (q.get("pause")) setTimeout(() => document.querySelector<HTMLButtonElement>('.fz-st-overlay button[aria-label="Pausar"]')?.click(), 50);
  }
  const c = q.get("compose");
  if (c === "text") openTextComposer();
  if (c === "media") {
    const url = sceneArt("beach");
    const path = "C:\\lab\\fotos\\praia.svg";
    rememberLocalUrl(path, url);
    void openMediaComposer({ path, url, name: "praia.svg", kind: "image" });
  }
}

function Lab() {
  const [info, setInfo] = useState<ChannelInfo | null>(null);
  const [opened, setOpened] = useState<Jid | null>(null);
  const viewerOpen = useStatusViewer((s) => s.open);
  useEffect(() => {
    void runQuery();
    if (q.get("dialog") === "info") void section().api.recommendedChannels().then((l) => setInfo(l[0] ?? null));
  }, []);
  const dialog = q.get("dialog");
  const onOpenChat = (jid: Jid) => setOpened(jid);
  return (
    <div className="flex h-full gap-3 bg-app p-3">
      <div className="h-full w-[520px] shrink-0 overflow-hidden rounded-xl border border-divider bg-panel">
        <StatusPanel onOpenChat={onOpenChat} />
      </div>
      <div className="h-full w-[520px] shrink-0 overflow-hidden rounded-xl border border-divider bg-panel">
        <ChannelsPanel onOpenChat={onOpenChat} initialQuery={q.get("search") ?? ""} initialDialog={dialog === "create" || dialog === "discover" ? dialog : null} />
      </div>
      <div className="flex min-w-0 flex-1 flex-col items-center justify-center gap-2 rounded-xl border border-divider bg-chat text-center text-[13px] text-muted">
        <span>Área da conversa (fora do laboratório)</span>
        {opened && <span className="text-fg">onOpenChat → {opened}</span>}
        {viewerOpen && <span>visualizador aberto</span>}
      </div>
      <ChannelInfoModal info={info} followed={false} onClose={() => setInfo(null)} onOpenChat={onOpenChat} />
    </div>
  );
}

await fillChats();
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Lab />
    <Toaster theme={theme} position="bottom-center" />
  </StrictMode>,
);
