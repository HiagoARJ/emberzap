import { describe, expect, it } from "vitest";
import type { LastMessage } from "@/lib/types";
import { describeLast, previewText } from "./Preview";

const last = (p: Partial<LastMessage>): LastMessage => ({
  fromMe: false,
  senderName: "Ana",
  senderSaved: true,
  status: "read",
  kind: "text",
  text: "oi",
  durationSecs: null,
  ...p,
});

describe("prévia da lista", () => {
  it("rótulos de mídia sem emoji", () => {
    expect(describeLast(last({ kind: "image", text: null })).label).toBe("Foto");
    expect(describeLast(last({ kind: "image", text: "praia" })).label).toBe("praia");
    expect(describeLast(last({ kind: "voice", durationSecs: 10 })).label).toBe("0:10");
    expect(describeLast(last({ kind: "sticker", text: null })).label).toBe("Figurinha");
    expect(describeLast(last({ kind: "document", text: "a.pdf" })).label).toBe("a.pdf");
    expect(describeLast(last({ kind: "revoked" }))).toMatchObject({ label: "Mensagem apagada", italic: true });
    expect(describeLast(last({ kind: "revoked", fromMe: true })).label).toBe("Você apagou esta mensagem");
  });

  it("remetente em grupo: Você, Nome ou ~Nome", () => {
    expect(previewText(last({}), "group")).toBe("Ana: oi");
    expect(previewText(last({ senderSaved: false }), "group")).toBe("~Ana: oi");
    expect(previewText(last({ fromMe: true }), "group")).toBe("Você: oi");
    expect(previewText(last({}), "direct")).toBe("oi");
  });
});
