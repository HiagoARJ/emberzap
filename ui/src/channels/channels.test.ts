import { describe, expect, it, vi } from "vitest";
import type { ChannelInfo, Chat } from "@/lib/types";
import { createMockChannels } from "./mock-channels";

describe("simulador de canais", () => {
  it("segue, deixa de seguir e reflete na lista de conversas", async () => {
    const emit = vi.fn();
    const m = createMockChannels(emit);
    const base = await m.__merge_chats({ chats: [] });
    expect(base.every((c) => c.kind === "newsletter")).toBe(true);
    const recs = (await m.recommended_channels!({})) as ChannelInfo[];
    expect(recs.length).toBeGreaterThanOrEqual(5);
    expect(recs.every((r) => r.role === "guest")).toBe(true);

    const pick = recs[0]!;
    await m.follow_channel!({ jid: pick.jid });
    expect(emit).toHaveBeenCalledWith({ type: "chatsChanged" });
    const after = await m.__merge_chats({ chats: [] });
    expect(after.some((c) => c.jid === pick.jid)).toBe(true);
    const recs2 = (await m.recommended_channels!({})) as ChannelInfo[];
    expect(recs2.some((r) => r.jid === pick.jid)).toBe(false);

    const shell = { jid: pick.jid, kind: "newsletter" } as Chat;
    await m.unfollow_channel!({ jid: pick.jid });
    expect((await m.__merge_chats({ chats: [shell] })).some((c) => c.jid === pick.jid)).toBe(false);
  });

  it("busca, rejeição da busca e link", async () => {
    const m = createMockChannels(() => undefined);
    const found = (await m.search_channels!({ query: "astro" })) as ChannelInfo[];
    expect(found.map((f) => f.name)).toContain("Astronomia Hoje");
    await expect(m.search_channels!({ query: "erro" })).rejects.toThrow(/não permitiu/);
    const info = found[0]!;
    const byLink = (await m.channel_from_link!({ link: `https://whatsapp.com/channel/${info.inviteCode}` })) as ChannelInfo;
    expect(byLink.jid).toBe(info.jid);
    await expect(m.channel_from_link!({ link: "https://exemplo.com" })).rejects.toThrow();
  });

  it("cria canal como dono", async () => {
    const m = createMockChannels(() => undefined);
    const info = (await m.create_channel!({ name: "Meu canal", description: null, picturePath: null })) as ChannelInfo;
    expect(info.role).toBe("owner");
    expect((await m.__merge_chats({ chats: [] })).some((c) => c.jid === info.jid)).toBe(true);
    await expect(m.create_channel!({ name: " " })).rejects.toThrow();
  });
});

describe("prévia da linha do canal", async () => {
  const { previewParts } = await import("./ChannelsPanel");
  const last = (kind: string, text: string | null, durationSecs: number | null = null) =>
    ({ lastPreview: "x", lastMessage: { fromMe: false, senderName: "", senderSaved: true, status: "read", kind, text, durationSecs } }) as unknown as Chat;

  it("mídia ganha ícone vetorial e rótulo; texto fica sem ícone", () => {
    expect(previewParts(last("image", null)).text).toBe("Foto");
    expect(previewParts(last("image", null)).icon).not.toBeNull();
    expect(previewParts(last("voice", null, 14)).text).toBe("0:14");
    expect(previewParts(last("video", "Timelapse")).text).toBe("Timelapse");
    expect(previewParts(last("text", "Oi")).icon).toBeNull();
    expect(previewParts({ lastPreview: "antigo", lastMessage: null }).text).toBe("antigo");
  });
});
