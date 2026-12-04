import { describe, expect, it } from "vitest";
import { sampleMessages } from "@/lib/mock-messages";
import type { GalleryQuery, Media, Message, MessageContent } from "@/lib/types";
import { firstUrl, mockGallery, toGalleryItem, withoutMessages, type GallerySource } from "./mock-gallery";

const NOW = Math.floor(new Date(2026, 10, 18, 15).getTime() / 1000);
const q = (over: Partial<GalleryQuery> = {}): GalleryQuery => ({ tab: "media", chat: null, search: null, sort: "newest", cursor: null, limit: 120, ...over });

const media = (kind: Media["kind"], over: Partial<Media> = {}): MessageContent => ({
  type: "media",
  media: { kind, mime: "", fileName: null, size: null, caption: null, durationSecs: null, width: null, height: null, thumbnail: null, localPath: null, localUrl: null, waveform: null, ...over },
});

let n = 0;
function msg(chat: string, ts: number, content: MessageContent, fromMe = false, senderName = "Ana"): Message {
  return { key: { chat, id: `m${++n}`, fromMe }, sender: chat, senderName, timestamp: ts, content, status: "read", quoted: null, reactions: [], edited: false, starred: false, forwarded: "no" };
}

const A = "a@s.whatsapp.net";
const B = "b@g.us";
const sources: GallerySource[] = [
  {
    chatName: "Ana",
    messages: [
      msg(A, 100, media("image", { caption: "Praia linda" })),
      msg(A, 200, media("video")),
      msg(A, 300, media("voice")),
      msg(A, 400, media("document", { fileName: "Contrato.pdf", size: 5000 })),
      msg(A, 500, { type: "text", text: "veja https://exemplo.com/a." }),
      msg(A, 600, { type: "text", text: "sem link" }),
      msg(A, 700, media("sticker"), true),
    ],
  },
  {
    chatName: "Grupo",
    messages: [
      msg(B, 150, media("gif"), false, "Bruno"),
      msg(B, 250, media("document", { fileName: "Ata.docx", size: 90_000 }), false, "Bruno"),
      msg(B, 350, media("document", { fileName: "mini.txt", size: 10 })),
      msg(B, 450, media("image", { caption: "olha www.site.com.br!" })),
      msg(B, 550, { type: "revoked" }),
    ],
  },
];

describe("mockGallery", () => {
  it("aba Mídias: imagem, vídeo, GIF e figurinha, mais recentes primeiro, de todas as conversas", () => {
    const page = mockGallery(q(), sources);
    expect(page.map((i) => i.timestamp)).toEqual([700, 450, 200, 150, 100]);
    expect(page[0]!.senderName).toBe("Você");
    expect(page.find((i) => i.timestamp === 150)!.chatName).toBe("Grupo");
  });

  it("aba Documentos e ordenação por tamanho", () => {
    expect(mockGallery(q({ tab: "documents" }), sources).map((i) => i.media!.fileName)).toEqual(["Contrato.pdf", "mini.txt", "Ata.docx"]);
    expect(mockGallery(q({ tab: "documents", sort: "largest" }), sources).map((i) => i.media!.size)).toEqual([90_000, 5000, 10]);
    expect(mockGallery(q({ tab: "documents", sort: "oldest" }), sources).map((i) => i.timestamp)).toEqual([250, 350, 400]);
    // "Maiores" fora de Documentos vale "mais recentes".
    expect(mockGallery(q({ sort: "largest" }), sources).map((i) => i.timestamp)).toEqual([700, 450, 200, 150, 100]);
  });

  it("aba Links: texto e legenda, primeira URL sem pontuação final", () => {
    const page = mockGallery(q({ tab: "links" }), sources);
    expect(page.map((i) => i.url)).toEqual(["https://exemplo.com/a", "www.site.com.br"]);
    expect(page[0]!.text).toBe("veja https://exemplo.com/a.");
    expect(page[0]!.media).toBeNull();
  });

  it("filtra por conversa e por busca (legenda, arquivo, URL, remetente; sem acento)", () => {
    expect(mockGallery(q({ chat: B }), sources).map((i) => i.timestamp)).toEqual([450, 150]);
    expect(mockGallery(q({ search: "PRAIA" }), sources).map((i) => i.timestamp)).toEqual([100]);
    expect(mockGallery(q({ tab: "documents", search: "contrato" }), sources)).toHaveLength(1);
    expect(mockGallery(q({ tab: "links", search: "exemplo.com" }), sources)).toHaveLength(1);
    expect(mockGallery(q({ search: "bruno" }), sources).map((i) => i.timestamp)).toEqual([150]);
    expect(mockGallery(q({ search: "nada disso" }), sources)).toEqual([]);
  });

  it("pagina pelo cursor (último item) sem repetir nem pular, nas três ordens", () => {
    for (const [tab, sort] of [["media", "newest"], ["media", "oldest"], ["documents", "largest"]] as const) {
      const all = mockGallery(q({ tab, sort, limit: 100 }), sources);
      const seen: string[] = [];
      let cursor = null;
      for (let guard = 0; guard < 20; guard++) {
        const page = mockGallery(q({ tab, sort, cursor, limit: 2 }), sources);
        seen.push(...page.map((i) => i.key.id));
        if (page.length < 2) break;
        cursor = page.at(-1)!.key;
      }
      expect(seen).toEqual(all.map((i) => i.key.id));
    }
    expect(mockGallery(q({ cursor: { chat: A, id: "nao-existe", fromMe: false } }), sources)).toEqual([]);
  });

  it("delete_for_me: tira só as mensagens pedidas", () => {
    const msgs = sources[0]!.messages;
    const left = withoutMessages(msgs, [msgs[0]!.key, { chat: B, id: msgs[1]!.key.id, fromMe: false }]);
    expect(left).toHaveLength(msgs.length - 1);
    expect(withoutMessages(msgs, [])).toBe(msgs);
  });

  it("funciona com as conversas de exemplo de verdade", () => {
    const src: GallerySource[] = [
      { chatName: "Direta", messages: sampleMessages({ jid: "5511900000001@s.whatsapp.net", kind: "direct", displayName: "Direta" }, NOW) },
      { chatName: "Grupo", messages: sampleMessages({ jid: "120363000000009@g.us", kind: "group", displayName: "Grupo" }, NOW) },
    ];
    const media = mockGallery(q(), src);
    expect(media.length).toBeGreaterThan(0);
    expect(media.every((i) => i.media && ["image", "video", "gif", "sticker"].includes(i.media.kind))).toBe(true);
    const docs = mockGallery(q({ tab: "documents" }), src);
    expect(docs.length).toBeGreaterThan(0);
    for (let i = 1; i < media.length; i++) expect(media[i - 1]!.timestamp).toBeGreaterThanOrEqual(media[i]!.timestamp);
  });
});

describe("firstUrl / toGalleryItem", () => {
  it("extrai a primeira URL", () => {
    expect(firstUrl("nada aqui")).toBeNull();
    expect(firstUrl("a https://x.com/b?c=1, e mais")).toBe("https://x.com/b?c=1");
    expect(firstUrl("(veja https://pt.wikipedia.org/wiki/Rio_(cidade))")).toBe("https://pt.wikipedia.org/wiki/Rio_(cidade)");
    expect(firstUrl("link: www.site.com.")).toBe("www.site.com");
  });

  it("voz e áudio não entram em nenhuma aba", () => {
    const voice = msg(A, 1, media("voice"));
    expect(toGalleryItem(voice, "Ana", "media")).toBeNull();
    expect(toGalleryItem(voice, "Ana", "documents")).toBeNull();
    expect(toGalleryItem(voice, "Ana", "links")).toBeNull();
  });
});
