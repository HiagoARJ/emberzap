/**
 * Simulador dos comandos de Status (para `lib/mock.ts` e para o laboratório).
 *
 *   const status = createMockStatus(emit);   // emit: (e: BackendEvent) => void
 *   COMMANDS = { ...COMMANDS, ...status };
 *
 * Comandos: list_statuses, mark_status_viewed, post_text_status, post_media_status, delete_status,
 * mute_status, reply_status, react_status. Mudanças emitem `statusChanged`. Pessoas e imagens são
 * fictícias (SVG gerado em `art.ts`). Mídia publicada pelo navegador aparece com a prévia que o
 * `pickMedia` registrou (`rememberLocalUrl`); caminho desconhecido vira uma imagem genérica.
 */
import type { BackendEvent, Jid, Media, MessageKey, StatusContact, StatusFeed, StatusItem } from "@/lib/types";
import { avatarArt, placeholderArt, sceneArt, type Scene } from "./art";
import { localUrlOf, mediaKindOf } from "./files";

type Cmd = (args: any) => Promise<unknown>; // eslint-disable-line @typescript-eslint/no-explicit-any

const STATUS_CHAT = "status@broadcast";
const MIN = 60;
const HOUR = 60 * MIN;

interface SeedItem {
  ago: number;
  viewed?: boolean;
  text?: string;
  bg?: string;
  font?: number;
  scene?: Scene;
  caption?: string;
  video?: number;
}

interface SeedContact {
  jid: Jid;
  name: string;
  photo: boolean;
  muted?: boolean;
  items: SeedItem[];
}

const dm = (n: string) => `55${n}@s.whatsapp.net`;

const SEEDS: SeedContact[] = [
  {
    jid: dm("11940001001"),
    name: "Larissa Moura",
    photo: true,
    items: [
      { ago: 9 * HOUR, viewed: true, scene: "beach", caption: "Primeiro mergulho do ano 🌊" },
      { ago: 3 * HOUR, text: "Alguém indica um livro bom pra viagem?", bg: "#5c6bc0", font: 1 },
      { ago: 22 * MIN, scene: "sunset", caption: "Esse céu de hoje 🧡" },
    ],
  },
  { jid: dm("21940001002"), name: "Otávio Brandão", photo: false, items: [{ ago: 47 * MIN, text: "Bom dia! ☀️ Bora que hoje é sexta", bg: "#f9a825", font: 5 }] },
  {
    jid: dm("11940001003"),
    name: "Bruna Takahashi",
    photo: true,
    items: [
      { ago: 13 * HOUR, viewed: true, scene: "flowers" },
      { ago: 12 * HOUR, viewed: true, scene: "coffee", caption: "Café antes da prova ☕" },
      { ago: 8 * HOUR, text: "passei!!!! 🎉🎉", bg: "#43a047", font: 2 },
      { ago: 7 * HOUR, scene: "forest" },
      { ago: 6 * HOUR, text: "obrigada pelas mensagens, gente", bg: "#d81b60", font: 0 },
      { ago: 2 * HOUR, scene: "stars", caption: "Comemorando 🌌" },
    ],
  },
  {
    jid: dm("31940001004"),
    name: "Helena Duarte",
    photo: true,
    items: [{ ago: 1 * HOUR + 10 * MIN, scene: "city", video: 12, caption: "A cidade à noite" }],
  },
  {
    jid: dm("41940001005"),
    name: "Caio Ventura",
    photo: false,
    items: Array.from({ length: 14 }, (_, i): SeedItem => ({
      ago: (15 - i) * HOUR + 5 * MIN,
      viewed: i < 5,
      ...(i % 3 === 0
        ? { text: `Dia ${i + 1} do desafio de 30 dias de corrida 🏃`, bg: "#00897b", font: 3 }
        : { scene: (["forest", "sunset", "stars", "beach"] as const)[i % 4] }),
    })),
  },
  {
    jid: dm("11940001006"),
    name: "Rodrigo Saldanha",
    photo: true,
    items: [
      { ago: 21 * HOUR, viewed: true, scene: "coffee" },
      { ago: 19 * HOUR, viewed: true, text: "Quem vai no show sábado?", bg: "#8e24aa", font: 4 },
    ],
  },
  { jid: dm("11940001007"), name: "Patrícia Lemos", photo: true, items: [{ ago: 5 * HOUR, viewed: true, scene: "flowers", caption: "Jardim da vó" }] },
  {
    jid: dm("11940001008"),
    name: "Academia Ritmo",
    photo: false,
    muted: true,
    items: [
      { ago: 4 * HOUR, text: "Aulão de sábado às 9h! Traga um amigo 💪", bg: "#e53935", font: 5 },
      { ago: 3 * HOUR, text: "Promoção de inverno: 20% no plano anual", bg: "#263238", font: 0 },
    ],
  },
  { jid: dm("11940001009"), name: "Marcos Vilela", photo: false, muted: true, items: [{ ago: 10 * HOUR, scene: "city" }] },
];

function imageMedia(url: string, caption: string | null, path: string): Media {
  return {
    kind: "image",
    mime: "image/svg+xml",
    fileName: null,
    size: 180_000,
    caption,
    durationSecs: null,
    width: 1080,
    height: 1920,
    thumbnail: null,
    localPath: path,
    localUrl: url,
    waveform: null,
  };
}

export function createMockStatus(emit: (e: BackendEvent) => void): Record<string, Cmd> {
  const now = () => Math.floor(Date.now() / 1000);
  const t0 = now();
  let seq = 0;
  const contacts = new Map<Jid, { name: string; avatar: string | null; muted: boolean; items: StatusItem[] }>();
  const mine: StatusItem[] = [];

  for (const s of SEEDS) {
    const items = s.items.map((it, n): StatusItem => {
      const key: MessageKey = { chat: STATUS_CHAT, id: `st-${s.jid.slice(2, 13)}-${n}`, fromMe: false };
      const content: StatusItem["content"] = it.text
        ? { type: "text", text: it.text, backgroundColor: it.bg ?? "#7e57c2", font: it.font ?? 0 }
        : it.video
          ? {
              type: "media",
              media: {
                ...imageMedia(sceneArt(it.scene ?? "city"), it.caption ?? null, ""),
                kind: "video",
                mime: "video/mp4",
                durationSecs: it.video,
                thumbnail: sceneArt(it.scene ?? "city"),
                localPath: null,
                localUrl: null,
              },
            }
          : { type: "media", media: imageMedia(sceneArt(it.scene ?? "sunset"), it.caption ?? null, `C:\\emberzap\\status\\${key.id}.svg`) };
      // Os de mais de 24 h só existem porque foram salvos (os outros já teriam saído).
      return { key, sender: s.jid, timestamp: t0 - it.ago, content, viewed: Boolean(it.viewed), saved: it.ago > 24 * HOUR };
    });
    contacts.set(s.jid, { name: s.name, avatar: s.photo ? avatarArt(s.name) : null, muted: Boolean(s.muted), items });
  }

  const changed = () => emit({ type: "statusChanged" });

  const findKey = (key: MessageKey): StatusItem | undefined => {
    for (const c of contacts.values()) {
      const it = c.items.find((x) => x.key.id === key.id);
      if (it) return it;
    }
    return mine.find((x) => x.key.id === key.id);
  };

  const needKey = (a: { key?: MessageKey }): MessageKey => {
    if (!a?.key?.id) throw new Error("Status inválido.");
    return a.key;
  };

  const ownKey = (): MessageKey => ({ chat: STATUS_CHAT, id: `st-me-${Date.now().toString(36)}-${++seq}`, fromMe: true });

  const feed = (): StatusFeed => {
    const cut = now() - 24 * HOUR;
    const recent: StatusContact[] = [];
    const viewed: StatusContact[] = [];
    const muted: StatusContact[] = [];
    for (const [jid, c] of contacts) {
      const items = c.items.filter((it) => it.timestamp > cut).map((it) => ({ ...it }));
      if (!items.length) continue;
      const allViewed = items.every((it) => it.viewed);
      const sc: StatusContact = { jid, displayName: c.name, avatarUrl: c.avatar, items, allViewed, muted: c.muted };
      (c.muted ? muted : allViewed ? viewed : recent).push(sc);
    }
    const last = (c: StatusContact) => c.items[c.items.length - 1]?.timestamp ?? 0;
    for (const l of [recent, viewed, muted]) l.sort((a, b) => last(b) - last(a));
    return { mine: mine.filter((it) => it.timestamp > cut).map((it) => ({ ...it })), recent, viewed, muted };
  };

  /** Os salvos (sem o corte de 24 h), uma entrada por pessoa, a mais recente primeiro. */
  const saved = (): StatusContact[] => {
    const out: StatusContact[] = [];
    for (const [jid, c] of contacts) {
      const items = c.items.filter((it) => it.saved).map((it) => ({ ...it }));
      if (items.length) out.push({ jid, displayName: c.name, avatarUrl: c.avatar, items, allViewed: true, muted: false });
    }
    const mineSaved = mine.filter((it) => it.saved).map((it) => ({ ...it }));
    if (mineSaved.length) out.push({ jid: "5511999990000@s.whatsapp.net", displayName: "Você", avatarUrl: null, items: mineSaved, allViewed: true, muted: false });
    const last = (c: StatusContact) => c.items[c.items.length - 1]?.timestamp ?? 0;
    return out.sort((a, b) => last(b) - last(a));
  };

  return {
    list_statuses: async () => feed(),
    list_saved_statuses: async () => saved(),

    mark_status_viewed: async (a) => {
      const it = findKey(needKey(a));
      if (it && !it.viewed) {
        it.viewed = true;
        changed();
      }
    },

    post_text_status: async (a: { text?: string; backgroundColor?: string; font?: number }) => {
      const text = String(a?.text ?? "").trim();
      if (!text) throw new Error("Digite um texto para o status.");
      if ([...text].length > 700) throw new Error("O status de texto aceita até 700 caracteres.");
      mine.push({
        key: ownKey(),
        sender: "me",
        timestamp: now(),
        content: { type: "text", text, backgroundColor: a.backgroundColor ?? "#7e57c2", font: Number(a.font ?? 0) },
        viewed: true,
        saved: false,
      });
      changed();
    },

    post_media_status: async (a: { path?: string; caption?: string | null }) => {
      const path = String(a?.path ?? "");
      if (!path) throw new Error("Escolha uma foto ou um vídeo.");
      const name = path.split(/[\\/]/).pop() ?? path;
      const kind = mediaKindOf(name);
      if (!kind) throw new Error("Esse tipo de arquivo não pode ser publicado no status.");
      const url = localUrlOf(path) ?? placeholderArt(name);
      const media: Media = { ...imageMedia(url, a.caption?.trim() || null, path), fileName: name };
      if (kind === "video") Object.assign(media, { kind: "video", mime: "video/mp4", durationSecs: 15, thumbnail: null });
      await new Promise((r) => setTimeout(r, 400));
      mine.push({ key: ownKey(), sender: "me", timestamp: now(), content: { type: "media", media }, viewed: true, saved: false });
      changed();
    },

    delete_status: async (a) => {
      const key = needKey(a);
      const i = mine.findIndex((x) => x.key.id === key.id);
      if (i < 0) throw new Error("Esse status não existe mais.");
      mine.splice(i, 1);
      changed();
    },

    save_status: async (a: { key?: MessageKey; saved?: boolean }) => {
      const it = findKey(needKey(a));
      if (!it) throw new Error("Esse status não existe mais.");
      it.saved = Boolean(a.saved);
      changed();
    },

    mute_status: async (a: { jid?: Jid; muted?: boolean }) => {
      const c = a?.jid ? contacts.get(a.jid) : undefined;
      if (!c) throw new Error("Contato sem status.");
      c.muted = Boolean(a.muted);
      changed();
    },

    reply_status: async (a: { key?: MessageKey; text?: string }) => {
      const key = needKey(a);
      if (!String(a.text ?? "").trim()) throw new Error("Digite uma resposta.");
      if (!findKey(key)) throw new Error("Esse status expirou.");
      console.info("[mock-status] resposta ao status", key.id, a.text);
    },

    react_status: async (a: { key?: MessageKey; emoji?: string }) => {
      const key = needKey(a);
      if (!findKey(key)) throw new Error("Esse status expirou.");
      console.info("[mock-status] reação ao status", key.id, a.emoji);
    },
  };
}
