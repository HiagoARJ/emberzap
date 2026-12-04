import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { StatusItem } from "@/lib/types";
import { formatCompactCount, formatFollowers, formatStatusTime } from "./format";
import { entryPoints, firstUnviewed, itemDurationMs, Playback, StatusTimer, stepContact, stepPosition } from "./playback";
import { arcPath, ringArcs, ringGap } from "./ring";
import { createMockStatus } from "./mock-status";
import { statusFont, STATUS_FONTS } from "./fonts";

const sum = (xs: number[]) => xs.reduce((a, b) => a + b, 0);

describe("anel segmentado", () => {
  it("sem itens não desenha nada; um item é um círculo inteiro sem vão", () => {
    expect(ringArcs([])).toEqual([]);
    expect(ringArcs([false])).toEqual([{ start: 0, end: 360, viewed: false }]);
  });

  it("um arco por item, cobrindo 360° com vãos iguais", () => {
    const arcs = ringArcs([true, false, false]);
    expect(arcs).toHaveLength(3);
    const gap = ringGap(3);
    expect(gap).toBe(6);
    const lengths = arcs.map((a) => a.end - a.start);
    expect(sum(lengths) + gap * 3).toBeCloseTo(360);
    expect(arcs[0]!.start).toBeCloseTo(gap / 2);
    expect(arcs[1]!.start - arcs[0]!.end).toBeCloseTo(gap);
    expect(arcs.map((a) => a.viewed)).toEqual([true, false, false]);
  });

  it("com muitos itens os segmentos e os vãos encolhem (vira tracejado/pontilhado)", () => {
    const few = ringArcs(Array(4).fill(false));
    const many = ringArcs(Array(60).fill(false));
    const len = (a: { start: number; end: number }) => a.end - a.start;
    expect(len(many[0]!)).toBeLessThan(len(few[0]!));
    expect(ringGap(60)).toBeCloseTo(2);
    expect(ringGap(60)).toBeLessThan(ringGap(4));
    expect(len(many[0]!)).toBeCloseTo(4);
  });

  it("acima do limite agrupa os mais antigos no primeiro arco", () => {
    const flags = [...Array(10).fill(true), ...Array(5).fill(false)];
    const arcs = ringArcs(flags, { maxSegments: 6 });
    expect(arcs).toHaveLength(6);
    expect(arcs[0]!.viewed).toBe(true);
    expect(arcs.slice(1).every((a) => !a.viewed)).toBe(true);
  });

  it("caminho SVG começa no topo e o círculo inteiro usa dois arcos", () => {
    expect(arcPath(27, 27, 25, 0, 90)).toBe("M 27 2 A 25 25 0 0 1 52 27");
    expect(arcPath(27, 27, 25, 0, 360).match(/A /g)).toHaveLength(2);
    expect(arcPath(10, 10, 5, 0, 270)).toContain(" 0 1 1 ");
  });
});

describe("cronômetro do visualizador", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 10, 18, 12, 0, 0));
  });
  afterEach(() => vi.useRealTimers());

  it("Playback acumula só enquanto toca", () => {
    const pb = new Playback(5000);
    pb.play();
    vi.advanceTimersByTime(2000);
    pb.pause();
    vi.advanceTimersByTime(10_000);
    expect(pb.elapsed()).toBe(2000);
    pb.play();
    vi.advanceTimersByTime(1000);
    expect(pb.progress()).toBeCloseTo(0.6);
    vi.advanceTimersByTime(10_000);
    expect(pb.elapsed()).toBe(5000);
    expect(pb.done()).toBe(true);
  });

  it("StatusTimer avança após 5 s e respeita a pausa", () => {
    const done = vi.fn();
    const t = new StatusTimer(done);
    t.load(5000);
    vi.advanceTimersByTime(3000);
    t.setPaused(true);
    vi.advanceTimersByTime(60_000);
    expect(done).not.toHaveBeenCalled();
    expect(t.progress()).toBeCloseTo(0.6);
    t.setPaused(false);
    vi.advanceTimersByTime(1999);
    expect(done).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(done).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(20_000);
    expect(done).toHaveBeenCalledTimes(1);
  });

  it("carregar pausado não corre até despausar; novo item zera", () => {
    const done = vi.fn();
    const t = new StatusTimer(done);
    t.setPaused(true);
    t.load(5000);
    vi.advanceTimersByTime(9000);
    expect(t.elapsed()).toBe(0);
    t.setPaused(false);
    vi.advanceTimersByTime(4000);
    t.load(5000);
    expect(t.elapsed()).toBe(0);
    vi.advanceTimersByTime(4999);
    expect(done).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(done).toHaveBeenCalledTimes(1);
  });

  it("vídeo: a duração real substitui a estimada sem perder o tempo corrido", () => {
    const done = vi.fn();
    const t = new StatusTimer(done);
    t.load(5000);
    vi.advanceTimersByTime(2000);
    t.setDuration(12_000);
    vi.advanceTimersByTime(9_999);
    expect(done).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(done).toHaveBeenCalledTimes(1);
  });

  it("duração por tipo: 5 s para imagem/texto, a do vídeo (com teto)", () => {
    const text = { content: { type: "text", text: "oi", backgroundColor: null, font: null } } as StatusItem;
    const video = (s: number | null) => ({ content: { type: "media", media: { kind: "video", durationSecs: s } } }) as unknown as StatusItem;
    expect(itemDurationMs(text)).toBe(5000);
    expect(itemDurationMs(video(12.4))).toBe(12_400);
    expect(itemDurationMs(video(null))).toBe(5000);
    expect(itemDurationMs(video(600))).toBe(60_000);
  });
});

describe("navegação entre itens e contatos", () => {
  const counts = [3, 0, 2, 1];

  it("anda dentro do contato e pula para o primeiro item do próximo (ignorando vazios)", () => {
    expect(stepPosition(counts, { c: 0, i: 0 }, 1)).toEqual({ c: 0, i: 1 });
    expect(stepPosition(counts, { c: 0, i: 2 }, 1)).toEqual({ c: 2, i: 0 });
    expect(stepPosition(counts, { c: 2, i: 1 }, 1)).toEqual({ c: 3, i: 0 });
    expect(stepPosition(counts, { c: 3, i: 0 }, 1)).toBeNull();
  });

  it("para trás vai ao último item do contato anterior; no começo de tudo fica", () => {
    expect(stepPosition(counts, { c: 2, i: 1 }, -1)).toEqual({ c: 2, i: 0 });
    expect(stepPosition(counts, { c: 2, i: 0 }, -1)).toEqual({ c: 0, i: 2 });
    expect(stepPosition(counts, { c: 0, i: 0 }, -1)).toEqual({ c: 0, i: 0 });
  });

  it("pular contato inteiro", () => {
    expect(stepContact(counts, { c: 0, i: 2 }, 1)).toEqual({ c: 2, i: 0 });
    expect(stepContact(counts, { c: 2, i: 1 }, -1)).toEqual({ c: 0, i: 0 });
    expect(stepContact(counts, { c: 3, i: 0 }, 1)).toBeNull();
  });

  it("abre no primeiro não visto", () => {
    expect(firstUnviewed([{ viewed: true }, { viewed: false }, { viewed: false }])).toBe(1);
    expect(firstUnviewed([{ viewed: true }, { viewed: true }])).toBe(0);
  });

  it("ao terminar um contato, o próximo continua do primeiro não visto (3/12 vistos → 4/12)", () => {
    const v = (n: number, seen: number) => ({ items: Array.from({ length: n }, (_, i) => ({ viewed: i < seen })) });
    const queue = [v(5, 5), v(12, 3), v(2, 2)];
    const c = queue.map((q) => q.items.length);
    const starts = entryPoints(queue);
    expect(stepPosition(c, { c: 0, i: 4 }, 1, starts)).toEqual({ c: 1, i: 3 });
    // Contato todo visto recomeça do primeiro.
    expect(stepPosition(c, { c: 1, i: 11 }, 1, starts)).toEqual({ c: 2, i: 0 });
    expect(stepContact(c, { c: 0, i: 1 }, 1, starts)).toEqual({ c: 1, i: 3 });
    // Para trás não muda: último item do anterior / primeiro do contato.
    expect(stepPosition(c, { c: 1, i: 0 }, -1, starts)).toEqual({ c: 0, i: 4 });
    expect(stepContact(c, { c: 2, i: 1 }, -1, starts)).toEqual({ c: 1, i: 0 });
  });
});

describe("formatação", () => {
  const now = new Date(2026, 10, 18, 22, 0, 0);
  const ts = (d: Date) => Math.floor(d.getTime() / 1000);

  it("Hoje às / Ontem às / data", () => {
    expect(formatStatusTime(ts(new Date(2026, 10, 18, 21, 26)), now)).toBe("Hoje às 21:26");
    expect(formatStatusTime(ts(new Date(2026, 10, 18, 7, 5)), now)).toBe("Hoje às 07:05");
    expect(formatStatusTime(ts(new Date(2026, 10, 17, 18, 0)), now)).toBe("Ontem às 18:00");
    expect(formatStatusTime(ts(new Date(2026, 10, 12, 9, 0)), now)).toBe("12/11 às 09:00");
    // virada do mês
    expect(formatStatusTime(ts(new Date(2026, 9, 31, 23, 59)), new Date(2026, 10, 1, 0, 30))).toBe("Ontem às 23:59");
  });

  it("seguidores em pt-BR", () => {
    expect(formatFollowers(232_418)).toBe("232 mil seguidores");
    expect(formatFollowers(1)).toBe("1 seguidor");
    expect(formatFollowers(0)).toBe("0 seguidores");
    expect(formatFollowers(980)).toBe("980 seguidores");
    expect(formatFollowers(12_345)).toBe("12,3 mil seguidores");
    expect(formatFollowers(3_000)).toBe("3 mil seguidores");
    expect(formatFollowers(1_284_000)).toBe("1,2 mi seguidores");
    expect(formatFollowers(null)).toBe("");
    expect(formatCompactCount(2_500_000_000)).toBe("2,5 bi");
    expect(formatCompactCount(999_999)).toBe("999 mil");
  });

  it("fontes 0–5 com recorte", () => {
    expect(STATUS_FONTS).toHaveLength(6);
    expect(statusFont(null)).toBe(STATUS_FONTS[0]);
    expect(statusFont(9)).toBe(STATUS_FONTS[5]);
    expect(statusFont(-1)).toBe(STATUS_FONTS[0]);
  });
});

describe("simulador de status", () => {
  it("separa Recente/Vistos/Silenciados, marca visto e publica", async () => {
    const emit = vi.fn();
    const m = createMockStatus(emit);
    const feed = (await m.list_statuses!({})) as import("@/lib/types").StatusFeed;
    expect(feed.recent.length).toBeGreaterThan(0);
    expect(feed.viewed.every((c) => c.allViewed)).toBe(true);
    expect(feed.muted.every((c) => c.muted)).toBe(true);
    const c = feed.recent.find((x) => x.items.filter((i) => !i.viewed).length === 1)!;
    const it = c.items.find((i) => !i.viewed)!;
    await m.mark_status_viewed!({ key: it.key });
    expect(emit).toHaveBeenCalledWith({ type: "statusChanged" });
    const after = (await m.list_statuses!({})) as import("@/lib/types").StatusFeed;
    expect(after.viewed.some((x) => x.jid === c.jid)).toBe(true);

    await m.post_text_status!({ text: "olá", backgroundColor: "#123456", font: 2 });
    const mine = ((await m.list_statuses!({})) as import("@/lib/types").StatusFeed).mine;
    expect(mine).toHaveLength(1);
    await m.delete_status!({ key: mine[0]!.key });
    expect(((await m.list_statuses!({})) as import("@/lib/types").StatusFeed).mine).toHaveLength(0);
    await expect(m.post_text_status!({ text: "  " })).rejects.toThrow();
  });
});

describe("reconciliação da lista", async () => {
  const { reconcileFeed } = await import("./store");
  it("mantém o objeto do contato que não mudou", async () => {
    const m = createMockStatus(() => undefined);
    type Feed = import("@/lib/types").StatusFeed;
    const a = (await m.list_statuses!({})) as Feed;
    const b = reconcileFeed(a, (await m.list_statuses!({})) as Feed);
    expect(b.recent[0]).toBe(a.recent[0]);
    const target = a.recent[0]!;
    await m.mark_status_viewed!({ key: target.items.find((i) => !i.viewed)!.key });
    const c = reconcileFeed(b, (await m.list_statuses!({})) as Feed);
    const again = [...c.recent, ...c.viewed].find((x) => x.jid === target.jid);
    expect(again).not.toBe(target);
    expect(c.recent[1] ?? null).toBe(c.recent[1] ? b.recent.find((x) => x.jid === c.recent[1]!.jid) : null);
  });
});
