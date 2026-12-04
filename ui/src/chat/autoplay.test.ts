import { describe, expect, it } from "vitest";
import type { Media, MediaKind, Message } from "@/lib/types";
import { nextVoiceAfter, playbackEnded } from "./autoplay";

const media = (kind: MediaKind, localPath: string | null): Media => ({
  kind,
  mime: "audio/ogg",
  fileName: null,
  size: null,
  caption: null,
  durationSecs: 10,
  width: null,
  height: null,
  thumbnail: null,
  localPath,
  localUrl: null,
  waveform: null,
});

let n = 0;
const msg = (content: Message["content"]): Message => ({
  key: { chat: "c@s.whatsapp.net", id: `m${++n}`, fromMe: false },
  sender: "c@s.whatsapp.net",
  senderName: "Ana",
  timestamp: n,
  content,
  status: "delivered",
  quoted: null,
  reactions: [],
  edited: false,
  starred: false,
  forwarded: "no",
});
const voice = (path: string | null) => msg({ type: "media", media: media("voice", path) });

describe("áudios em sequência", () => {
  it("o próximo é a mensagem seguinte, se também for de voz", () => {
    const a = voice("a.ogg");
    const b = voice(null);
    const t = msg({ type: "text", text: "oi" });
    const c = voice("c.ogg");
    const list = [a, b, t, c];
    expect(nextVoiceAfter(list, "a.ogg")).toBe(b);
    // Um texto no meio interrompe a fila; o último não tem próximo.
    expect(nextVoiceAfter([b, t, c], "x")).toBeNull();
    expect(nextVoiceAfter(list, "c.ogg")).toBeNull();
    // Áudio comum (música) não puxa a fila.
    const song = msg({ type: "media", media: media("audio", "s.mp3") });
    expect(nextVoiceAfter([song, voice("v.ogg")], "s.mp3")).toBeNull();
  });

  it("só conta como fim quando parou sozinho no final", () => {
    const st = (playing: boolean, positionMs: number, path = "a.ogg") => ({ path, playing, positionMs, durationMs: 10_000, speed: 1 });
    expect(playbackEnded(st(true, 9_900), st(false, 10_000))).toBe(true);
    expect(playbackEnded(st(true, 4_000), st(false, 4_000))).toBe(false); // pausa
    expect(playbackEnded(st(false, 10_000), st(false, 10_000))).toBe(false); // já tinha acabado
    expect(playbackEnded(st(true, 9_900), st(false, 0, "b.ogg"))).toBe(false); // trocou de áudio
    expect(playbackEnded(null, st(false, 10_000))).toBe(false);
    // O player de verdade: no fim a posição volta a zero e vem `ended`.
    expect(playbackEnded(st(true, 9_900), { ...st(false, 0), ended: true })).toBe(true);
    expect(playbackEnded(st(true, 9_900), { ...st(false, 0), ended: false })).toBe(false);
  });
});
