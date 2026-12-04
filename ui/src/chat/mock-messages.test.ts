import { describe, expect, it } from "vitest";
import { directScript, groupScript, mediaScript, sampleMessages } from "@/lib/mock-messages";
import type { MediaKind, Message, MessageContent, MessageStatus } from "@/lib/types";

const now = Math.floor(new Date(2026, 10, 18, 15, 30).getTime() / 1000);
const direct = { jid: "5511987654321@s.whatsapp.net", kind: "direct" as const, displayName: "Mariana Costa" };
const group = { jid: "120363025246125486@g.us", kind: "group" as const, displayName: "Condomínio Bloco B" };

describe("mensagens simuladas", () => {
  const all: Message[] = [...directScript(direct, now), ...mediaScript(direct, now), ...groupScript(group, now)];

  it("cobrem todos os tipos, mídias e status", () => {
    const types = new Set(all.map((m) => m.content.type));
    const kinds = new Set(all.flatMap((m) => (m.content.type === "media" ? [m.content.media.kind] : [])));
    const statuses = new Set(all.filter((m) => m.key.fromMe).map((m) => m.status));
    const allTypes: MessageContent["type"][] = ["text", "media", "location", "contactCard", "revoked", "system", "unsupported"];
    const allKinds: MediaKind[] = ["image", "video", "gif", "audio", "voice", "document", "sticker"];
    const allStatuses: MessageStatus[] = ["failed", "pending", "sent", "delivered", "read", "played"];
    for (const t of allTypes) expect(types, t).toContain(t);
    for (const k of allKinds) expect(kinds, k).toContain(k);
    for (const s of allStatuses) expect(statuses, s).toContain(s);
  });

  it("a conversa direta sozinha também cobre todos os tipos de conteúdo", () => {
    const types = new Set(directScript(direct, now).map((m) => m.content.type));
    expect(types.size).toBe(7);
  });

  it("estão em ordem cronológica, sem ids repetidos e nunca no futuro", () => {
    for (const list of [sampleMessages(direct, now), sampleMessages(group, now)]) {
      const ids = new Set(list.map((m) => m.key.id));
      expect(ids.size).toBe(list.length);
      for (let i = 1; i < list.length; i++) expect(list[i]!.timestamp).toBeGreaterThanOrEqual(list[i - 1]!.timestamp);
      expect(list[list.length - 1]!.timestamp).toBeLessThanOrEqual(now);
      // Mais de uma página (60), para a paginação ter o que buscar.
      expect(list.length).toBeGreaterThan(100);
    }
  });

  it("têm citações, reações, editadas e vários remetentes no grupo", () => {
    expect(all.some((m) => m.quoted)).toBe(true);
    expect(all.some((m) => m.reactions.length > 3)).toBe(true);
    expect(all.some((m) => m.edited)).toBe(true);
    const senders = new Set(groupScript(group, now).filter((m) => !m.key.fromMe && m.content.type !== "system").map((m) => m.sender));
    expect(senders.size).toBeGreaterThanOrEqual(4);
  });

  it("aceita `now` em milissegundos", () => {
    const list = sampleMessages(direct, now * 1000);
    expect(list[list.length - 1]!.timestamp).toBeLessThanOrEqual(now);
  });
});
