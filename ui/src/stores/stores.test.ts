import { describe, expect, it } from "vitest";
import type { Chat, LaunchInfo } from "@/lib/types";
import { DEFAULT_SETTINGS } from "@/lib/types";
import {
  ACTIVITY_TTL_MS,
  applyActivity,
  archivedSummary,
  countUnread,
  filterChats,
  pinnedCount,
  pruneActivity,
  reconcileChats,
  sortChats,
} from "./chats";
import { codeDeadline } from "./connection";
import { effectiveBackdrop, withDefaults } from "./settings";
import { resolveTheme } from "./theme";

const chat = (p: Partial<Chat> & { jid: string }): Chat => ({
  kind: "direct",
  displayName: p.jid,
  lastTs: 0,
  lastPreview: null,
  unread: 0,
  archived: false,
  pinned: false,
  mutedUntil: null,
  avatarUrl: null,
  lastMessage: null,
  disappearingSecs: null,
  lists: [],
  ...p,
});

const NOW = 1_000_000;

const CHATS = [
  chat({ jid: "5511900000001@s.whatsapp.net", displayName: "João", lastTs: 100, unread: 2 }),
  chat({ jid: "5511900000002@s.whatsapp.net", displayName: "Ângela", lastTs: 300 }),
  chat({ jid: "1@g.us", kind: "group", displayName: "Família", lastTs: 50, pinned: true, unread: 5 }),
  chat({ jid: "2@g.us", kind: "group", displayName: "Condomínio", lastTs: 200, unread: 40, mutedUntil: Number.MAX_SAFE_INTEGER }),
  chat({ jid: "3@g.us", kind: "group", displayName: "Antigo", lastTs: 10, unread: 3, archived: true }),
  chat({ jid: "4@newsletter", kind: "newsletter", displayName: "Canal", lastTs: 250 }),
];

describe("lista de conversas", () => {
  it("fixadas primeiro, depois a mais recente", () => {
    expect(sortChats(CHATS).map((c) => c.displayName)).toEqual(["Família", "Ângela", "Canal", "Condomínio", "João", "Antigo"]);
  });

  it("filtros", () => {
    const base = { query: "", archived: false as const };
    // Canais ficam fora de "Tudo" (seção própria), mas a busca acha.
    expect(filterChats(CHATS, { ...base, filter: "all" })).toHaveLength(4);
    expect(filterChats(CHATS, { ...base, query: "canal", filter: "all" })).toHaveLength(1);
    expect(filterChats(CHATS, { ...base, filter: "unread" }).map((c) => c.displayName)).toEqual(["João", "Família", "Condomínio"]);
    expect(filterChats(CHATS, { ...base, filter: "groups" }).map((c) => c.displayName)).toEqual(["Família", "Condomínio"]);
    expect(filterChats(CHATS, { query: "", filter: "all", archived: true }).map((c) => c.displayName)).toEqual(["Antigo"]);
  });

  it("favoritas, canais e contatos", () => {
    const base = { query: "", archived: false as const };
    const favorites = new Set(["5511900000002@s.whatsapp.net", "3@g.us"]);
    expect(filterChats(CHATS, { ...base, filter: "favorites", favorites }).map((c) => c.displayName)).toEqual(["Ângela"]);
    expect(filterChats(CHATS, { ...base, filter: "favorites" })).toHaveLength(0);
    expect(filterChats(CHATS, { ...base, filter: "channels" }).map((c) => c.displayName)).toEqual(["Canal"]);
    expect(filterChats(CHATS, { ...base, filter: "contacts" }).map((c) => c.displayName)).toEqual(["João", "Ângela"]);
    expect(pinnedCount(CHATS)).toBe(1);
    const inList = CHATS.map((c) => (c.displayName === "João" ? { ...c, lists: ["l1"] } : c));
    expect(filterChats(inList, { ...base, filter: "list:l1" }).map((c) => c.displayName)).toEqual(["João"]);
    expect(filterChats(inList, { ...base, filter: "list:outra" })).toHaveLength(0);
  });

  it("reconcilia comparando também a última mensagem", () => {
    const last = { fromMe: true, senderName: "Você", senderSaved: true, status: "sent" as const, kind: "text" as const, text: "oi", durationSecs: null };
    const a = chat({ jid: "x@s.whatsapp.net", lastMessage: last });
    const same = reconcileChats(new Map([[a.jid, a]]), [{ ...a, lastMessage: { ...last } }]);
    expect(same[0]).toBe(a);
    const read = reconcileChats(new Map([[a.jid, a]]), [{ ...a, lastMessage: { ...last, status: "read" } }]);
    expect(read[0]).not.toBe(a);
  });

  it("busca sem acento e por número; com archived=null acha arquivadas também", () => {
    expect(filterChats(CHATS, { query: "angela", filter: "all", archived: false }).map((c) => c.displayName)).toEqual(["Ângela"]);
    expect(filterChats(CHATS, { query: "900000001", filter: "all", archived: false }).map((c) => c.displayName)).toEqual(["João"]);
    expect(filterChats(CHATS, { query: "antigo", filter: "all", archived: false })).toHaveLength(0);
    expect(filterChats(CHATS, { query: "antigo", filter: "all", archived: null })).toHaveLength(1);
  });

  it("total de não lidas ignora silenciadas e arquivadas", () => {
    expect(countUnread(CHATS, NOW)).toBe(7);
    const expired = CHATS.map((c) => (c.jid === "2@g.us" ? { ...c, mutedUntil: NOW - 1 } : c));
    expect(countUnread(expired, NOW)).toBe(47);
  });

  it("resumo das arquivadas", () => {
    expect(archivedSummary(CHATS)).toEqual({ count: 1, unreadChats: 1 });
  });

  it("reconcilia mantendo a identidade do que não mudou", () => {
    const prev = new Map(CHATS.map((c) => [c.jid, c]));
    const next = CHATS.map((c) => ({ ...c }));
    next[1] = { ...next[1]!, unread: 9 };
    const out = reconcileChats(prev, next);
    expect(out[0]).toBe(CHATS[0]);
    expect(out[1]).not.toBe(CHATS[1]);
    expect(out[1]!.unread).toBe(9);
  });
});

describe("atividade", () => {
  const ev = (activity: "typing" | "recording" | "idle", participant = "p1") => ({ chat: "c", participant, activity });

  it("digitando entra com prazo e sai no idle", () => {
    const a = applyActivity({}, ev("typing"), 1000);
    expect(a.c).toEqual({ activity: "typing", participant: "p1", expiresAt: 1000 + ACTIVITY_TTL_MS });
    expect(applyActivity(a, ev("idle"), 2000)).toEqual({});
  });

  it("idle de outro participante não apaga", () => {
    const a = applyActivity({}, ev("typing", "p1"), 0);
    expect(applyActivity(a, ev("idle", "p2"), 10)).toBe(a);
  });

  it("idle sem atividade não cria objeto novo", () => {
    const empty = {};
    expect(applyActivity(empty, ev("idle"), 0)).toBe(empty);
  });

  it("expira sozinha depois de 10 s", () => {
    const a = applyActivity({}, ev("recording"), 0);
    expect(pruneActivity(a, ACTIVITY_TTL_MS - 1)).toBe(a);
    expect(pruneActivity(a, ACTIVITY_TTL_MS)).toEqual({});
  });
});

describe("tema, material e conexão", () => {
  it("resolve o tema", () => {
    expect(resolveTheme("system", true)).toBe("dark");
    expect(resolveTheme("system", false)).toBe("light");
    expect(resolveTheme("light", true)).toBe("light");
    expect(resolveTheme("dark", false)).toBe("dark");
  });

  it("material efetivo da janela", () => {
    const launch = (effect: LaunchInfo["effect"]): LaunchInfo => ({ version: "1", demo: false, effect });
    expect(effectiveBackdrop(DEFAULT_SETTINGS, null)).toBe("none");
    expect(effectiveBackdrop(DEFAULT_SETTINGS, launch("mica"))).toBe("mica");
    expect(effectiveBackdrop(DEFAULT_SETTINGS, launch("none"))).toBe("none");
    expect(effectiveBackdrop({ ...DEFAULT_SETTINGS, effect: "none" }, launch("mica"))).toBe("none");
  });

  it("prazo do código de pareamento", () => {
    expect(codeDeadline({ state: "waitingForQr", code: "x", expiresInSecs: 20 }, 1000)).toBe(21_000);
    expect(codeDeadline({ state: "pairingCode", code: "x", expiresInSecs: 1 }, 0)).toBe(1000);
    expect(codeDeadline({ state: "online" }, 0)).toBeNull();
  });
});

describe("configurações vindas do backend", () => {
  it("completa campos novos e saneia fundos inválidos", () => {
    const old = { theme: "dark", enterToSend: false } as never;
    const s = withDefaults(old);
    expect(s.theme).toBe("dark");
    expect(s.chatBackgroundDark).toEqual(DEFAULT_SETTINGS.chatBackgroundDark);
    expect(s.chatBackgroundOverrides).toEqual({});
    expect(s.appIcon).toBe("default");

    const bad = withDefaults({
      chatBackgroundLight: { ...DEFAULT_SETTINGS.chatBackgroundLight, kind: "solid", color: "#ABC", dim: 500 },
      chatBackgroundOverrides: { "x@g.us": { ...DEFAULT_SETTINGS.chatBackgroundDark, kind: "gradient", color: "#000000", color2: "azul", blur: 99 } },
    });
    expect(bad.chatBackgroundLight).toMatchObject({ kind: "solid", color: "#aabbcc", dim: 80 });
    expect(bad.chatBackgroundOverrides["x@g.us"]).toMatchObject({ kind: "solid", color2: null, blur: 20 });
  });
});
