// Folhas de sprites de emoji. Emoji colorido como TEXTO é caro para o Chromium (glifos COLR
// redesenhados a cada quadro: ~1 ms cada), e é isso que travava o seletor antigo. Aqui cada
// emoji é desenhado UMA vez, num worker, numa folha por seção; a grade só copia retângulos
// dessas folhas para um <canvas> por fileira. Enquanto as folhas não chegam, a fileira usa texto.
import { useSyncExternalStore } from "react";
import { chosenEmojiFontUrl, EMBEDDED_EMOJI_FONT_URL, loadEmojiFont } from "@/lib/emojiFont";
import type { AtlasReply, AtlasRequest } from "./glyph-worker";
import { GLYPH_BOX_CSS, GLYPH_FONT_CSS, rasterGlyph } from "./raster";

type Source = ImageBitmap | HTMLCanvasElement;

interface Slot {
  src: Source;
  x: number;
  y: number;
}

const COLS = 32;
const slots = new Map<string, Slot>();
const listeners = new Set<() => void>();
let version = 0;
let complete = false;
let requestId = 0;
let started: string[][] | null = null;
let dpr = 1;
let cell = GLYPH_BOX_CSS;
let fontPx = GLYPH_FONT_CSS;
let worker: Worker | null = null;
let extra: { canvas: HTMLCanvasElement; ctx: CanvasRenderingContext2D; n: number } | null = null;
/** Tempos (ms) de cada folha no worker, para o laboratório; `builds` = quantas vezes começou. */
export const atlasStats: { groups: number[]; startedAt: number; doneAt: number; builds: number } = { groups: [], startedAt: 0, doneAt: 0, builds: 0 };

function bump() {
  version++;
  for (const l of listeners) l();
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => listeners.delete(l);
};

/** Versão das folhas (muda quando uma seção fica pronta); fileiras memoizadas usam como chave. */
export const useAtlasVersion = () => useSyncExternalStore(subscribe, () => version);

/** Todas as seções prontas: emoji fora das folhas (tons) é desenhado na hora. */
export const atlasComplete = () => complete;

/** O emoji já pode ser desenhado da folha? */
export const hasGlyph = (e: string) => slots.has(e);

function measure() {
  dpr = Math.min(3, Math.max(1, window.devicePixelRatio || 1));
  cell = Math.ceil(GLYPH_BOX_CSS * dpr);
  fontPx = Math.round(GLYPH_FONT_CSS * dpr);
}

/** Começa (uma vez) a desenhar as folhas no worker, na ordem das seções recebidas. */
export function startAtlas(groups: string[][]): void {
  if (started || typeof window === "undefined" || typeof Worker === "undefined" || typeof OffscreenCanvas === "undefined") return;
  started = groups;
  build();
  // Mudou a escala (janela levada a outro monitor): refaz na nova resolução.
  const watch = () => {
    const mq = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    mq.addEventListener(
      "change",
      () => {
        // Só refaz se a escala mudou de fato (o evento também dispara em trocas transitórias).
        if (Math.min(3, Math.max(1, window.devicePixelRatio || 1)) !== dpr) {
          reset();
          build();
        }
        watch();
      },
      { once: true },
    );
  };
  watch();
}

function reset() {
  for (const s of new Set([...slots.values()].map((s) => s.src))) if ("close" in s) s.close();
  slots.clear();
  extra = null;
  complete = false;
  bump();
}

function build() {
  if (!started) return;
  measure();
  const groups = started;
  const id = ++requestId;
  atlasStats.groups = [];
  atlasStats.startedAt = performance.now();
  atlasStats.doneAt = 0;
  atlasStats.builds++;
  void chosenEmojiFontUrl().then((fontUrl) => {
    if (id !== requestId) return;
    // Fonte do usuário (ex.: a da Apple, ~250 MB em bitmaps CBDT): o documento já a carregou e
    // desenha certo; no worker ela teria de ser lida de novo (o dobro de memória) e não chegou a
    // desenhar. Então as folhas saem na thread principal, aos pedaços, nos momentos ociosos.
    if (fontUrl === EMBEDDED_EMOJI_FONT_URL) buildInWorker(id, groups, fontUrl);
    else void buildOnMain(id, groups);
  });
}

const idle = () =>
  new Promise<void>((resolve) => {
    if ("requestIdleCallback" in window) window.requestIdleCallback(() => resolve(), { timeout: 250 });
    else setTimeout(resolve, 0);
  });

/** Emojis desenhados por fatia antes de devolver a vez à interface. */
const MAIN_CHUNK = 48;

async function buildOnMain(id: number, groups: string[][]) {
  await loadEmojiFont(document.fonts);
  for (let g = 0; g < groups.length; g++) {
    const list = groups[g]!;
    const t0 = performance.now();
    const canvas = document.createElement("canvas");
    canvas.width = COLS * cell;
    canvas.height = Math.max(1, Math.ceil(list.length / COLS)) * cell;
    const ctx = canvas.getContext("2d");
    if (!ctx) continue;
    for (let i = 0; i < list.length; i += MAIN_CHUNK) {
      if (id !== requestId) return;
      const end = Math.min(list.length, i + MAIN_CHUNK);
      for (let j = i; j < end; j++) rasterGlyph(ctx, list[j]!, (j % COLS) * cell, Math.floor(j / COLS) * cell, cell, fontPx);
      await idle();
    }
    list.forEach((e, i) => {
      if (!slots.has(e)) slots.set(e, { src: canvas, x: (i % COLS) * cell, y: Math.floor(i / COLS) * cell });
    });
    atlasStats.groups[g] = Math.round(performance.now() - t0);
    bump();
  }
  complete = true;
  atlasStats.doneAt = performance.now();
  bump();
}

function buildInWorker(id: number, groups: string[][], fontUrl: string) {
  try {
    worker ??= new Worker(new URL("./glyph-worker.ts", import.meta.url), { type: "module" });
  } catch {
    return;
  }
  let pending = groups.length;
  worker.onmessage = (ev: MessageEvent<AtlasReply>) => {
    const { group, bitmap, ms } = ev.data;
    if (ev.data.id !== id) {
      bitmap?.close();
      return;
    }
    atlasStats.groups[group] = Math.round(ms);
    if (bitmap) {
      groups[group]!.forEach((e, i) => {
        if (!slots.has(e)) slots.set(e, { src: bitmap, x: (i % COLS) * cell, y: Math.floor(i / COLS) * cell });
      });
    }
    if (--pending === 0) {
      complete = true;
      atlasStats.doneAt = performance.now();
    }
    bump();
  };
  worker.onerror = () => {
    worker = null;
  };
  // O worker tem a própria cópia do módulo da fonte: recebe a URL já escolhida.
  const req: AtlasRequest = { id, groups, cell, fontPx, cols: COLS, fontUrl };
  worker.postMessage(req);
}

/** Emoji fora das folhas (ex.: com tom): desenha na thread principal numa folha extra. */
function extraSlot(e: string): Slot | null {
  if (!extra) {
    const canvas = document.createElement("canvas");
    canvas.width = COLS * cell;
    canvas.height = 4 * cell;
    const ctx = canvas.getContext("2d");
    if (!ctx) return null;
    extra = { canvas, ctx, n: 0 };
  }
  const i = extra.n++;
  const rows = Math.floor(i / COLS) + 1;
  if (rows * cell > extra.canvas.height) {
    // Cresce copiando o que já existe.
    const old = extra.canvas;
    const canvas = document.createElement("canvas");
    canvas.width = old.width;
    canvas.height = old.height * 2;
    const ctx = canvas.getContext("2d")!;
    ctx.drawImage(old, 0, 0);
    for (const [k, s] of slots) if (s.src === old) slots.set(k, { ...s, src: canvas });
    extra = { canvas, ctx, n: extra.n };
  }
  const x = (i % COLS) * cell;
  const y = Math.floor(i / COLS) * cell;
  rasterGlyph(extra.ctx, e, x, y, cell, fontPx);
  const slot = { src: extra.canvas, x, y };
  slots.set(e, slot);
  return slot;
}

/** A fileira pode ser desenhada pelas folhas? (Se não, usa texto.) */
export function canDrawRow(items: readonly string[]): boolean {
  if (complete) return true;
  return items.every((e) => slots.has(e));
}

/**
 * Desenha uma fileira: cada emoji centrado na sua coluna. `width`/`height` em CSS px;
 * `colWidth` é a largura de cada coluna.
 */
export function drawRow(canvas: HTMLCanvasElement, items: readonly string[], width: number, height: number, colWidth: number): void {
  const W = Math.round(width * dpr);
  const H = Math.round(height * dpr);
  if (canvas.width !== W) canvas.width = W;
  if (canvas.height !== H) canvas.height = H;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.clearRect(0, 0, W, H);
  const y = Math.round(((height - GLYPH_BOX_CSS) / 2) * dpr);
  items.forEach((e, i) => {
    const s = slots.get(e) ?? (complete ? extraSlot(e) : null);
    if (!s) return;
    const x = Math.round((i * colWidth + (colWidth - GLYPH_BOX_CSS) / 2) * dpr);
    ctx.drawImage(s.src, s.x, s.y, cell, cell, x, y, cell, cell);
  });
}
