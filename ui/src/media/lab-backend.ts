// Backend simulado do laboratório da galeria: conversas de `sampleMessages` mais milhares de
// mídias, documentos e links sintéticos espalhados por ~2 anos, servidos por `mockGallery`.
import { toast } from "sonner";
import { MOCK_OWN_JID, photoSvg, sampleMessages, type MockChatSeed } from "@/lib/mock-messages";
import type { BackendEvent, Media, MediaKind, Message, MessageKey } from "@/lib/types";
import type { GalleryBackend } from "./backend";
import { mockGallery, withoutMessages, type GallerySource } from "./mock-gallery";

type Scene = Parameters<typeof photoSvg>[0];
const SCENES: Scene[] = ["beach", "mountain", "city", "food", "pet", "sunset", "party"];

export const LAB_SEEDS: MockChatSeed[] = [
  { jid: "5511987650001@s.whatsapp.net", kind: "direct", displayName: "Mariana Costa" },
  { jid: "5511987650002@s.whatsapp.net", kind: "direct", displayName: "Rafael Oliveira" },
  { jid: "5511987650003@s.whatsapp.net", kind: "direct", displayName: "Juliana Pereira" },
  { jid: "5511987650004@s.whatsapp.net", kind: "direct", displayName: "Thiago Santos" },
  { jid: "5511987650005@s.whatsapp.net", kind: "direct", displayName: "Mãe" },
  { jid: "120363000000001@g.us", kind: "group", displayName: "Família ❤️" },
  { jid: "120363000000002@g.us", kind: "group", displayName: "Condomínio Bloco B" },
  { jid: "120363000000003@g.us", kind: "group", displayName: "Viagem Chapada 2026" },
];

const GROUP_PEOPLE = ["Ana Souza", "Bruno Lima", "Carla Mendes", "Diego Rocha", "Elisa Martins"];

const DOCS: [string, string, number][] = [
  ["Contrato de aluguel 2026.pdf", "application/pdf", 1_284_000],
  ["Boleto condomínio novembro.pdf", "application/pdf", 96_400],
  ["Relatório trimestral.docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", 412_000],
  ["Planilha de gastos.xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", 58_300],
  ["Apresentação do projeto.pptx", "application/vnd.openxmlformats-officedocument.presentationml.presentation", 8_240_000],
  ["fotos-casamento.zip", "application/zip", 912_000_000],
  ["Receita do bolo.txt", "text/plain", 2_100],
  ["Comprovante PIX.pdf", "application/pdf", 61_000],
  ["Currículo atualizado.pdf", "application/pdf", 182_000],
  ["Escala de plantão.csv", "text/csv", 9_800],
  ["app-release.apk", "application/vnd.android.package-archive", 48_300_000],
];

const LINKS = [
  ["https://www.youtube.com/watch?v=dQw4w9WgXcQ", "Olha esse vídeo kkkk https://www.youtube.com/watch?v=dQw4w9WgXcQ"],
  ["https://pt.wikipedia.org/wiki/Chapada_dos_Veadeiros", "Achei sobre o lugar: https://pt.wikipedia.org/wiki/Chapada_dos_Veadeiros"],
  ["https://g1.globo.com/economia/noticia/2026/10/12/inflacao.ghtml", "https://g1.globo.com/economia/noticia/2026/10/12/inflacao.ghtml"],
  ["https://maps.app.goo.gl/x8Yq3Lk2", "O restaurante é aqui https://maps.app.goo.gl/x8Yq3Lk2 chega às 20h"],
  ["www.receitas.com.br/bolo-de-cenoura", "Fiz essa: www.receitas.com.br/bolo-de-cenoura. Ficou ótima!"],
  ["https://github.com/tauri-apps/tauri", "Esse é o framework que te falei https://github.com/tauri-apps/tauri"],
  ["https://open.spotify.com/playlist/37i9dQZF1DX0FOF1IUWK1W", "Playlist da viagem 🎶 https://open.spotify.com/playlist/37i9dQZF1DX0FOF1IUWK1W"],
  ["https://www.airbnb.com.br/rooms/12345678", "Que tal essa casa? https://www.airbnb.com.br/rooms/12345678"],
] as const;

/** Poucas figurinhas repetidas, como na vida real (e o navegador decodifica cada uma uma vez). */
const STICKERS = Array.from({ length: 6 }, (_, i) => photoSvg("party", 160, 160, i + 1));

function rand(seed: number) {
  let x = seed || 1;
  return () => {
    x ^= x << 13;
    x ^= x >>> 17;
    x ^= x << 5;
    return ((x >>> 0) % 100_000) / 100_000;
  };
}

function media(kind: MediaKind, over: Partial<Media>): Media {
  return { kind, mime: "image/jpeg", fileName: null, size: null, caption: null, durationSecs: null, width: null, height: null, thumbnail: null, localPath: null, localUrl: null, waveform: null, ...over };
}

/** Imagens já rasterizadas (JPEG, como as miniaturas de verdade) para usar no lugar dos SVG. */
export interface LabPictures {
  thumbs: string[];
  fulls: string[];
}

/** Rasteriza algumas "fotos" SVG em JPEG: miniatura de ~96 px e "original" de 720 px. */
export async function rasterPictures(count: number): Promise<LabPictures> {
  const toJpeg = async (svg: string, w: number, h: number, quality: number) => {
    const img = new Image();
    img.src = svg;
    await img.decode();
    const c = document.createElement("canvas");
    c.width = w;
    c.height = h;
    c.getContext("2d")!.drawImage(img, 0, 0, w, h);
    return c.toDataURL("image/jpeg", quality);
  };
  const out: LabPictures = { thumbs: [], fulls: [] };
  for (let i = 0; i < count; i++) {
    const scene = SCENES[i % SCENES.length]!;
    const portrait = i % 5 < 2;
    const [w, h] = portrait ? [270, 360] : [360, 270];
    const svg = photoSvg(scene, w, h, i + 1);
    out.thumbs.push(await toJpeg(svg, Math.round(w / 3.75), Math.round(h / 3.75), 0.6));
    out.fulls.push(await toJpeg(svg, w * 2, h * 2, 0.82));
  }
  return out;
}

/** Conversas do laboratório com `n` mídias (e ~n/8 documentos e links) a mais. */
export function buildLabSources(n: number, now = Math.floor(Date.now() / 1000), pictures?: LabPictures): GallerySource[] {
  const r = rand(20261118);
  const chats = LAB_SEEDS.map((seed) => ({ seed, list: [...sampleMessages(seed, now)] }));
  const span = 640 * 86_400;
  let k = 0;
  const add = (content: Message["content"], i: number, total: number) => {
    const c = chats[Math.floor(r() * chats.length)]!;
    const fromMe = r() < 0.3;
    const name = fromMe ? "Você" : c.seed.kind === "group" ? GROUP_PEOPLE[Math.floor(r() * GROUP_PEOPLE.length)]! : c.seed.displayName;
    // Mais recentes mais densas, como na vida real: distribuição quadrática no tempo.
    const ts = now - 600 - Math.floor(((i + r()) / total) ** 1.6 * span);
    c.list.push({
      key: { chat: c.seed.jid, id: `lab-${++k}`, fromMe },
      sender: fromMe ? MOCK_OWN_JID : c.seed.jid,
      senderName: name,
      timestamp: ts,
      content,
      status: "read",
      quoted: null,
      reactions: [],
      edited: false,
      starred: false,
      forwarded: "no",
    });
  };
  for (let i = 0; i < n; i++) {
    const roll = r();
    const scene = SCENES[Math.floor(r() * SCENES.length)]!;
    const portrait = r() < 0.4;
    const [w, h] = portrait ? [270, 360] : [360, 270];
    const p = pictures ? Math.floor(r() * pictures.thumbs.length) : 0;
    const pic = pictures ? pictures.thumbs[p]! : photoSvg(scene, w, h, i + 1);
    const kind: MediaKind = roll < 0.74 ? "image" : roll < 0.88 ? "video" : roll < 0.95 ? "gif" : "sticker";
    const downloaded = kind === "image" && r() < 0.45;
    const full = pictures ? pictures.fulls[p]! : pic;
    add(
      {
        type: "media",
        media: media(kind, {
          mime: kind === "video" || kind === "gif" ? "video/mp4" : kind === "sticker" ? "image/webp" : "image/jpeg",
          width: w * 4,
          height: h * 4,
          size: Math.round(180_000 + r() * 4_000_000),
          durationSecs: kind === "video" ? Math.round(3 + r() * 400) : kind === "gif" ? 3 : null,
          caption: r() < 0.12 ? ["Olha isso!", "Saudade 🥹", "Hoje cedo", "kkkkkk", "Ficou lindo"][Math.floor(r() * 5)]! : null,
          thumbnail: kind === "sticker" ? null : pic,
          localUrl: kind === "sticker" ? STICKERS[i % STICKERS.length]! : downloaded ? full : null,
          localPath: downloaded ? `C:\\Users\\voce\\Downloads\\ferrozap\\IMG-${i}.jpg` : null,
        }),
      },
      i,
      n,
    );
  }
  const extra = Math.max(20, Math.round(n / 8));
  for (let i = 0; i < extra; i++) {
    const [fileName, mime, size] = DOCS[i % DOCS.length]!;
    const downloaded = r() < 0.4;
    add({ type: "media", media: media("document", { fileName, mime, size: Math.round(size * (0.6 + r() * 0.8)), localPath: downloaded ? `C:\\Users\\voce\\Downloads\\ferrozap\\${fileName}` : null }) }, i, extra);
    const [, text] = LINKS[i % LINKS.length]!;
    add({ type: "text", text }, i, extra);
  }
  return chats.map((c) => ({ chatName: c.seed.displayName, messages: c.list }));
}

/** Instala sobre `sources` (mutável: "Apagar para mim" tira as mensagens). */
export function labBackend(sources: GallerySource[], latencyMs: number): GalleryBackend {
  const listeners = new Set<(e: BackendEvent) => void>();
  const emit = (e: BackendEvent) => listeners.forEach((l) => l(e));
  const wait = () => new Promise((r) => setTimeout(r, latencyMs));
  const find = (key: MessageKey) => {
    for (const s of sources) {
      const m = s.messages.find((x) => x.key.chat === key.chat && x.key.id === key.id);
      if (m) return m;
    }
    return null;
  };
  return {
    api: {
      openUrl: async (url) => {
        window.open(url, "_blank", "noopener");
      },
      listGallery: async (query) => {
        await wait();
        const t = performance.now();
        const page = mockGallery(query, sources);
        (window as unknown as { __galleryQueryMs?: number[] }).__galleryQueryMs?.push(performance.now() - t);
        // Como a ponte real: cada resposta é uma cópia (o simulador muda as mídias ao "baixar").
        return structuredClone(page);
      },
      deleteForMe: async (keys) => {
        await wait();
        for (const s of sources) s.messages = withoutMessages(s.messages, keys);
        for (const chat of new Set(keys.map((k) => k.chat))) emit({ type: "messagesChanged", chat });
      },
      downloadMedia: async (key) => {
        const m = find(key);
        if (!m || m.content.type !== "media") throw new Error("mensagem sem mídia");
        const md = m.content.media;
        setTimeout(() => {
          if (md.fileName?.endsWith(".apk")) {
            emit({ type: "mediaFailed", key, message: "O arquivo não está mais disponível no servidor." });
            return;
          }
          md.localPath = `C:\\Users\\voce\\Downloads\\ferrozap\\${md.fileName ?? key.id}`;
          md.localUrl = md.kind === "image" ? md.thumbnail : md.kind === "document" ? null : md.thumbnail;
          if (md.kind === "video" || md.kind === "gif") md.localUrl = null; // sem vídeo de verdade no laboratório
          emit({ type: "mediaDownloaded", key, localPath: md.localPath, localUrl: md.localUrl ?? "" });
        }, 900);
      },
      openPath: async (path) => void toast.info("Abrir", { description: path }),
      revealPath: async (path) => void toast.info("Mostrar na pasta", { description: path }),
    },
    onBackendEvent: async (handler) => {
      listeners.add(handler);
      return () => listeners.delete(handler);
    },
  };
}
