// Laboratório do painel da conversa: monta só o `ChatView` sobre a simulação de `lab-backend.ts`.
// Tudo que se quer ver vem pela URL — nada de simular teclado ou mouse:
//   ?chat=direto|grupo|midia|vazio|nenhum   ?theme=light|dark   ?presence=online|offline
//   &typing=1  &recording=1  &playing=1  &reply=1  &edit=1  &menu=1  &react=1  &viewer=1
//   &attach=1  &info=1  &search=1  &top=1 (rola até o começo)  &revoke=1  &width=700
//   &forward=1  &msginfo=1
//   &find=texto (pula até a mensagem e a destaca)  &still=1 (sem animações)
//   &incoming=3 (chegam 3 mensagens)  &send=2 (envia 2 pela API simulada)  &reply=media
//   &n=5000 (histórico longo)  &delay=0 (sem espera do "banco")  &perf=1 (mede e mostra o relatório)
import { MotionGlobalConfig } from "motion";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Toaster } from "sonner";
import "../styles.css";
import { installBackend } from "./backend";
import { ChatView } from "./index";
import { LAB_CHATS, labBackend, labGenMs, simulateActivity, simulateIncoming, startRecordingSim } from "./lab-backend";
import { openMessageInfo, openMessageMenu } from "./ContextMenu";
import { openForward } from "./Forward";
import { openViewer } from "./ImageViewer";
import { openAlbum } from "./Album";
import { useSettings } from "@/stores/settings";
import { DEFAULT_AUTO_DOWNLOAD } from "@/lib/types";
import { EmojiPicker } from "./EmojiPicker";
import { photoSvg } from "@/lib/mock-messages";
import { addAttachments, expectOwnMessage, jumpTo, setPanel, setRecording, setSearchOpen, startEdit, startReply, startSelecting, toggleSelected, useChatStore } from "./store";
import { previewOf, replyTargetOf, searchableText } from "./messages";

const q = new URLSearchParams(location.search);
// `noprewarm=1`: não monta o atlas de emojis na abertura (medir memória com e sem ele).
if (q.get("noprewarm")) window.__fzPickerNoPrewarm = true;
// No navegador sem janela (capturas), o relógio virtual não avança as animações do motion e
// tudo que entra animado ficaria parado no quadro inicial, invisível.
if (q.get("still") ?? /Headless/i.test(navigator.userAgent)) MotionGlobalConfig.skipAnimations = true;
const theme = q.get("theme") === "light" ? "light" : "dark";
document.documentElement.dataset.theme = theme;
installBackend(labBackend);
// `?autodl=0`: sem download automático (para ver as mídias "antes"); `&custom=1`: a conversa
// aberta com regras próprias (painel "Dados da conversa" em Personalizado).
{
  const s = useSettings.getState().settings;
  const seedJid = (LAB_CHATS[q.get("chat") ?? "direto"] ?? LAB_CHATS.direto!).jid;
  useSettings.setState({
    loaded: true,
    settings: {
      ...s,
      autoDownloadEnabled: q.get("autodl") !== "0",
      autoDownloadOverrides: q.get("custom") ? { [seedJid]: { ...DEFAULT_AUTO_DOWNLOAD, video: true, document: true, maxSizeMb: 100 } } : {},
    },
  });
}

const chatKey = q.get("chat") ?? "direto";
const seed = chatKey === "nenhum" ? null : (LAB_CHATS[chatKey] ?? LAB_CHATS.direto!);
const width = Number(q.get("width")) || null;

function whenLoaded(run: () => void) {
  const check = () => {
    const s = useChatStore.getState();
    if (s.jid && !s.loading && s.messages.length) setTimeout(run, 250);
    else setTimeout(check, 50);
  };
  check();
}

function lastIncoming() {
  return [...useChatStore.getState().messages].reverse().find((m) => !m.key.fromMe && m.content.type === "text");
}

if (seed) {
  whenLoaded(() => {
    const s = useChatStore.getState();
    if (q.get("typing")) {
      const who = seed.kind === "group" ? ["5511991112233@s.whatsapp.net", "5521992223344@s.whatsapp.net"] : [seed.jid];
      simulateActivity(seed.jid, who, q.get("typing") === "rec" ? "recording" : "typing");
    }
    if (q.get("reply")) {
      // `reply=media`: responde à foto mais recente (barra com ícone de câmera).
      const m = q.get("reply") === "media" ? [...s.messages].reverse().find((x) => x.content.type === "media" && x.content.media.kind === "image") : lastIncoming();
      if (m) startReply(replyTargetOf(m));
    }
    if (q.get("edit")) {
      const m = [...s.messages].reverse().find((x) => x.key.fromMe && x.content.type === "text");
      if (m && m.content.type === "text") startEdit(m.key, m.content.text);
    }
    if (q.get("recording")) {
      setRecording({ starting: false, level: 0, elapsedMs: 0, levels: [] });
      startRecordingSim();
    }
    if (q.get("playing")) {
      const voice = [...s.messages].reverse().find((x) => x.content.type === "media" && x.content.media.kind === "voice" && x.content.media.localPath);
      if (voice && voice.content.type === "media") void labBackend.api!.audioPlay(voice.content.media.localPath!).then(() => labBackend.api!.audioSeek(4000));
    }
    if (q.get("menu") || q.get("react")) {
      const m = lastIncoming();
      const el = m && document.querySelector<HTMLElement>(`[data-message-id="${m.key.id}"]`);
      if (m && el) {
        const r = el.getBoundingClientRect();
        openMessageMenu(m.key.id, { x: r.left + 40, y: r.top + 10 }, q.get("react") ? "react" : "full");
      }
    }
    // `viewer=1`: foto baixada; `viewer=dl`: foto NÃO baixada (o visualizador pede o download e
    // mostra o anel; com `&dlms=600000` fica no anel, com `&dlfail=1` mostra o erro);
    // `viewer=<id>`: a mensagem com esse id.
    const viewer = q.get("viewer");
    if (viewer) {
      const isImg = (x: (typeof s.messages)[number]) => x.content.type === "media" && x.content.media.kind === "image";
      const img =
        viewer === "1"
          ? [...s.messages].reverse().find((x) => isImg(x) && x.content.type === "media" && x.content.media.localUrl)
          : viewer === "dl"
            ? [...s.messages].reverse().find((x) => isImg(x) && x.content.type === "media" && !x.content.media.localUrl && x.content.media.thumbnail?.startsWith("data:image/svg"))
            : s.messages.find((x) => x.key.id === viewer);
      if (img) openViewer(img.key.id);
    }
    // `forward=1`: "Encaminhar mensagem para" com a última recebida; `msginfo=1`: "Dados da
    // mensagem" da última enviada.
    if (q.get("forward")) {
      const m = lastIncoming();
      if (m) openForward([m]);
    }
    if (q.get("msginfo")) {
      const m = [...s.messages].reverse().find((x) => x.key.fromMe && x.content.type === "text");
      if (m) openMessageInfo(m.key.id);
    }
    if (q.get("at")) void jumpTo(q.get("at")!);
    if (q.get("album")) {
      const ids = s.messages.filter((x) => x.key.id.startsWith("lab-x-") && x.content.type === "media" && x.content.media.kind === "image").slice(0, 6).map((x) => x.key.id);
      openAlbum(ids);
    }
    if (q.get("attach")) {
      addAttachments([
        { id: "a1", path: "C:\\fotos\\praia.jpg", name: "praia.jpg", size: 2_340_000, kind: "image", previewUrl: photoSvg("beach", 1200, 800, 3), caption: "Olha que dia!" },
        { id: "a2", path: "C:\\fotos\\trilha.jpg", name: "trilha.jpg", size: 1_840_000, kind: "image", previewUrl: photoSvg("mountain", 800, 1200, 4), caption: "" },
        { id: "a3", path: "C:\\docs\\contrato.pdf", name: "contrato.pdf", size: 482_000, kind: "document", previewUrl: null, caption: "" },
      ]);
    }
    const find = q.get("find");
    if (find) {
      const m = s.messages.find((x) => searchableText(x).includes(find) || previewOf(x).includes(find));
      if (m) void jumpTo(m.key.id);
    }
    // Abre o menu "+" de anexos / o seletor de emoji pelo próprio botão da página (clique de DOM,
    // não do sistema).
    if (q.get("plus")) document.querySelector<HTMLButtonElement>(".fz-attach-btn")?.click();
    if (q.get("emoji")) document.querySelector<HTMLButtonElement>('.fz-pill-row button[aria-label="Emoji, GIFs e figurinhas"]')?.click();
    if (q.get("info")) {
      setPanel("info");
      // `info=end`: rola o painel até o fim (download automático da conversa).
      if (q.get("info") === "end") setTimeout(() => document.querySelector(".fz-info-scroll")?.scrollTo({ top: 1e5 }), 400);
    }
    if (q.get("search")) setSearchOpen(true);
    // `type=@tiag`: digita no campo como um usuário (mostra a lista de menções no grupo).
    const typed = q.get("type");
    if (typed) {
      const el = document.querySelector<HTMLTextAreaElement>(".fz-input textarea");
      if (el) {
        el.focus();
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(el, typed);
        el.setSelectionRange(typed.length, typed.length);
        el.dispatchEvent(new Event("input", { bubbles: true }));
      }
    }
    // `chatmenu=1`: abre o menu ⋮ do cabeçalho (clique de DOM no próprio botão); `chatmenu=<texto>`
    // escolhe também o item com esse texto (ex.: "Exportar", "Denunciar", "Silenciar").
    const chatmenu = q.get("chatmenu");
    if (chatmenu) {
      document.querySelector<HTMLButtonElement>('button[aria-label="Mais opções"]')?.click();
      if (chatmenu !== "1")
        setTimeout(() => {
          const item = [...document.querySelectorAll<HTMLElement>("[data-menuitem]")].find((b) => b.textContent?.includes(chatmenu));
          item?.click();
        }, 300);
    }
    // `select=N`: modo de seleção com as N últimas mensagens (texto) marcadas.
    const select = Number(q.get("select") ?? 0);
    if (select) {
      const ids = [...s.messages].reverse().filter((x) => x.content.type === "text").slice(0, select).map((x) => x.key.id);
      startSelecting(ids[0]);
      ids.slice(1).forEach((id) => toggleSelected(id));
    }
    if (q.get("top")) {
      const el = document.querySelector<HTMLElement>(".fz-timeline");
      if (el) el.scrollTop = 0;
    }
    const incoming = Number(q.get("incoming") ?? 0);
    for (let i = 0; i < incoming; i++) setTimeout(() => simulateIncoming(seed.jid, `Mensagem nova ${i + 1} chegando agora`), 600 + i * 300);
    const sends = Number(q.get("send") ?? 0);
    for (let i = 0; i < sends; i++)
      setTimeout(() => {
        expectOwnMessage();
        void labBackend.api!.sendText(seed.jid, i === 0 ? "Testando o *envio* pelo laboratório ✅" : `Mais uma (${i + 1})`, null);
      }, 600 + i * 400);
    if (q.get("revoke")) {
      const m = [...s.messages].reverse().find((x) => x.key.fromMe && x.content.type === "text" && x.status === "read");
      if (m) {
        openMessageMenu(m.key.id, { x: 600, y: 300 });
        setTimeout(() => document.querySelectorAll<HTMLButtonElement>(".fz-menu-item.is-danger")[0]?.click(), 300);
      }
    }
  });
}

/* ---- desempenho (`?perf=1`, use com `&n=5000&delay=0`) --------------------------------------
   Mede, sem tocar em teclado nem mouse (só `scrollTop` do próprio elemento):
   1. abrir: do render até a primeira linha no DOM; 2. subir até o topo paginando;
   3. descer tudo de novo em passos de `step` px por quadro (padrão 900: rolagem bem rápida). */
interface PerfReport {
  messages: number;
  openMs: number;
  /** Só a geração do histórico simulado (fora da interface), já descontada de `openMs`. */
  genMs: number;
  rowsInDomAtOpen: number;
  toTopMs: number;
  pages: number;
  toTopMaxFrameMs: number;
  downFrames: number;
  downAvgFrameMs: number;
  downP95FrameMs: number;
  downMaxFrameMs: number;
  downLongFrames: number;
  rowsInDomMax: number;
}

const frame = () => new Promise<number>((r) => requestAnimationFrame(r));
const pct = (xs: number[], p: number) => [...xs].sort((a, b) => a - b)[Math.min(xs.length - 1, Math.floor(xs.length * p))] ?? 0;

async function runPerf(t0: number) {
  const step = Number(q.get("step")) || 900;
  const rowsInDom = () => document.querySelectorAll(".fz-vrow").length;
  while (!rowsInDom()) await frame();
  const openMs = performance.now() - t0;
  const rowsInDomAtOpen = rowsInDom();
  await new Promise((r) => setTimeout(r, 600));
  const el = document.querySelector<HTMLElement>(".fz-timeline")!;
  let pages = 0;
  const unsub = useChatStore.subscribe((s, p) => {
    if (p.loadingOlder && !s.loadingOlder) pages++;
  });
  let rowsMax = rowsInDomAtOpen;
  const t1 = performance.now();
  let last = t1;
  let maxFrame = 0;
  let still = 0;
  for (;;) {
    el.scrollTop = 0;
    const now = await frame();
    maxFrame = Math.max(maxFrame, now - last);
    last = now;
    rowsMax = Math.max(rowsMax, rowsInDom());
    const s = useChatStore.getState();
    still = !s.hasMore && !s.loadingOlder && el.scrollTop < 2 ? still + 1 : 0;
    if (still > 20 || now - t1 > 60_000) break;
  }
  const toTopMs = performance.now() - t1 - 20 * 16.7;
  unsub();
  const frames: number[] = [];
  last = await frame();
  while (el.scrollTop + el.clientHeight < el.scrollHeight - 4) {
    el.scrollTop += step;
    const now = await frame();
    frames.push(now - last);
    last = now;
    rowsMax = Math.max(rowsMax, rowsInDom());
    if (frames.length > 20_000) break;
  }
  const report: PerfReport = {
    messages: useChatStore.getState().messages.length,
    openMs: Math.round(openMs - labGenMs),
    genMs: Math.round(labGenMs),
    rowsInDomAtOpen,
    toTopMs: Math.round(toTopMs),
    pages,
    toTopMaxFrameMs: Math.round(maxFrame),
    downFrames: frames.length,
    downAvgFrameMs: +(frames.reduce((a, b) => a + b, 0) / Math.max(1, frames.length)).toFixed(1),
    downP95FrameMs: +pct(frames, 0.95).toFixed(1),
    downMaxFrameMs: +Math.max(0, ...frames).toFixed(1),
    downLongFrames: frames.filter((f) => f > 50).length,
    rowsInDomMax: rowsMax,
  };
  (window as unknown as { __perf: PerfReport }).__perf = report;
  console.info("[lab] perf", JSON.stringify(report));
  const out = document.createElement("pre");
  out.id = "perf";
  out.textContent = JSON.stringify(report);
  out.style.cssText = "position:fixed;left:8px;top:8px;z-index:99;background:#000c;color:#0f0;padding:6px;font:12px monospace";
  document.body.append(out);
}

if (q.get("perf") && seed) void runPerf(performance.now());

/* `?jumptest=1` (com `&n=3000&delay=0&posts=0.6`): sobe do fim ao topo em passos de roda (`step`, padrão 120 px)
   e mede o salto: a linha do meio da tela deve descer exatamente o que a rolagem subiu; o resto é salto. */
async function runJumpTest() {
  const step = Number(q.get("step")) || 120;
  while (!document.querySelector(".fz-vrow")) await frame();
  await new Promise((r) => setTimeout(r, 600));
  const el = document.querySelector<HTMLElement>(".fz-timeline")!;
  const anchor = () => {
    const box = el.getBoundingClientRect();
    const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)?.closest<HTMLElement>(".fz-vrow");
    return hit ?? null;
  };
  const jumps: number[] = [];
  let steps = 0;
  let still = 0;
  const t0 = performance.now();
  while (still < 20 && performance.now() - t0 < 120_000) {
    const row = anchor();
    const before = row?.getBoundingClientRect().top ?? 0;
    const top0 = el.scrollTop;
    el.scrollTop = top0 - step;
    const moved = top0 - Math.max(0, top0 - step);
    await frame();
    await frame();
    if (row?.isConnected) jumps.push(Math.abs(row.getBoundingClientRect().top - before - moved));
    steps++;
    const s = useChatStore.getState();
    still = !s.hasMore && !s.loadingOlder && el.scrollTop < 2 ? still + 1 : 0;
  }
  const report = {
    messages: useChatStore.getState().messages.length,
    steps,
    measured: jumps.length,
    maxJump: Math.round(Math.max(0, ...jumps)),
    over20: jumps.filter((j) => j > 20).length,
    over100: jumps.filter((j) => j > 100).length,
    totalJump: Math.round(jumps.reduce((a, b) => a + b, 0)),
  };
  console.info("[lab] jump", JSON.stringify(report));
  const out = document.createElement("pre");
  out.id = "jump";
  out.textContent = JSON.stringify(report);
  out.style.cssText = "position:fixed;left:8px;top:8px;z-index:99;background:#000c;color:#0f0;padding:6px;font:12px monospace";
  document.body.append(out);
}

if (q.get("jumptest") && seed) void runJumpTest();

// `?scrolllog=1`: registra a posição da linha do tempo a cada 250 ms (depurar saltos de rolagem).
if (q.get("scrolllog")) {
  setInterval(() => {
    const el = document.querySelector<HTMLElement>(".fz-timeline");
    if (el) console.info(`[lab] scroll top=${Math.round(el.scrollTop)} h=${el.scrollHeight} n=${useChatStore.getState().messages.length} older=${useChatStore.getState().loadingOlder}`);
  }, 250);
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <div style={{ height: "100vh", display: "flex", background: "var(--app-bg)" }}>
      <div style={{ flex: 1, minWidth: 0, maxWidth: width ?? undefined }}>
        <ChatView jid={seed?.jid ?? null} />
      </div>
      {q.get("picker") && (
        <div className="fz-popover fz-chat-popover" style={{ left: 24, bottom: 80, width: 360 }}>
          <EmojiPicker onPick={(e) => console.info("[lab] emoji", e)} autoFocus={false} />
        </div>
      )}
    </div>
    <Toaster theme={theme} position="bottom-center" />
  </StrictMode>,
);
