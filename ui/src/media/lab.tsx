// Laboratório da galeria "Mídia": monta só a `MediaGallery` (com um trilho falso ao lado) sobre a
// simulação de `lab-backend.ts`. Tudo vem pela URL — nada de simular teclado ou mouse:
//   ?tab=media|documents|links  ?theme=light|dark  ?n=5000 (mídias sintéticas)  ?latency=40
//   &sort=oldest|largest  &search=texto  &select=1 (modo seleção)  &preselect=3  &viewer=0
//   &chat=<jid> (só uma conversa)  &width=900  &perf=1 (mede abrir + rolar até o fim)
// Resultados de desempenho ficam em `window.__perf` e no console.
import { MotionGlobalConfig } from "motion";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Toaster } from "sonner";
import "../styles.css";
import { IconChannels, IconChats, IconCommunities, IconMedia, IconSettings, IconStatus } from "@/icons";
import type { GalleryQuery, MediaTab } from "@/lib/types";
import { installGalleryBackend } from "./backend";
import { MediaGallery } from "./index";
import { buildLabSources, labBackend, LAB_SEEDS, rasterPictures } from "./lab-backend";

const q = new URLSearchParams(location.search);
if (q.get("still") ?? /Headless/i.test(navigator.userAgent)) MotionGlobalConfig.skipAnimations = true;
const theme = q.get("theme") === "light" ? "light" : "dark";
document.documentElement.dataset.theme = theme;

interface Perf {
  items: number;
  genMs: number;
  latencyMs: number;
  openMs?: number;
  domNodesOpen?: number;
  cellsOpen?: number;
  queryMs: number[];
  scroll?: {
    frames: number;
    avgMs: number;
    p95Ms: number;
    maxMs: number;
    over50: number;
    loaded: number;
    domNodesEnd: number;
    cellsEnd: number;
    totalMs: number;
    step: number;
    longFrames: { count: number; avgMs: number; scriptMs: number; styleLayoutPaintMs: number };
  };
}

const n = Number(q.get("n") ?? 5000);
const latency = Number(q.get("latency") ?? 40);
const tGen = performance.now();
// Miniaturas em JPEG como as de verdade (`&svg=1` usa os SVG gerados, bem mais caros de pintar).
const pictures = q.get("svg") ? undefined : await rasterPictures(48);
const sources = buildLabSources(n, undefined, pictures);
const perf: Perf = { items: n, genMs: Math.round(performance.now() - tGen), latencyMs: latency, queryMs: [] };
const w = window as unknown as { __perf: Perf; __galleryQueryMs: number[] };
w.__perf = perf;
w.__galleryQueryMs = perf.queryMs;

let loaded = 0;
const backend = labBackend(sources, latency);
const list = backend.api.listGallery;
backend.api.listGallery = async (query) => {
  const page = await list(query);
  loaded += page.length;
  return page;
};
installGalleryBackend(backend);

const chat = q.get("chat") === "1" ? LAB_SEEDS[5]!.jid : q.get("chat");
const width = Number(q.get("width")) || null;
const tab = (q.get("tab") as MediaTab | null) ?? "media";

const rail = [IconChats, IconStatus, IconChannels, IconCommunities];

const t0 = performance.now();
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <div style={{ height: "100vh", display: "flex", background: "var(--app-bg)", maxWidth: width ?? undefined }}>
      <nav style={{ width: 64, flex: "none", display: "flex", flexDirection: "column", alignItems: "center", gap: 6, padding: "12px 0" }} className="text-muted">
        {rail.map((I, i) => (
          <span key={i} className="flex h-10 w-10 items-center justify-center rounded-full">
            <I size={22} />
          </span>
        ))}
        <span style={{ flex: 1 }} />
        <span className="flex h-10 w-10 items-center justify-center rounded-full bg-surface-hover text-fg">
          <IconMedia size={22} />
        </span>
        <span className="flex h-10 w-10 items-center justify-center rounded-full">
          <IconSettings size={22} />
        </span>
      </nav>
      <div style={{ flex: 1, minWidth: 0, padding: "8px 8px 8px 0" }}>
        <MediaGallery
          chat={chat}
          chatName={chat ? LAB_SEEDS.find((s) => s.jid === chat)?.displayName : undefined}
          onClose={() => console.info("[lab] fechar")}
          onOpenMessage={(k) => console.info("[lab] ir para a mensagem", k)}
          initial={{
            tab,
            sort: (q.get("sort") as GalleryQuery["sort"] | null) ?? undefined,
            search: q.get("search") ?? undefined,
            selecting: !!q.get("select"),
            preselect: Number(q.get("preselect") ?? 0) || undefined,
            viewer: q.get("viewer") != null ? Number(q.get("viewer")) : undefined,
          }}
        />
      </div>
    </div>
    <Toaster theme={theme} position="bottom-center" />
  </StrictMode>,
);

const frame = () => new Promise<number>((r) => requestAnimationFrame(r));
const nodes = () => document.getElementsByTagName("*").length;
const cells = () => document.querySelectorAll(".fz-media-cell, .fz-media-item").length;

async function measure() {
  while (!document.querySelector(".fz-media-cell img, .fz-media-item")) await frame();
  await frame();
  await frame();
  perf.openMs = Math.round(performance.now() - t0);
  perf.domNodesOpen = nodes();
  perf.cellsOpen = cells();
  console.info("[lab] aberto", JSON.stringify(perf));
  if (!q.get("perf")) return;

  const sc = document.querySelector<HTMLElement>(".fz-media-scroll")!;
  const step = Number(q.get("step") ?? 1200);
  // Quadros longos (Long Animation Frames): quanto foi script e quanto foi estilo/layout/pintura.
  const loaf = { count: 0, total: 0, script: 0, layout: 0 };
  try {
    new PerformanceObserver((list) => {
      for (const e of list.getEntries() as (PerformanceEntry & { renderStart: number; styleAndLayoutStart: number; scripts: { duration: number }[] })[]) {
        loaf.count++;
        loaf.total += e.duration;
        loaf.script += e.scripts.reduce((a, s) => a + s.duration, 0);
        if (e.styleAndLayoutStart) loaf.layout += e.startTime + e.duration - e.styleAndLayoutStart;
      }
    }).observe({ type: "long-animation-frame", buffered: false });
  } catch {
    /* navegador sem LoAF */
  }
  const frames: number[] = [];
  let last = performance.now();
  const start = last;
  let still = 0;
  let maxNodes = 0;
  while (still < 90) {
    const before = sc.scrollTop;
    sc.scrollTop = before + step;
    await frame();
    const now = performance.now();
    frames.push(now - last);
    last = now;
    maxNodes = Math.max(maxNodes, nodes());
    still = sc.scrollTop === before ? still + 1 : 0;
  }
  const sorted = frames.slice(0, frames.length - 90).sort((a, b) => a - b);
  const pick = (p: number) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))] ?? 0;
  perf.scroll = {
    frames: sorted.length,
    avgMs: +(sorted.reduce((a, b) => a + b, 0) / Math.max(1, sorted.length)).toFixed(1),
    p95Ms: +pick(0.95).toFixed(1),
    maxMs: +pick(1).toFixed(1),
    over50: sorted.filter((f) => f > 50).length,
    loaded,
    domNodesEnd: Math.max(maxNodes, nodes()),
    cellsEnd: cells(),
    totalMs: Math.round(performance.now() - start),
    step,
    longFrames: { count: loaf.count, avgMs: +(loaf.total / Math.max(1, loaf.count)).toFixed(1), scriptMs: Math.round(loaf.script), styleLayoutPaintMs: Math.round(loaf.layout) },
  };
  console.info("[lab] rolagem", JSON.stringify(perf.scroll));
}
void measure();
