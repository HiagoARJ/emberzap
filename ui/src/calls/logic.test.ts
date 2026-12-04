import { afterEach, describe, expect, it, vi } from "vitest";
import type { CallLogEntry } from "@/lib/types";
import { callKind, callLabel, callStatusText, createTicker, deviceChoices, formatCallDuration, formatCallTime, formatElapsed, groupCalls, outcomeText } from "./logic";

const at = (y: number, mo: number, d: number, h = 12, mi = 0) => Math.floor(new Date(y, mo - 1, d, h, mi).getTime() / 1000);
const NOW = new Date(2026, 10, 18, 22, 0); // quarta-feira, 18/11/2026 22:00

let seq = 0;
function entry(o: Partial<CallLogEntry>): CallLogEntry {
  return {
    id: `c${++seq}`,
    peer: "551100000001@s.whatsapp.net",
    peerName: "Fulano",
    avatarUrl: null,
    video: false,
    direction: "incoming",
    outcome: "answered",
    timestamp: at(2026, 11, 18, 21, 39),
    durationSecs: 60,
    count: 1,
    ...o,
  };
}

describe("rotulagem", () => {
  it("classifica e rotula como o WhatsApp", () => {
    expect(callKind({ direction: "outgoing", outcome: "unanswered" })).toBe("outgoing");
    expect(callKind({ direction: "outgoing", outcome: "declined" })).toBe("outgoing");
    expect(callKind({ direction: "incoming", outcome: "missed" })).toBe("missed");
    expect(callKind({ direction: "incoming", outcome: "declined" })).toBe("missed");
    expect(callKind({ direction: "incoming", outcome: "elsewhere" })).toBe("incoming");
    expect(callKind({ direction: "incoming", outcome: "answered" })).toBe("incoming");
    expect(callLabel("missed")).toBe("Ligação perdida");
    expect(callLabel("incoming")).toBe("Ligação recebida");
    expect(callLabel("outgoing")).toBe("Ligação efetuada");
  });

  it("formata a hora da lista", () => {
    expect(formatCallTime(at(2026, 11, 18, 21, 39), NOW)).toBe("21:39");
    expect(formatCallTime(at(2026, 11, 17, 8, 0), NOW)).toBe("Ontem");
    expect(formatCallTime(at(2026, 11, 16, 8, 0), NOW)).toBe("segunda-feira");
    expect(formatCallTime(at(2026, 11, 14, 8, 0), NOW)).toBe("sábado");
    expect(formatCallTime(at(2026, 11, 3, 8, 0), NOW)).toBe("03/11/2026");
  });

  it("descreve o resultado e a duração", () => {
    expect(formatCallDuration(45)).toBe("45 s");
    expect(formatCallDuration(180)).toBe("3 min");
    expect(formatCallDuration(185)).toBe("3 min 5 s");
    expect(formatCallDuration(3720)).toBe("1 h 2 min");
    expect(outcomeText({ direction: "outgoing", outcome: "answered", durationSecs: 312 })).toBe("5 min 12 s");
    expect(outcomeText({ direction: "outgoing", outcome: "unanswered", durationSecs: null })).toBe("Não atendida");
    expect(outcomeText({ direction: "incoming", outcome: "missed", durationSecs: null })).toBe("Perdida");
    expect(outcomeText({ direction: "incoming", outcome: "declined", durationSecs: null })).toBe("Recusada");
    expect(outcomeText({ direction: "incoming", outcome: "elsewhere", durationSecs: null })).toBe("Atendida em outro aparelho");
  });
});

describe("agrupamento", () => {
  it("junta ligações seguidas do mesmo contato, tipo e categoria no mesmo dia", () => {
    const a = entry({ id: "a", outcome: "missed", timestamp: at(2026, 11, 18, 20, 0) });
    const b = entry({ id: "b", outcome: "declined", timestamp: at(2026, 11, 18, 19, 58) });
    const c = entry({ id: "c", outcome: "missed", timestamp: at(2026, 11, 18, 19, 50), count: 2 });
    const g = groupCalls([c, a, b]);
    expect(g).toHaveLength(1);
    expect(g[0]!.id).toBe("a");
    expect(g[0]!.kind).toBe("missed");
    expect(g[0]!.count).toBe(4);
    expect(g[0]!.items.map((i) => i.id)).toEqual(["a", "b", "c"]);
  });

  it("separa por contato no meio, por categoria, por vídeo e por dia", () => {
    const other = "551100000002@s.whatsapp.net";
    const list = [
      entry({ id: "1", timestamp: at(2026, 11, 18, 20, 0), outcome: "missed" }),
      entry({ id: "2", timestamp: at(2026, 11, 18, 19, 0), outcome: "missed", peer: other, peerName: "Outro" }),
      entry({ id: "3", timestamp: at(2026, 11, 18, 18, 0), outcome: "missed" }),
      entry({ id: "4", timestamp: at(2026, 11, 18, 17, 0), outcome: "answered" }),
      entry({ id: "5", timestamp: at(2026, 11, 18, 16, 0), outcome: "answered", video: true }),
      entry({ id: "6", timestamp: at(2026, 11, 17, 23, 0), outcome: "answered", video: true }),
      entry({ id: "7", timestamp: at(2026, 11, 17, 22, 0), outcome: "answered", video: true, direction: "outgoing" }),
    ];
    const g = groupCalls(list);
    expect(g.map((x) => x.items.map((i) => i.id).join("+"))).toEqual(["1", "2", "3", "4", "5", "6", "7"]);
    expect(g.map((x) => x.count)).toEqual([1, 1, 1, 1, 1, 1, 1]);
  });

  it("usa a foto de qualquer item do grupo e mantém o count do backend", () => {
    const g = groupCalls([
      entry({ id: "x", timestamp: at(2026, 11, 18, 10, 0), avatarUrl: null, count: 3 }),
      entry({ id: "y", timestamp: at(2026, 11, 18, 9, 0), avatarUrl: "data:foto" }),
    ]);
    expect(g).toHaveLength(1);
    expect(g[0]!.count).toBe(4);
    expect(g[0]!.avatarUrl).toBe("data:foto");
  });
});

describe("cronômetro", () => {
  afterEach(() => vi.useRealTimers());

  it("formata mm:ss e h:mm:ss", () => {
    const start = 1_000_000;
    expect(formatElapsed(start, start * 1000)).toBe("00:00");
    expect(formatElapsed(start, (start + 7) * 1000 + 999)).toBe("00:07");
    expect(formatElapsed(start, (start + 12 * 60 + 45) * 1000)).toBe("12:45");
    expect(formatElapsed(start, (start + 3723) * 1000)).toBe("1:02:03");
    expect(formatElapsed(start, (start - 5) * 1000)).toBe("00:00");
  });

  it("avança com o relógio falso e para ao desligar", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 10, 18, 21, 0, 0, 100));
    const startedAt = Math.floor(Date.now() / 1000) - 58;
    const seen: string[] = [];
    const stop = createTicker(startedAt, (t) => seen.push(t));
    expect(seen).toEqual(["00:58"]);
    vi.advanceTimersByTime(1000);
    expect(seen).toEqual(["00:58", "00:59"]);
    vi.advanceTimersByTime(1000);
    expect(seen.at(-1)).toBe("01:00");
    vi.advanceTimersByTime(250); // sem segundo novo, sem chamada repetida
    expect(seen).toHaveLength(3);
    stop();
    vi.advanceTimersByTime(5000);
    expect(seen).toHaveLength(3);
  });

  it("texto de estado da janela", () => {
    const base = { direction: "outgoing" as const, endReason: null };
    expect(callStatusText({ ...base, state: "calling" }, null)).toBe("Chamando…");
    expect(callStatusText({ ...base, state: "connecting" }, null)).toBe("Conectando…");
    expect(callStatusText({ ...base, state: "active" }, "03:21")).toBe("03:21");
    expect(callStatusText({ ...base, state: "ended", endReason: "Recusada" }, null)).toBe("Recusada");
    expect(callStatusText({ ...base, state: "ended" }, null)).toBe("Ligação encerrada");
  });
});

describe("menu de dispositivos", () => {
  const outs = [
    { id: "a", name: "Alto-falantes", isDefault: true },
    { id: "b", name: "Headset", isDefault: false },
  ];
  it("marca o padrão do Windows quando não há escolha (ou ela sumiu)", () => {
    for (const cur of [null, "desconectado"]) {
      const c = deviceChoices(outs, cur);
      expect(c.map((x) => [x.id, x.checked])).toEqual([[null, true], ["a", false], ["b", false]]);
      expect(c[0]!.label).toBe("Padrão do Windows");
      expect(c[1]!.note).toBe("padrão");
    }
  });
  it("marca o dispositivo escolhido", () => {
    expect(deviceChoices(outs, "b").map((x) => x.checked)).toEqual([false, false, true]);
    expect(deviceChoices([], null)).toEqual([{ id: null, label: "Padrão do Windows", note: undefined, checked: true }]);
  });
});
