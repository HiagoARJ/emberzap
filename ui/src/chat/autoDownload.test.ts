import { describe, expect, it } from "vitest";
import { DEFAULT_AUTO_DOWNLOAD, type MessageKey } from "@/lib/types";
import { DownloadQueue, normalizeRules, rulesFor, shouldAutoDownload, type AutoDownloadSettings } from "./autoDownload";

const JID = "5511999990000@s.whatsapp.net";
const OTHER = "120363000000000000@g.us";
const MB = 1024 * 1024;

const base = (over: Partial<AutoDownloadSettings> = {}): AutoDownloadSettings => ({
  autoDownloadEnabled: true,
  autoDownload: DEFAULT_AUTO_DOWNLOAD,
  autoDownloadOverrides: {},
  ...over,
});

describe("shouldAutoDownload", () => {
  it("segue o padrão por tipo", () => {
    const s = base();
    expect(shouldAutoDownload({ kind: "image", size: MB }, s, JID)).toBe(true);
    expect(shouldAutoDownload({ kind: "sticker", size: 20_000 }, s, JID)).toBe(true);
    expect(shouldAutoDownload({ kind: "video", size: MB }, s, JID)).toBe(false);
    expect(shouldAutoDownload({ kind: "document", size: 1000 }, s, JID)).toBe(false);
  });

  it("chave geral desligada barra tudo sem override", () => {
    const s = base({ autoDownloadEnabled: false });
    expect(shouldAutoDownload({ kind: "image", size: 1000 }, s, JID)).toBe(false);
    expect(shouldAutoDownload({ kind: "voice", size: 1000 }, s, JID)).toBe(false);
  });

  it("override da conversa vence o padrão, mesmo com a chave geral desligada", () => {
    const custom = { ...DEFAULT_AUTO_DOWNLOAD, image: false, video: true, maxSizeMb: 0 };
    const s = base({ autoDownloadEnabled: false, autoDownloadOverrides: { [JID]: custom } });
    expect(shouldAutoDownload({ kind: "video", size: 500 * MB }, s, JID)).toBe(true);
    expect(shouldAutoDownload({ kind: "image", size: 1000 }, s, JID)).toBe(false);
    // Outra conversa continua no padrão (desligado).
    expect(shouldAutoDownload({ kind: "video", size: MB }, s, OTHER)).toBe(false);
    expect(rulesFor(s, JID).custom).toBe(true);
    expect(rulesFor(s, OTHER)).toMatchObject({ custom: false, enabled: false });
  });

  it("respeita o limite de tamanho; 0 = sem limite", () => {
    const s = base({ autoDownload: { ...DEFAULT_AUTO_DOWNLOAD, video: true, maxSizeMb: 16 } });
    expect(shouldAutoDownload({ kind: "video", size: 16 * MB }, s, JID)).toBe(true);
    expect(shouldAutoDownload({ kind: "video", size: 16 * MB + 1 }, s, JID)).toBe(false);
    const free = base({ autoDownload: { ...DEFAULT_AUTO_DOWNLOAD, video: true, maxSizeMb: 0 } });
    expect(shouldAutoDownload({ kind: "video", size: 900 * MB }, free, JID)).toBe(true);
  });

  it("tamanho desconhecido: só foto, figurinha e voz passam com limite", () => {
    const all = { ...DEFAULT_AUTO_DOWNLOAD, video: true, document: true, audio: true };
    const s = base({ autoDownload: all });
    expect(shouldAutoDownload({ kind: "image", size: null }, s, JID)).toBe(true);
    expect(shouldAutoDownload({ kind: "sticker", size: null }, s, JID)).toBe(true);
    expect(shouldAutoDownload({ kind: "voice", size: null }, s, JID)).toBe(true);
    expect(shouldAutoDownload({ kind: "video", size: null }, s, JID)).toBe(false);
    expect(shouldAutoDownload({ kind: "document", size: null }, s, JID)).toBe(false);
    expect(shouldAutoDownload({ kind: "audio", size: null }, s, JID)).toBe(false);
    // Sem limite, o tamanho não importa.
    const free = base({ autoDownload: { ...all, maxSizeMb: 0 } });
    expect(shouldAutoDownload({ kind: "video", size: null }, free, JID)).toBe(true);
  });

  it("já baixada não baixa de novo", () => {
    expect(shouldAutoDownload({ kind: "image", size: 10, localUrl: "x" }, base(), JID)).toBe(false);
  });

  it("normaliza regras incompletas", () => {
    expect(normalizeRules({ video: true })).toEqual({ ...DEFAULT_AUTO_DOWNLOAD, video: true });
    expect(normalizeRules({ maxSizeMb: -3 }).maxSizeMb).toBe(0);
    expect(normalizeRules(null)).toEqual(DEFAULT_AUTO_DOWNLOAD);
  });
});

const key = (id: string, chat = JID): MessageKey => ({ chat, id, fromMe: false });

describe("DownloadQueue", () => {
  it("no máximo N ao mesmo tempo, na ordem pedida", () => {
    const started: string[] = [];
    const q = new DownloadQueue((k) => started.push(k.id), 3);
    q.setVisible(["a", "b", "c", "d", "e"].map((id) => key(id)));
    expect(started).toEqual(["a", "b", "c"]);
    expect(q.pendingIds).toEqual(["d", "e"]);
    q.finish(key("b"));
    expect(started).toEqual(["a", "b", "c", "d"]);
    expect(q.activeCount).toBe(3);
  });

  it("deduplica pela chave: o mesmo item nunca é pedido duas vezes", () => {
    const started: string[] = [];
    const q = new DownloadQueue((k) => started.push(k.id), 3);
    q.setVisible([key("a"), key("a"), key("b")]);
    q.setVisible([key("a"), key("b")]);
    q.finish(key("a"));
    q.setVisible([key("a"), key("b")]);
    expect(started).toEqual(["a", "b"]);
  });

  it("mesmo id em conversas diferentes são itens diferentes", () => {
    const started: string[] = [];
    const q = new DownloadQueue((k) => started.push(`${k.chat}/${k.id}`), 3);
    q.setVisible([key("a"), key("a", OTHER)]);
    expect(started).toHaveLength(2);
  });

  it("tira da fila o que saiu da tela antes de começar, e devolve se voltar", () => {
    const started: string[] = [];
    const q = new DownloadQueue((k) => started.push(k.id), 1);
    q.setVisible([key("a"), key("b"), key("c")]);
    expect(q.pendingIds).toEqual(["b", "c"]);
    q.setVisible([key("a"), key("c")]);
    expect(q.pendingIds).toEqual(["c"]);
    q.finish(key("a"));
    expect(started).toEqual(["a", "c"]);
    // "b" voltou para a tela: entra na fila de novo e espera a vaga de "c".
    q.setVisible([key("b")]);
    expect(q.pendingIds).toEqual(["b"]);
    expect(started).toEqual(["a", "c"]);
    q.finish(key("c"));
    expect(started).toEqual(["a", "c", "b"]);
  });

  it("downloads pedidos por fora não entram na fila", () => {
    const started: string[] = [];
    const q = new DownloadQueue((k) => started.push(k.id), 3);
    q.markStarted(key("a"));
    q.setVisible([key("a"), key("b")]);
    expect(started).toEqual(["b"]);
  });

  it("finish de algo que não estava ativo não abre vaga extra", () => {
    const started: string[] = [];
    const q = new DownloadQueue((k) => started.push(k.id), 1);
    q.setVisible([key("a"), key("b")]);
    q.finish(key("zzz"));
    expect(started).toEqual(["a"]);
    q.reset();
    q.setVisible([key("a")]);
    expect(started).toEqual(["a", "a"]);
  });
});
