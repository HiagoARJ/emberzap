import { describe, expect, it } from "vitest";
import type { Media, Message } from "@/lib/types";
import { previewOf, summaryFromPreview, summaryOf } from "./messages";

const media = (over: Partial<Media>): Media => ({
  kind: "image",
  mime: "image/jpeg",
  fileName: null,
  size: null,
  caption: null,
  durationSecs: null,
  width: null,
  height: null,
  thumbnail: null,
  localPath: null,
  localUrl: null,
  waveform: null,
  ...over,
});

const msg = (content: Message["content"]): Message => ({
  key: { chat: "a@s.whatsapp.net", id: "1", fromMe: false },
  sender: "a@s.whatsapp.net",
  senderName: "Ana",
  timestamp: 0,
  content,
  status: "read",
  quoted: null,
  reactions: [],
  edited: false,
  starred: false,
  forwarded: "no",
});

const EMOJI = /\p{Extended_Pictographic}/u;

describe("resumo de mensagem sem emoji de tipo", () => {
  it("lê as prévias do backend (núcleo) como ícone + texto", () => {
    expect(summaryFromPreview("📷 Foto")).toEqual({ kind: "image", text: "Foto" });
    expect(summaryFromPreview("📷 Foto: antes")).toEqual({ kind: "image", text: "antes" });
    expect(summaryFromPreview("🎤 Mensagem de voz")).toEqual({ kind: "voice", text: "Mensagem de voz" });
    expect(summaryFromPreview("📄 contrato.pdf")).toEqual({ kind: "document", text: "contrato.pdf" });
    expect(summaryFromPreview("📍 Localização")).toEqual({ kind: "location", text: "Localização" });
    expect(summaryFromPreview("👤 Marcos")).toEqual({ kind: "contactCard", text: "Marcos" });
    expect(summaryFromPreview("Figurinha")).toEqual({ kind: "sticker", text: "Figurinha" });
    expect(summaryFromPreview("GIF")).toEqual({ kind: "gif", text: "GIF" });
  });

  it("texto comum continua texto, mesmo começando parecido", () => {
    expect(summaryFromPreview("GIFs são ótimos")).toEqual({ kind: "text", text: "GIFs são ótimos" });
    expect(summaryFromPreview("Bom dia ☀️")).toEqual({ kind: "text", text: "Bom dia ☀️" });
  });

  it("resume mídia como o WhatsApp: voz pela duração, documento pelo nome", () => {
    expect(summaryOf(msg({ type: "media", media: media({ kind: "voice", durationSecs: 14 }) }))).toEqual({ kind: "voice", text: "0:14" });
    expect(summaryOf(msg({ type: "media", media: media({ kind: "document", fileName: "a.pdf" }) }))).toEqual({ kind: "document", text: "a.pdf" });
    expect(summaryOf(msg({ type: "media", media: media({ caption: "praia" }) }))).toEqual({ kind: "image", text: "praia" });
    expect(summaryOf(msg({ type: "location", latitude: 0, longitude: 0, name: null }))).toEqual({ kind: "location", text: "Localização" });
  });

  it("a prévia em texto puro não leva emoji de tipo", () => {
    const all: Message["content"][] = [
      { type: "media", media: media({}) },
      { type: "media", media: media({ kind: "voice", durationSecs: 9 }) },
      { type: "media", media: media({ kind: "sticker" }) },
      { type: "location", latitude: 1, longitude: 2, name: "Parque" },
      { type: "contactCard", displayName: "Marcos", vcard: "" },
    ];
    for (const c of all) expect(previewOf(msg(c))).not.toMatch(EMOJI);
    expect(previewOf(msg({ type: "media", media: media({ kind: "voice", durationSecs: 9 }) }))).toBe("Mensagem de voz (0:09)");
  });
});
