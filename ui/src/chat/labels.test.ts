import { describe, expect, it } from "vitest";
import { formatChatTime, formatDayLabel } from "@/lib/format";
import { activityLabel, dayLabel, duration, fileSize, groupReactions, phoneFromJid, presenceLabel, senderColorIndex } from "./labels";
import type { Reaction } from "@/lib/types";

const d = (y: number, m: number, day: number, h = 12, min = 0) => new Date(y, m - 1, day, h, min);
const ts = (date: Date) => Math.floor(date.getTime() / 1000);

describe("dayLabel", () => {
  const today = d(2026, 11, 18);
  it("hoje, ontem, dia da semana e data", () => {
    expect(dayLabel(d(2026, 11, 18, 0, 1), today)).toBe("Hoje");
    expect(dayLabel(d(2026, 11, 17, 23, 59), today)).toBe("Ontem");
    expect(dayLabel(d(2026, 11, 16), today)).toBe("Segunda-feira");
    expect(dayLabel(d(2026, 11, 14), today)).toBe("Sábado");
    expect(dayLabel(d(2026, 11, 12), today)).toBe("Quinta-feira");
    expect(dayLabel(d(2026, 11, 11), today)).toBe("11 de novembro");
    expect(dayLabel(d(2026, 11, 3), today)).toBe("3 de novembro");
    expect(dayLabel(d(2025, 3, 9), today)).toBe("9 de março de 2025");
    expect(dayLabel(d(2026, 12, 1), today)).toBe("1 de dezembro");
  });
});

describe("dia da semana igual na lista e no separador", () => {
  const today = d(2026, 11, 18, 15, 30);
  it("mesmo rótulo, com maiúscula, para os últimos 6 dias", () => {
    for (let ago = 2; ago <= 6; ago++) {
      const day = d(2026, 11, 18 - ago, 9, 0);
      const chat = formatChatTime(ts(day), today);
      expect(dayLabel(day, today)).toBe(chat);
      expect(formatDayLabel(ts(day), today)).toBe(chat);
      expect(chat[0]).toBe(chat[0]!.toUpperCase());
    }
    expect(dayLabel(d(2026, 11, 16), today)).toBe("Segunda-feira");
  });
});

describe("presenceLabel", () => {
  const now = d(2026, 11, 18, 15, 0);
  it("online e visto por último", () => {
    expect(presenceLabel(true, null, now)).toBe("online");
    expect(presenceLabel(false, null, now)).toBeNull();
    expect(presenceLabel(false, ts(d(2026, 11, 18, 9, 5)), now)).toBe("visto por último hoje às 09:05");
    expect(presenceLabel(false, ts(d(2026, 11, 17, 22, 5)), now)).toBe("visto por último ontem às 22:05");
    expect(presenceLabel(false, ts(d(2026, 11, 2, 8, 5)), now)).toBe("visto por último em 02/11/2026 às 08:05");
  });
});

describe("tamanhos e durações", () => {
  it("fileSize", () => {
    expect(fileSize(12)).toBe("12 B");
    expect(fileSize(2048)).toBe("2 KB");
    expect(fileSize(1_572_864)).toBe("1,5 MB");
    expect(fileSize(150 * 1024 * 1024)).toBe("150 MB");
    expect(fileSize(3 * 1024 * 1024 * 1024)).toBe("3,0 GB");
  });
  it("duration", () => {
    expect(duration(7)).toBe("0:07");
    expect(duration(750)).toBe("12:30");
    expect(duration(3723)).toBe("1:02:03");
    expect(duration(-3)).toBe("0:00");
  });
});

describe("groupReactions", () => {
  const r = (sender: string, emoji: string, t: number): Reaction => ({ sender, senderName: sender.toUpperCase(), emoji, ts: t });
  it("agrupa, ordena por contagem e ignora reação removida", () => {
    const groups = groupReactions([r("a", "❤️", 1), r("b", "👍", 2), r("c", "👍", 3), r("d", "", 4), r("e", "😂", 5)]);
    expect(groups.map((g) => [g.emoji, g.senders.map((s) => s.jid)])).toEqual([
      ["👍", ["b", "c"]],
      ["❤️", ["a"]],
      ["😂", ["e"]],
    ]);
    expect(groups[0]!.senders[0]!.name).toBe("B");
  });
  it("ordem de chegada pelo horário, não pela lista", () => {
    const groups = groupReactions([r("b", "😮", 9), r("a", "🙏", 2)]);
    expect(groups.map((g) => g.emoji)).toEqual(["🙏", "😮"]);
  });
});

describe("senderColorIndex", () => {
  it("é estável e espalha", () => {
    const a = senderColorIndex("5511999999999@s.whatsapp.net");
    expect(senderColorIndex("5511999999999@s.whatsapp.net")).toBe(a);
    const distinct = new Set(Array.from({ length: 40 }, (_, i) => senderColorIndex(`55119${String(i).padStart(8, "0")}@s.whatsapp.net`)));
    expect(distinct.size).toBeGreaterThan(4);
    for (const i of distinct) expect(i).toBeGreaterThanOrEqual(0);
  });
});

describe("phoneFromJid", () => {
  it("formata números brasileiros", () => {
    expect(phoneFromJid("5511987654321@s.whatsapp.net")).toBe("+55 11 98765-4321");
    expect(phoneFromJid("351912345678@s.whatsapp.net")).toBe("+351912345678");
  });
});

describe("activityLabel", () => {
  const names: Record<string, string> = { "a@s": "Ana", "b@s": "Bruno", "c@s": "Carla" };
  const nameOf = (j: string) => names[j] ?? j;
  it("conversa direta", () => {
    expect(activityLabel("direct", [{ jid: "a@s", activity: "typing" }], nameOf)).toBe("digitando…");
    expect(activityLabel("direct", [{ jid: "a@s", activity: "recording" }], nameOf)).toBe("gravando áudio…");
    expect(activityLabel("direct", [{ jid: "a@s", activity: "idle" }], nameOf)).toBeNull();
  });
  it("grupo", () => {
    expect(activityLabel("group", [{ jid: "b@s", activity: "typing" }], nameOf)).toBe("Bruno está digitando…");
    expect(
      activityLabel(
        "group",
        [
          { jid: "c@s", activity: "typing" },
          { jid: "a@s", activity: "recording" },
          { jid: "b@s", activity: "typing" },
        ],
        nameOf,
      ),
    ).toBe("Ana e mais 2 estão gravando áudio…");
  });
});
