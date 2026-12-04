/**
 * Lógica pura do visualizador de status (testada com relógio falso em `status.test.ts`).
 *
 *   new Playback(durationMs, clock?)      cronômetro pausável de um item
 *   new StatusTimer(onDone)               cronômetro + `setTimeout` do fim; `load`, `setPaused`
 *   stepPosition(counts, pos, dir)        próximo/anterior item atravessando contatos (null = fim)
 *   firstUnviewed(items)                  onde abrir um contato
 *   itemDurationMs(item)                  5 s para imagem/texto; a duração do vídeo
 */
import type { StatusItem } from "@/lib/types";

export const IMAGE_MS = 5000;
const MAX_VIDEO_MS = 60_000;

export function itemDurationMs(item: StatusItem): number {
  if (item.content.type === "media" && (item.content.media.kind === "video" || item.content.media.kind === "gif")) {
    const s = item.content.media.durationSecs;
    if (s && s > 0) return Math.min(MAX_VIDEO_MS, Math.round(s * 1000));
  }
  return IMAGE_MS;
}

export class Playback {
  private startedAt: number | null = null;
  private acc = 0;

  constructor(
    public durationMs: number,
    private clock: () => number = () => Date.now(),
  ) {}

  get playing(): boolean {
    return this.startedAt !== null;
  }

  play(): void {
    if (this.startedAt === null) this.startedAt = this.clock();
  }

  pause(): void {
    if (this.startedAt === null) return;
    this.acc += this.clock() - this.startedAt;
    this.startedAt = null;
  }

  elapsed(): number {
    const run = this.startedAt === null ? 0 : this.clock() - this.startedAt;
    return Math.min(this.durationMs, this.acc + run);
  }

  remaining(): number {
    return Math.max(0, this.durationMs - this.elapsed());
  }

  progress(): number {
    return this.durationMs > 0 ? this.elapsed() / this.durationMs : 1;
  }

  done(): boolean {
    return this.remaining() <= 0;
  }
}

/** Cronômetro do item atual. `onDone` dispara uma vez quando o tempo acaba sem pausa. */
export class StatusTimer {
  private pb: Playback | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private paused = false;
  private fired = false;

  constructor(private onDone: () => void) {}

  load(durationMs: number): void {
    this.clear();
    this.pb = new Playback(durationMs);
    this.fired = false;
    if (!this.paused) this.run();
  }

  /** Vídeo: a duração real chega com os metadados. Mantém o tempo já corrido. */
  setDuration(durationMs: number): void {
    if (!this.pb || this.pb.durationMs === durationMs) return;
    this.pb.durationMs = durationMs;
    if (this.pb.playing) {
      this.clear();
      this.schedule();
    }
  }

  setPaused(paused: boolean): void {
    this.paused = paused;
    if (!this.pb) return;
    if (paused) {
      this.clear();
      this.pb.pause();
    } else {
      this.run();
    }
  }

  get isPaused(): boolean {
    return this.paused;
  }

  elapsed(): number {
    return this.pb?.elapsed() ?? 0;
  }

  progress(): number {
    return this.pb?.progress() ?? 0;
  }

  dispose(): void {
    this.clear();
    this.pb = null;
  }

  private run() {
    if (!this.pb || this.fired) return;
    this.pb.play();
    this.clear();
    this.schedule();
  }

  private schedule() {
    if (!this.pb) return;
    this.timer = setTimeout(() => {
      this.timer = null;
      if (!this.pb || this.fired) return;
      if (!this.pb.done()) {
        this.schedule();
        return;
      }
      this.fired = true;
      this.pb.pause();
      this.onDone();
    }, this.pb.remaining());
  }

  private clear() {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
  }
}

export interface ViewerPos {
  /** Índice do contato na fila. */
  c: number;
  /** Índice do item dentro do contato. */
  i: number;
}

/**
 * Anda um item. No fim de um contato passa ao primeiro item do próximo (pulando vazios); para
 * trás, do primeiro item vai ao último do contato anterior. `null` = acabou (fecha o visualizador).
 * Voltar estando no primeiro item de todos devolve a mesma posição (recomeça o item).
 * `starts[c]` = onde entrar no contato `c` andando para a frente (o primeiro não visto, como no
 * WhatsApp: 3/12 já vistos continua do 4/12); sem ele, entra no primeiro item.
 */
export function stepPosition(counts: readonly number[], pos: ViewerPos, dir: 1 | -1, starts?: readonly number[]): ViewerPos | null {
  const n = counts[pos.c] ?? 0;
  if (dir === 1) {
    if (pos.i + 1 < n) return { c: pos.c, i: pos.i + 1 };
    for (let c = pos.c + 1; c < counts.length; c++) if ((counts[c] ?? 0) > 0) return { c, i: entry(counts, starts, c) };
    return null;
  }
  if (pos.i > 0) return { c: pos.c, i: Math.min(pos.i - 1, n - 1) };
  for (let c = pos.c - 1; c >= 0; c--) {
    const m = counts[c] ?? 0;
    if (m > 0) return { c, i: m - 1 };
  }
  return { c: pos.c, i: 0 };
}

/** Pula para o contato seguinte/anterior inteiro (setas laterais com Shift, silenciar). */
export function stepContact(counts: readonly number[], pos: ViewerPos, dir: 1 | -1, starts?: readonly number[]): ViewerPos | null {
  for (let c = pos.c + dir; c >= 0 && c < counts.length; c += dir) if ((counts[c] ?? 0) > 0) return { c, i: dir === 1 ? entry(counts, starts, c) : 0 };
  return null;
}

function entry(counts: readonly number[], starts: readonly number[] | undefined, c: number): number {
  const i = starts?.[c] ?? 0;
  return i >= 0 && i < (counts[c] ?? 0) ? i : 0;
}

/** Onde entrar em cada contato da fila: o primeiro status ainda não visto. */
export function entryPoints(queue: readonly { items: readonly Pick<StatusItem, "viewed">[] }[]): number[] {
  return queue.map((c) => firstUnviewed(c.items));
}

export function firstUnviewed(items: readonly Pick<StatusItem, "viewed">[]): number {
  const i = items.findIndex((x) => !x.viewed);
  return i < 0 ? 0 : i;
}
