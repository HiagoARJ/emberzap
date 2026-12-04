import { describe, expect, it, vi } from "vitest";
import type { ActiveCall, BackendEvent } from "@/lib/types";
import { createMockCalls } from "./mock-calls";
import { HIDDEN, overlayReducer, shouldRing, type OverlayState } from "./overlay-state";

function call(o: Partial<ActiveCall> = {}): ActiveCall {
  return {
    id: "A",
    peer: "551100000001@s.whatsapp.net",
    peerName: "Fulano",
    avatarUrl: null,
    direction: "incoming",
    video: false,
    state: "ringing",
    startedAt: null,
    muted: false,
    endReason: null,
    ...o,
  };
}

const ev = (c: ActiveCall) => ({ type: "call" as const, call: c });

describe("máquina de estados da sobreposição", () => {
  it("recebida: toca, atende, fica ativa, encerra e some depois do dismiss", () => {
    let s: OverlayState = HIDDEN;
    s = overlayReducer(s, ev(call()));
    expect(s.phase).toBe("incoming");
    expect(shouldRing(s)).toBe(true);
    s = overlayReducer(s, ev(call({ state: "connecting" })));
    expect(s.phase).toBe("ongoing");
    expect(shouldRing(s)).toBe(false);
    s = overlayReducer(s, ev(call({ state: "active", startedAt: 100 })));
    expect(s.phase === "ongoing" && s.call.startedAt).toBe(100);
    s = overlayReducer(s, ev(call({ state: "ended", endReason: "Ligação encerrada" })));
    expect(s.phase).toBe("ended");
    expect(s.phase === "ended" && s.call.endReason).toBe("Ligação encerrada");
    expect(overlayReducer(s, { type: "dismiss", id: "outra" })).toBe(s);
    expect(overlayReducer(s, { type: "dismiss", id: "A" })).toEqual(HIDDEN);
  });

  it("saída: calling/connecting/active são a janela em andamento, sem toque", () => {
    let s: OverlayState = HIDDEN;
    for (const state of ["calling", "connecting", "active"] as const) {
      s = overlayReducer(s, ev(call({ direction: "outgoing", state })));
      expect(s.phase).toBe("ongoing");
      expect(shouldRing(s)).toBe(false);
    }
    // "ringing" de saída (tocando do outro lado) também é janela, não cartão de recebida.
    expect(overlayReducer(HIDDEN, ev(call({ direction: "outgoing", state: "ringing" }))).phase).toBe("ongoing");
  });

  it("ignora o fim de ligação que nunca apareceu e eventos de outra ligação", () => {
    expect(overlayReducer(HIDDEN, ev(call({ state: "ended" })))).toBe(HIDDEN);
    const busy = overlayReducer(HIDDEN, ev(call({ id: "A", state: "active", direction: "outgoing" })));
    expect(overlayReducer(busy, ev(call({ id: "B" })))).toBe(busy);
    expect(overlayReducer(busy, ev(call({ id: "B", state: "ended" })))).toBe(busy);
  });

  it("depois de encerrada, evento atrasado não reabre; ligação nova substitui", () => {
    const ended = overlayReducer(overlayReducer(HIDDEN, ev(call({ state: "active" }))), ev(call({ state: "ended" })));
    expect(overlayReducer(ended, ev(call({ state: "active" })))).toBe(ended);
    const next = overlayReducer(ended, ev(call({ id: "B" })));
    expect(next.phase).toBe("incoming");
    expect(next.phase !== "hidden" && next.call.id).toBe("B");
  });

  it("patch local (silenciar) só vale para a ligação da tela", () => {
    const s = overlayReducer(HIDDEN, ev(call({ state: "active" })));
    const m = overlayReducer(s, { type: "patch", id: "A", patch: { muted: true } });
    expect(m.phase === "ongoing" && m.call.muted).toBe(true);
    expect(overlayReducer(s, { type: "patch", id: "B", patch: { muted: true } })).toBe(s);
  });
});

describe("simulador", () => {
  it("faz o ciclo calling → connecting → active → ended e grava no histórico", async () => {
    vi.useFakeTimers();
    try {
      const events: BackendEvent[] = [];
      const cmds = createMockCalls((e) => events.push(e));
      const before = ((await cmds.list_calls!({})) as unknown[]).length;
      await cmds.start_call!({ jid: "5511955501004@s.whatsapp.net" });
      const states = () => events.flatMap((e) => (e.type === "call" ? [e.call.state] : []));
      expect(states()).toEqual(["calling"]);
      await vi.advanceTimersByTimeAsync(2400);
      expect(states().at(-1)).toBe("connecting");
      await vi.advanceTimersByTimeAsync(1000);
      expect(states().at(-1)).toBe("active");
      const active = (await cmds.active_call!({})) as ActiveCall;
      await expect(cmds.start_call!({ jid: active.peer })).rejects.toThrow(/andamento/);
      await cmds.set_call_muted!({ id: active.id, muted: true });
      expect(((await cmds.active_call!({})) as ActiveCall).muted).toBe(true);
      await vi.advanceTimersByTimeAsync(5000);
      await cmds.end_call!({ id: active.id });
      expect(states().at(-1)).toBe("ended");
      expect(await cmds.active_call!({})).toBeNull();
      expect(events.some((e) => e.type === "callsChanged")).toBe(true);
      const log = (await cmds.list_calls!({})) as { outcome: string; durationSecs: number | null }[];
      expect(log).toHaveLength(before + 1);
      expect(log[0]).toMatchObject({ outcome: "answered", durationSecs: 5 });
    } finally {
      vi.useRealTimers();
    }
  });

  it("recebida recusada vira ligação perdida", async () => {
    const events: BackendEvent[] = [];
    const cmds = createMockCalls((e) => events.push(e));
    await cmds.mock_ring_call!({});
    const ringing = (await cmds.active_call!({})) as ActiveCall;
    expect(ringing).toMatchObject({ state: "ringing", direction: "incoming" });
    await cmds.reject_call!({ id: ringing.id });
    const last = events.filter((e) => e.type === "call").at(-1);
    expect(last?.type === "call" && last.call).toMatchObject({ state: "ended", endReason: "Recusada" });
    const log = (await cmds.list_calls!({})) as { direction: string; outcome: string }[];
    expect(log[0]).toMatchObject({ direction: "incoming", outcome: "declined" });
  });
});
