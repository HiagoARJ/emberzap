import { describe, expect, it } from "vitest";
import type { Message, MessageContent } from "@/lib/types";
import { mergeLatest, mergeOlder } from "./merge";
import { buildRows, findAlbums, rowIndexOf } from "./rows";

function msg(id: string, sender: string, fromMe: boolean, day: number, content: MessageContent = { type: "text", text: id }, minute = 0): Message {
  return {
    key: { chat: "g@g.us", id, fromMe },
    sender,
    senderName: sender,
    timestamp: Math.floor(new Date(2026, 10, day, 12, minute).getTime() / 1000),
    content,
    status: "sent",
    quoted: null,
    reactions: [],
    edited: false,
    starred: false,
    forwarded: "no",
  };
}

describe("buildRows", () => {
  it("separa dias e sequências", () => {
    const today = new Date(2026, 10, 18);
    const messages = [
      msg("1", "a", false, 17),
      msg("2", "a", false, 17),
      msg("3", "b", false, 17),
      msg("4", "me", true, 18),
      msg("5", "me", true, 18),
      msg("6", "x", false, 18, { type: "system", text: "Ana entrou" }),
      msg("7", "me", true, 18),
    ];
    const rows = buildRows(messages, today).map((r) => (r.type === "day" ? `[${r.label}]` : `${r.key}${r.firstOfRun ? "^" : ""}${r.lastOfRun ? "$" : ""}`));
    expect(rows).toEqual(["[Ontem]", "1^", "2$", "3^$", "[Hoje]", "4^", "5$", "6^$", "7^$"]);
  });

  const photo = (id: string, sender: string, fromMe: boolean, minute: number, kind: "image" | "video" | "sticker" = "image"): Message =>
    msg(
      id,
      sender,
      fromMe,
      18,
      { type: "media", media: { kind, mime: "image/jpeg", fileName: null, size: 1, caption: null, durationSecs: null, width: 10, height: 10, thumbnail: null, localPath: null, localUrl: null, waveform: null } },
      minute,
    );

  it("agrupa fotos/vídeos seguidos do mesmo remetente em álbum", () => {
    const today = new Date(2026, 10, 18);
    const messages = [
      msg("t", "a", false, 18, undefined, 0),
      photo("p1", "a", false, 1),
      photo("p2", "a", false, 2, "video"),
      photo("p3", "a", false, 3),
      photo("p4", "a", false, 4),
      photo("p5", "a", false, 5),
      photo("q1", "b", false, 5),
      photo("q2", "b", false, 9),
      photo("s1", "b", false, 9, "sticker"),
      photo("m1", "me", true, 10),
      photo("m2", "me", true, 11),
    ];
    const rows = buildRows(messages, today).filter((r) => r.type === "msg");
    const view = rows.map((r) => (r.type === "msg" ? `${r.key}${r.album ? `[${r.album.length}]→${messages[r.index]!.key.id}` : ""}` : ""));
    // q1/q2 têm 4 min de distância: não é álbum. Figurinha nunca entra.
    expect(view).toEqual(["t", "p1[5]→p5", "q1", "q2", "s1", "m1[2]→m2"]);
    expect(rowIndexOf(buildRows(messages, today), messages, "p4")).toBe(buildRows(messages, today).findIndex((r) => r.key === "p1"));
  });

  it("mensagem no meio ou citação quebram o álbum", () => {
    const quoted = { ...photo("c", "a", false, 3), quoted: { id: "x", sender: "a", senderName: "a", preview: "x" } };
    const messages = [photo("a1", "a", false, 1), photo("a2", "a", false, 1), msg("txt", "a", false, 18, undefined, 2), photo("a3", "a", false, 2), quoted];
    const albums = findAlbums(messages);
    expect([...albums.entries()]).toEqual([[0, [0, 1]]]);
  });

  it("chaves de dia estáveis ao paginar", () => {
    const today = new Date(2026, 10, 18);
    const a = buildRows([msg("2", "a", false, 17)], today);
    const b = buildRows([msg("1", "a", false, 17), msg("2", "a", false, 17)], today);
    expect(a[0]!.key).toBe(b[0]!.key);
  });
});

describe("mergeLatest", () => {
  const base = [msg("1", "a", false, 17, undefined, 1), msg("2", "a", false, 17, undefined, 2), msg("3", "me", true, 17, undefined, 3)];

  it("sem nada carregado, usa a página", () => {
    const r = mergeLatest([], base);
    expect(r.messages).toEqual(base);
    expect(r.incoming).toBe(0);
  });

  it("mantém o histórico antigo, acrescenta as novas e preserva referências", () => {
    const latest = [structuredClone(base[1]!), structuredClone(base[2]!), msg("4", "a", false, 17, undefined, 4), msg("5", "me", true, 17, undefined, 5)];
    const r = mergeLatest(base, latest);
    expect(r.messages.map((m) => m.key.id)).toEqual(["1", "2", "3", "4", "5"]);
    expect(r.messages[0]).toBe(base[0]);
    expect(r.messages[1]).toBe(base[1]);
    expect(r.incoming).toBe(1);
    expect(r.ours).toBe(true);
    expect(r.gap).toBe(false);
  });

  it("página maior que o carregado não conta as antigas como novas", () => {
    const older = [msg("a", "x", false, 16, undefined, 1), msg("b", "x", false, 16, undefined, 2)];
    const latest = [...older, ...structuredClone(base), msg("4", "a", false, 17, undefined, 4)];
    const r = mergeLatest(base, latest);
    expect(r.messages.map((m) => m.key.id)).toEqual(["a", "b", "1", "2", "3", "4"]);
    expect(r.incoming).toBe(1);
    expect(r.ours).toBe(false);
  });

  it("troca só a mensagem que mudou", () => {
    const changed = { ...structuredClone(base[2]!), status: "read" as const };
    const r = mergeLatest(base, [structuredClone(base[0]!), structuredClone(base[1]!), changed]);
    expect(r.messages[0]).toBe(base[0]);
    expect(r.messages[2]).not.toBe(base[2]);
    expect(r.messages[2]!.status).toBe("read");
  });

  it("nada mudou: devolve o mesmo array", () => {
    const r = mergeLatest(base, structuredClone(base));
    expect(r.messages).toBe(base);
  });

  it("chegou mais de uma página: descarta e marca lacuna", () => {
    const r = mergeLatest(base, [msg("9", "a", false, 18), msg("10", "a", false, 18, undefined, 1)]);
    expect(r.messages.map((m) => m.key.id)).toEqual(["9", "10"]);
    expect(r.gap).toBe(true);
    expect(r.incoming).toBe(2);
  });

  it("página invertida é endireitada", () => {
    const r = mergeLatest([], [...base].reverse());
    expect(r.messages.map((m) => m.key.id)).toEqual(["1", "2", "3"]);
  });
});

describe("mergeOlder", () => {
  it("antepõe sem duplicar", () => {
    const current = [msg("3", "a", false, 17, undefined, 3)];
    const older = [msg("1", "a", false, 17, undefined, 1), msg("2", "a", false, 17, undefined, 2), msg("3", "a", false, 17, undefined, 3)];
    expect(mergeOlder(older, current).map((m) => m.key.id)).toEqual(["1", "2", "3"]);
  });
});
