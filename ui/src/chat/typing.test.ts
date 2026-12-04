import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TypingNotifier } from "./typing";

describe("TypingNotifier", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("liga ao digitar e desliga após 5 s parado", () => {
    const sent: boolean[] = [];
    const t = new TypingNotifier((v) => sent.push(v));
    t.input(true);
    t.input(true);
    vi.advanceTimersByTime(2_000);
    t.input(true);
    expect(sent).toEqual([true]);
    vi.advanceTimersByTime(4_900);
    expect(sent).toEqual([true]);
    vi.advanceTimersByTime(200);
    expect(sent).toEqual([true, false]);
    expect(t.active).toBe(false);
  });

  it("reenvia a cada 10 s enquanto continua digitando", () => {
    const sent: boolean[] = [];
    const t = new TypingNotifier((v) => sent.push(v));
    for (let i = 0; i < 12; i++) {
      t.input(true);
      vi.advanceTimersByTime(1_000);
    }
    expect(sent).toEqual([true, true]);
  });

  it("desliga ao apagar o texto ou ao enviar, uma vez só", () => {
    const sent: boolean[] = [];
    const t = new TypingNotifier((v) => sent.push(v));
    t.input(true);
    t.input(false);
    t.stop();
    expect(sent).toEqual([true, false]);
    t.input(true);
    t.stop();
    vi.advanceTimersByTime(10_000);
    expect(sent).toEqual([true, false, true, false]);
  });

  it("parado sem ter ligado não envia nada", () => {
    const sent: boolean[] = [];
    const t = new TypingNotifier((v) => sent.push(v));
    t.stop();
    t.input(false);
    expect(sent).toEqual([]);
  });
});
