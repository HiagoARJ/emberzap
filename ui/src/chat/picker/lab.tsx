// Laboratório do painel de expressões, sobre a simulação de `mock-picker.ts`. Tudo pela URL —
// nada de simular teclado ou mouse do sistema:
//   ?tab=emoji|gif|sticker   ?theme=light|dark   ?n=2000 (muitas figurinhas/GIFs)
//   &anchor=reaction (só emoji)   &closed=1 (começa fechado)   &search=texto (preenche a busca)
//   &tones=1 (abre o seletor de tom)   &menu=1 (menu de uma figurinha)   &packs=1 (diálogo de pacotes)
//   &create=1 (fluxo "Criar figurinha" com uma imagem fictícia, até a prévia)
//   &perf=1 (mede abertura, nós no DOM, rolagem e digitação; relatório em window.__perf)
//   &cold=1 (com perf: 1ª abertura sem o pré-aquecimento dos dados de emoji)
//   &font=Segoe%20UI%20Symbol (experimento: emoji como texto em outra fonte)
// Medir sem o React de desenvolvimento: build de produção do laboratório em lab.vite.config.ts.
import { MotionGlobalConfig } from "motion";
import { StrictMode, useEffect, useState } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { Toaster } from "sonner";
import "../../styles.css";
import type { BackendEvent, Jid, MediaKind, MessageKey, PickerMediaItem, PickerSource, StickerPack } from "@/lib/types";
import { IconEmoji, IconSticker } from "@/icons";
import { ExpressionPicker, installPickerBackend } from "./index";
import { createMockPicker, stickerSvg } from "./mock-picker";
import { loadEmojiData } from "./emoji";
import { startEmojiAtlas } from "./EmojiPane";
import { atlasComplete, atlasStats } from "./glyphs";

const q = new URLSearchParams(location.search);
if (q.get("still") ?? /Headless/i.test(navigator.userAgent)) MotionGlobalConfig.skipAnimations = true;
document.documentElement.dataset.theme = q.get("theme") === "light" ? "light" : "dark";
const perf = q.has("perf");
if (q.has("cold")) window.__fzPickerNoPrewarm = true;
// Experimento: outra fonte nas células de emoji (`&font=Segoe UI Symbol`).
if (q.get("font")) {
  const st = document.createElement("style");
  st.textContent = `.fz-xp .fz-xp-e { font-family: "${q.get("font")}" !important; }`;
  document.head.append(st);
}

// ---------------------------------------------------------------------------------------------
// Backend simulado

const handlers = new Set<(e: BackendEvent) => void>();
const emit = (e: BackendEvent) => handlers.forEach((h) => h(e));
const cmd = createMockPicker(emit, { count: Number(q.get("n")) || undefined, instant: perf });
const log: string[] = [];
const pushLog = (s: string) => {
  log.unshift(s);
  window.dispatchEvent(new Event("lab-log"));
};

installPickerBackend({
  native: false,
  // `&create=1`: "escolhe" uma imagem fictícia sem abrir o seletor de arquivos.
  pickImage: q.has("create") ? async () => ({ path: "C:\\Temp\\emberzap\\foto.png", preview: stickerSvg(77, false) }) : undefined,
  onBackendEvent: async (h) => {
    handlers.add(h);
    return () => handlers.delete(h);
  },
  api: {
    listPickerMedia: (source: PickerSource, search: string | null) => cmd.list_picker_media!({ source, search }) as Promise<PickerMediaItem[]>,
    listStickerPacks: () => cmd.list_sticker_packs!({}) as Promise<StickerPack[]>,
    sendPickerMedia: async (chat: Jid, id: string, quoted: MessageKey | null) => {
      await cmd.send_picker_media!({ chat, id, quoted });
      pushLog(`enviado ${id}${quoted ? " (respondendo)" : ""}`);
    },
    setStickerFavorite: async (id: string, favorite: boolean) => {
      await cmd.set_sticker_favorite!({ id, favorite });
      pushLog(`${favorite ? "favoritou" : "desfavoritou"} ${id}`);
    },
    createSticker: (sourcePath: string) => cmd.create_sticker!({ sourcePath }) as Promise<string>,
    createVideoSticker: (sourcePath: string) => cmd.create_video_sticker!({ sourcePath }) as Promise<string>,
    sendMedia: async (_chat: Jid, path: string, kind: MediaKind) => {
      pushLog(`sendMedia ${kind} ${path}`);
    },
    saveTemp: async (fileName: string) => `C:\\Temp\\emberzap\\${fileName}`,
    prepareStickerSound: async (sourcePath: string) => {
      pushLog(`som da figurinha de ${sourcePath}`);
      return { path: `C:\\Temp\\emberzap\\som.ogg`, durationSecs: 4, waveform: [] };
    },
    sendSoundSticker: async (_chat: Jid, path: string, sound: string) => {
      pushLog(`figurinha com som ${path} + ${sound}`);
    },
    pickerStickerAudio: async (id: string) => {
      pushLog(`ouvir ${id}`);
      return `C:\\Temp\\emberzap\\${id}.ogg`;
    },
    voiceStart: async () => pushLog("gravando"),
    voiceStopKeep: async () => ({ path: `C:\\Temp\\emberzap\\voz.ogg`, durationSecs: 3, waveform: [] }),
    audioPlay: async (path: string) => pushLog(`tocar ${path}`),
    audioStop: async () => undefined,
  },
});

// ---------------------------------------------------------------------------------------------
// Página

const control: { setOpen?: (v: boolean) => void } = {};
const tabParam = q.get("tab");
const initialTab = tabParam === "gif" || tabParam === "sticker" || tabParam === "emoji" ? tabParam : undefined;
const anchor = q.get("anchor") === "reaction" ? "reaction" : q.get("anchor") === "status" ? "status" : "composer";

function App() {
  const [open, setOpen] = useState(!perf && !q.has("closed"));
  const [mounted, setMounted] = useState(open);
  const [text, setText] = useState("");
  const [, setTick] = useState(0);
  const [btn, setBtn] = useState<HTMLButtonElement | null>(null);
  control.setOpen = (v) => {
    if (v) setMounted(true);
    setOpen(v);
  };
  useEffect(() => {
    const on = () => setTick((t) => t + 1);
    window.addEventListener("lab-log", on);
    return () => window.removeEventListener("lab-log", on);
  }, []);
  return (
    <div className="flex h-full flex-col bg-chat">
      <div className="flex-1 overflow-hidden p-4 text-sm text-muted">
        <div className="mb-2 text-fg">Laboratório do painel de expressões</div>
        <div>Inserido: <span className="font-[var(--font-emoji)] text-fg">{text || "—"}</span></div>
        <ul className="mt-2 space-y-0.5 text-xs">
          {log.slice(0, 6).map((l, i) => (
            <li key={i}>{l}</li>
          ))}
        </ul>
        <pre id="perf" className="mt-3 max-w-[420px] whitespace-pre-wrap text-xs text-fg" />
      </div>
      <div className="flex h-[62px] items-center gap-2 border-t border-divider bg-panel px-3" data-xp-keep>
        <button
          ref={setBtn}
          type="button"
          aria-label="Emojis, GIFs, figurinhas"
          className="grid size-10 place-items-center rounded-full text-muted hover:bg-surface-hover"
          onClick={() => control.setOpen!(!open)}
        >
          {initialTab === "sticker" ? <IconSticker size={23} /> : <IconEmoji size={23} />}
        </button>
        <div className="flex h-10 flex-1 items-center rounded-full bg-surface px-4 text-muted">Digite uma mensagem</div>
      </div>
      {mounted && (
        <ExpressionPicker
          open={open}
          anchorEl={btn}
          chat="5511999990000@s.whatsapp.net"
          anchor={anchor}
          initialTab={initialTab}
          onEmoji={(e) => setText((t) => (t + e).slice(-40))}
          onClose={() => setOpen(false)}
        />
      )}
      <Toaster theme={document.documentElement.dataset.theme as "dark" | "light"} position="bottom-center" />
    </div>
  );
}

createRoot(document.getElementById("root")!).render(
  perf ? (
    <App />
  ) : (
    <StrictMode>
      <App />
    </StrictMode>
  ),
);

// ---------------------------------------------------------------------------------------------
// Estados pela URL (eventos de DOM dentro da página — nada de entrada do sistema)

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const card = () => document.querySelector<HTMLElement>(".fz-xp");
const activePane = () => card()?.querySelector<HTMLElement>(".fz-xp-pane[data-active]") ?? null;

function typeInto(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  setter.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

async function until<T>(get: () => T | null | undefined, ms = 4000): Promise<T | null> {
  const end = performance.now() + ms;
  while (performance.now() < end) {
    const v = get();
    if (v) return v;
    await sleep(30);
  }
  return null;
}

if (!perf) {
  void (async () => {
    const search = q.get("search");
    if (search) {
      const input = await until(() => activePane()?.querySelector<HTMLInputElement>(".fz-xp-search input"));
      if (input) {
        input.focus();
        typeInto(input, search);
      }
    }
    if (q.has("tones")) {
      const pane = await until(() => activePane()?.querySelector(".fz-xp-row") && activePane());
      pane?.querySelector<HTMLButtonElement>('.fz-xp-tab[aria-label="Pessoas"]')?.click();
      await sleep(300);
      const cell = await until(() => pane?.querySelectorAll<HTMLElement>("button[data-b]")[13]);
      cell?.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    }
    if (q.has("menu")) {
      const cell = await until(() => activePane()?.querySelector<HTMLElement>(".fz-xp-st[data-id]:not(.fz-xp-create)"));
      await sleep(200);
      const r = cell?.getBoundingClientRect();
      cell?.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: (r?.left ?? 0) + 40, clientY: (r?.top ?? 0) + 40 }));
    }
    if (q.has("create")) {
      const plus = await until(() => activePane()?.querySelector<HTMLElement>(".fz-xp-create"));
      plus?.click();
    }
    if (q.has("packs")) {
      const plus = await until(() => activePane()?.querySelector<HTMLElement>('.fz-xp-tab[aria-label="Pacotes de figurinhas"]'));
      plus?.click();
    }
  })();
}

// ---------------------------------------------------------------------------------------------
// Medição (?perf=1)

/** Resolve logo depois do próximo quadro pintado. */
const afterPaint = () =>
  new Promise<number>((resolve) =>
    requestAnimationFrame(() => {
      const ch = new MessageChannel();
      ch.port1.onmessage = () => resolve(performance.now());
      ch.port2.postMessage(null);
    }),
  );

const median = (xs: number[]) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length ? s[Math.floor(s.length / 2)]! : NaN;
};
const r1 = (x: number) => Math.round(x * 10) / 10;

async function timeOpen(): Promise<number> {
  const t0 = performance.now();
  flushSync(() => control.setOpen!(true));
  return (await afterPaint()) - t0;
}

async function close() {
  flushSync(() => control.setOpen!(false));
  await afterPaint();
  await afterPaint();
}

async function scrollTest(el: HTMLElement, frames = 150, step = 36) {
  const deltas: number[] = [];
  let maxNodes = 0;
  let last = await afterPaint();
  el.scrollTop = 0;
  for (let i = 0; i < frames; i++) {
    el.scrollTop += step;
    const now = await new Promise<number>((r) => requestAnimationFrame(r));
    deltas.push(now - last);
    last = now;
    if (i % 10 === 0) maxNodes = Math.max(maxNodes, card()!.querySelectorAll("*").length);
  }
  const total = deltas.reduce((a, b) => a + b, 0);
  return {
    fps: r1((deltas.length * 1000) / total),
    p95ms: r1([...deltas].sort((a, b) => a - b)[Math.floor(deltas.length * 0.95)]!),
    framesOver20ms: deltas.filter((d) => d > 20).length,
    frames: deltas.length,
    maxNodesInCard: maxNodes,
  };
}

async function typingTest(word: string) {
  const input = activePane()!.querySelector<HTMLInputElement>(".fz-xp-search input")!;
  input.focus();
  const perKey: number[] = [];
  const t0 = performance.now();
  for (let i = 1; i <= word.length; i++) {
    const k0 = performance.now();
    typeInto(input, word.slice(0, i));
    perKey.push((await afterPaint()) - k0);
  }
  // Espera o valor adiado (useDeferredValue) assentar.
  await afterPaint();
  await afterPaint();
  const settled = performance.now() - t0;
  const cells = activePane()!.querySelectorAll(".fz-xp-row button").length;
  typeInto(input, "");
  await afterPaint();
  await afterPaint();
  return { word, keyToPaintMs: perKey.map(r1), maxKeyMs: r1(Math.max(...perKey)), settledMs: r1(settled), cellsInDom: cells };
}

const longTasks: number[] = [];
try {
  new PerformanceObserver((list) => list.getEntries().forEach((e) => longTasks.push(Math.round(e.duration)))).observe({ type: "longtask", buffered: true });
} catch {
  // sem suporte
}

if (perf) {
  void (async () => {
    await new Promise((r) => (document.readyState === "complete" ? r(null) : window.addEventListener("load", r, { once: true })));
    const out: Record<string, unknown> = { ua: navigator.userAgent.replace(/.*(HeadlessChrome|Edg|Chrome)\/([\d.]+).*/, "$1 $2"), n: Number(q.get("n")) || 23, cold: q.has("cold") };
    if (!q.has("cold")) {
      // Simula "app já carregado": espera o pré-aquecimento no ócio.
      const t = performance.now();
      const data = await loadEmojiData();
      out.prewarmDataMs = r1(performance.now() - t);
      startEmojiAtlas(data);
      await until(() => atlasComplete(), 30000);
      out.atlasWorkerMs = r1(atlasStats.doneAt - atlasStats.startedAt);
      out.atlasPerGroupMs = atlasStats.groups;
      out.atlasBuilds = atlasStats.builds;
      await sleep(300);
    } else {
      await sleep(300);
    }
    longTasks.length = 0;
    out.firstOpenMs = r1(await timeOpen());
    if (q.has("cold")) {
      // A frio, os dados chegam depois: mede até a grade aparecer.
      const t = performance.now();
      await until(() => card()?.querySelector(".fz-xp-row"), 4000);
      await afterPaint();
      out.coldGridReadyAfterOpenMs = r1(performance.now() - t);
    }
    await sleep(200);
    out.nodesInCard = card()!.querySelectorAll("*").length;
    out.nodesInDocument = document.getElementsByTagName("*").length;
    out.emojiButtonsInDom = card()!.querySelectorAll(".fz-xp-e").length;
    await close();
    const reopen: number[] = [];
    for (let i = 0; i < 7; i++) {
      reopen.push(await timeOpen());
      await sleep(60);
      await close();
      await sleep(60);
    }
    out.reopenMs = reopen.map(r1);
    out.reopenMedianMs = r1(median(reopen));
    await timeOpen();
    await sleep(100);
    out.emojiScroll = await scrollTest(activePane()!.querySelector<HTMLElement>(".fz-xp-scroll")!);
    out.emojiScroll2 = await scrollTest(activePane()!.querySelector<HTMLElement>(".fz-xp-scroll")!);
    out.typing = [await typingTest("coração"), await typingTest("bandeira"), await typingTest("a")];
    out.typing2 = [await typingTest("coração"), await typingTest("bandeira")];

    // Figurinhas: 1ª vez que a aba monta, depois rolagem.
    const seg = (label: string) => card()!.querySelector<HTMLButtonElement>(`.fz-xp-seg-btn[aria-label="${label}"]`)!;
    let t = performance.now();
    flushSync(() => seg("Figurinhas").click());
    out.stickerTabFirstMs = r1((await afterPaint()) - t);
    await until(() => activePane()?.querySelectorAll(".fz-xp-st[data-id]:not(.fz-xp-create)").length);
    await sleep(400);
    out.stickerNodesInCard = card()!.querySelectorAll("*").length;
    out.stickerCellsInDom = card()!.querySelectorAll(".fz-xp-st").length;
    out.stickerScroll = await scrollTest(activePane()!.querySelector<HTMLElement>(".fz-xp-scroll")!, 150, 40);

    t = performance.now();
    flushSync(() => seg("GIF").click());
    out.gifTabFirstMs = r1((await afterPaint()) - t);
    await until(() => activePane()?.querySelectorAll(".fz-xp-gifcard").length);
    await sleep(400);
    out.gifCardsInDom = card()!.querySelectorAll(".fz-xp-gifcard").length;
    out.gifScroll = await scrollTest(activePane()!.querySelector<HTMLElement>(".fz-xp-scroll")!, 150, 40);

    t = performance.now();
    flushSync(() => seg("Emoji").click());
    out.backToEmojiMs = r1((await afterPaint()) - t);
    await close();
    const reopenSticker: number[] = [];
    flushSync(() => control.setOpen!(true));
    flushSync(() => seg("Figurinhas").click());
    await afterPaint();
    await close();
    for (let i = 0; i < 5; i++) {
      reopenSticker.push(await timeOpen());
      await sleep(60);
      await close();
    }
    out.reopenStickerMedianMs = r1(median(reopenSticker));
    out.longTasksMs = [...longTasks];
    out.atlasBuildsAtEnd = atlasStats.builds;
    (window as unknown as { __perf: unknown }).__perf = out;
    document.getElementById("perf")!.textContent = JSON.stringify(out, null, 1);
    flushSync(() => control.setOpen!(true));
  })().catch((e: unknown) => {
    (window as unknown as { __perf: unknown }).__perf = { error: String(e instanceof Error ? e.stack : e) };
  });
}
