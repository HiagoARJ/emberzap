import { describe, expect, it } from "vitest";
import type { Participant } from "@/lib/types";
import { applyMentions, matchParticipants, mentionQueryAt } from "./mentions";

const people: Participant[] = [
  { jid: "5511988880001@s.whatsapp.net", name: "Tiago Moreira", pushName: "Tiago M.", saved: true },
  { jid: "5511988880002@s.whatsapp.net", name: "Ana Souza", pushName: null, saved: true },
  { jid: "5511988880003@s.whatsapp.net", name: "Thiago", pushName: null, saved: false },
  { jid: "5511988880004@s.whatsapp.net", name: "João Tiago Lima", pushName: null, saved: true },
];

describe("menções", () => {
  it("abre no @ do começo ou depois de espaço, não em e-mail", () => {
    expect(mentionQueryAt("@tiag", 5)).toEqual({ start: 0, query: "tiag" });
    expect(mentionQueryAt("oi @ana s", 9)).toEqual({ start: 3, query: "ana s" });
    expect(mentionQueryAt("ana@empresa", 11)).toBeNull();
    expect(mentionQueryAt("oi @\nana", 8)).toBeNull();
    expect(mentionQueryAt("oi @ ana", 8)).toBeNull();
  });

  it("acha pelo começo de qualquer palavra, sem acento, e pelo número", () => {
    expect(matchParticipants(people, "tiag").map((p) => p.name)).toEqual(["Tiago Moreira", "João Tiago Lima"]);
    expect(matchParticipants(people, "joao").map((p) => p.name)).toEqual(["João Tiago Lima"]);
    expect(matchParticipants(people, "0003").map((p) => p.name)).toEqual(["Thiago"]);
    expect(matchParticipants(people, "")).toHaveLength(4);
  });

  it("troca @Nome pelo número, nomes longos primeiro", () => {
    const chosen = new Map([
      ["Ana", "5511900000001@s.whatsapp.net"],
      ["Ana Souza", "5511988880002@s.whatsapp.net"],
    ]);
    expect(applyMentions("@Ana Souza e @Ana, olhem", chosen)).toBe("@5511988880002 e @5511900000001, olhem");
  });
});
