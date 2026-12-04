import { describe, expect, it } from "vitest";
import type { Message } from "@/lib/types";
import { selectionText } from "./SelectionBar";

const msg = (id: string, fromMe: boolean, name: string, content: Message["content"]): Message => ({
  key: { chat: "a@s.whatsapp.net", id, fromMe },
  sender: "a@s.whatsapp.net",
  senderName: name,
  timestamp: Math.floor(new Date(2026, 10, 19, 14, 3).getTime() / 1000),
  content,
  status: "read",
  quoted: null,
  reactions: [],
  edited: false,
  starred: false,
  forwarded: "no",
});

describe("selectionText", () => {
  it("copia como o WhatsApp: [data hora] Nome: texto, uma por linha", () => {
    const text = selectionText([
      msg("1", false, "Ana", { type: "text", text: "oi" }),
      msg("2", true, "Eu", { type: "text", text: "tudo bem?" }),
      msg("3", false, "Ana", {
        type: "media",
        media: { kind: "image", mime: "image/jpeg", fileName: null, size: 1, caption: null, durationSecs: null, width: 1, height: 1, thumbnail: null, localPath: null, localUrl: null, waveform: null },
      }),
    ]);
    expect(text.split("\n")).toEqual(["[19/11/2026 14:03] Ana: oi", "[19/11/2026 14:03] Você: tudo bem?", "[19/11/2026 14:03] Ana: Foto"]);
  });
});
