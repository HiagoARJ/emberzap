import { describe, expect, it } from "vitest";
import type { Chat, ImportedFile, Message, Settings } from "./types";
import { mockInvoke } from "./mock";

async function chatsWhenSynced(): Promise<Chat[]> {
  for (let i = 0; i < 100; i++) {
    const chats = await mockInvoke<Chat[]>("list_chats");
    const conn = await mockInvoke<{ state: string }>("get_connection");
    if (conn.state === "online" && chats.length) return chats;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error("o mock não sincronizou");
}

describe("backend simulado", () => {
  it("cada conversa tem a própria prévia, igual à última mensagem dela", async () => {
    const chats = await chatsWhenSynced();
    const previews = chats.map((c) => c.lastPreview);
    expect(new Set(previews).size).toBe(previews.length);
    expect(previews).not.toContain("Na verdade 10h50, pode ser?");
    for (const c of chats.slice(0, 6)) {
      const msgs = await mockInvoke<Message[]>("list_messages", { chat: c.jid, before: null, limit: 5 });
      expect(msgs[msgs.length - 1]!.timestamp).toBe(c.lastTs);
    }
  }, 15_000);

  it("configurações com os campos novos e importação de imagem", async () => {
    const s = await mockInvoke<Settings>("get_settings");
    expect(s.chatBackgroundDark.kind).toBe("default");
    expect(s.chatBackgroundOverrides).toEqual({});
    expect(s.appIcon).toBe("default");

    const tmp = await mockInvoke<string>("save_temp", { fileName: "fundo.png", bytesBase64: "iVBORw0KGgo=" });
    const file = await mockInvoke<ImportedFile>("import_background", { sourcePath: tmp });
    expect(file.url).toBe("data:image/png;base64,iVBORw0KGgo=");
    expect(file.path).toContain("\\backgrounds\\");

    const bg = { ...s.chatBackgroundDark, kind: "image" as const, imagePath: file.path, imageUrl: null };
    await mockInvoke("set_settings", { settings: { ...s, chatBackgroundDark: bg } });
    const back = await mockInvoke<Settings>("get_settings");
    expect(back.chatBackgroundDark.imageUrl).toBe(file.url);

    const icon = await mockInvoke<ImportedFile>("import_app_icon", { sourcePath: tmp });
    expect(icon.path.endsWith("\\icon\\custom.png")).toBe(true);
    await expect(mockInvoke("import_background", { sourcePath: "C:\nao\existe.png" })).rejects.toThrow();
  });
});

describe("backend simulado: ações da lista e telas novas", () => {
  it("lastMessage coerente com a última mensagem e tipos variados", async () => {
    const chats = await chatsWhenSynced();
    const kinds = new Set(chats.map((c) => c.lastMessage?.kind));
    for (const k of ["text", "image", "video", "voice", "sticker", "document", "revoked", "contactCard", "location", "gif"]) expect(kinds).toContain(k);
    expect(chats.some((c) => c.disappearingSecs != null)).toBe(true);
    expect(chats.some((c) => c.lastMessage && !c.lastMessage.senderSaved)).toBe(true);
    for (const c of chats.filter((x) => x.lastMessage && x.kind !== "newsletter").slice(0, 8)) {
      const msgs = await mockInvoke<Message[]>("list_messages", { chat: c.jid, before: null, limit: 1 });
      expect(c.lastMessage!.fromMe).toBe(msgs[0]!.key.fromMe);
    }
  }, 15_000);

  it("arquivar, silenciar, fixar (máx. 3), não lida, limpar e apagar", async () => {
    const chats = await chatsWhenSynced();
    const target = chats.find((c) => !c.pinned && !c.archived && c.unread === 0 && c.kind === "direct")!;
    const get = async () => (await mockInvoke<Chat[]>("list_chats")).find((c) => c.jid === target.jid);

    await mockInvoke("set_archived", { chat: target.jid, archived: true });
    expect((await get())!.archived).toBe(true);
    await mockInvoke("set_archived", { chat: target.jid, archived: false });

    await mockInvoke("set_muted", { chat: target.jid, untilSecs: Number.MAX_SAFE_INTEGER });
    expect((await get())!.mutedUntil).toBe(Number.MAX_SAFE_INTEGER);
    await mockInvoke("set_muted", { chat: target.jid, untilSecs: null });
    expect((await get())!.mutedUntil).toBeNull();

    await mockInvoke("mark_unread", { chat: target.jid });
    expect((await get())!.unread).toBe(1);

    const pinned = chats.filter((c) => c.pinned && !c.archived).length;
    const others = chats.filter((c) => !c.pinned && !c.archived && c.jid !== target.jid).slice(0, 3 - pinned);
    for (const c of others) await mockInvoke("set_pinned", { chat: c.jid, pinned: true });
    await expect(mockInvoke("set_pinned", { chat: target.jid, pinned: true })).rejects.toThrow(/3/);

    await mockInvoke("clear_chat", { chat: target.jid });
    expect((await get())!.lastMessage).toBeNull();
    await mockInvoke("delete_chat", { chat: target.jid });
    expect(await get()).toBeUndefined();
  }, 15_000);

  it("perfil, privacidade, bloqueados e áudio", async () => {
    await mockInvoke("set_push_name", { name: "Novo Nome" });
    expect((await mockInvoke<{ pushName: string }>("get_profile")).pushName).toBe("Novo Nome");
    await mockInvoke("set_privacy", { key: "lastSeen", value: "none" });
    expect((await mockInvoke<{ lastSeen: string }>("get_privacy")).lastSeen).toBe("none");
    await mockInvoke("set_default_disappearing", { secs: 86400 });
    expect((await mockInvoke<{ defaultDisappearingSecs: number }>("get_privacy")).defaultDisappearingSecs).toBe(86400);
    const before = (await mockInvoke<unknown[]>("get_blocklist")).length;
    await mockInvoke("block", { jid: "5511900000123@s.whatsapp.net" });
    expect(await mockInvoke<unknown[]>("get_blocklist")).toHaveLength(before + 1);
    await mockInvoke("unblock", { jid: "5511900000123@s.whatsapp.net" });
    expect(await mockInvoke<unknown[]>("get_blocklist")).toHaveLength(before);
    const dev = await mockInvoke<{ inputs: unknown[]; outputs: unknown[] }>("list_audio_devices");
    expect(dev.inputs.length).toBeGreaterThan(0);
  });
});

describe("backend simulado: listas de conversas", () => {
  it("cria, põe conversa, conta, renomeia e apaga", async () => {
    const chats = await chatsWhenSynced();
    const list = await mockInvoke<{ id: string; chatCount: number }>("create_chat_list", { name: "Teste", color: null });
    expect(list.chatCount).toBe(0);
    const c = chats.find((x) => x.kind === "direct")!;
    await mockInvoke("set_chat_in_list", { chat: c.jid, listId: list.id, inList: true });
    const lists = await mockInvoke<{ id: string; name: string; chatCount: number }[]>("list_chat_lists");
    expect(lists.find((l) => l.id === list.id)!.chatCount).toBe(1);
    expect((await mockInvoke<Chat[]>("list_chats")).find((x) => x.jid === c.jid)!.lists).toContain(list.id);
    await mockInvoke("rename_chat_list", { id: list.id, name: "Outro" });
    expect((await mockInvoke<{ id: string; name: string }[]>("list_chat_lists")).find((l) => l.id === list.id)!.name).toBe("Outro");
    await mockInvoke("delete_chat_list", { id: list.id });
    expect((await mockInvoke<Chat[]>("list_chats")).find((x) => x.jid === c.jid)!.lists).not.toContain(list.id);
  }, 15_000);
});
