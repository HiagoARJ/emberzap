// Backend simulado só do laboratório do painel (`lab.tsx`): envia, entrega, lê, baixa, reage,
// grava e toca de mentira, emitindo os mesmos eventos do backend real. Nunca entra no app.
import { DEFAULT_SETTINGS, type AudioEvent, type BackendEvent, type Chat, type ChatList, type Jid, type LastMessage, type Media, type MediaKind, type Message, type MessageKey, type PinnedMessage, type PlaybackState } from "@/lib/types";
import { directScript, groupScript, historyScript, mediaScript, MOCK_OWN_JID, photoSvg, svgUrl, type MockChatSeed } from "@/lib/mock-messages";
import type { Api } from "@/lib/ipc";
import type { ChatBackend } from "./backend";

export const LAB_CHATS: Record<string, MockChatSeed & { script: "direct" | "media" | "group" | "empty"; avatar: boolean }> = {
  direto: { jid: "5511987654321@s.whatsapp.net", kind: "direct", displayName: "Mariana Costa", script: "direct", avatar: true },
  grupo: { jid: "120363025246125486@g.us", kind: "group", displayName: "Condomínio Bloco B 🏢", script: "group", avatar: false },
  midia: { jid: "5521976543210@s.whatsapp.net", kind: "direct", displayName: "Rafael Nogueira", script: "media", avatar: true },
  vazio: { jid: "5531900001111@s.whatsapp.net", kind: "direct", displayName: "+55 31 90000-1111", script: "empty", avatar: false },
};

const backendListeners = new Set<(e: BackendEvent) => void>();
const audioListeners = new Set<(e: AudioEvent) => void>();
const emit = (e: BackendEvent) => setTimeout(() => backendListeners.forEach((l) => l(e)), 0);
const emitAudio = (e: AudioEvent) => audioListeners.forEach((l) => l(e));

const store = new Map<Jid, Message[]>();
/** Ids pedidos a `downloadMedia`, em ordem (o laboratório mostra/confere a fila automática). */
export const downloads: string[] = [];
const temp = new Map<string, string>();
let seq = 0;

function seedFor(jid: Jid) {
  return Object.values(LAB_CHATS).find((c) => c.jid === jid) ?? null;
}

const SCENES = ["beach", "mountain", "city", "pet", "food", "sunset", "party"] as const;

function labSticker(seed: number): string {
  const faces = ["🐙", "🦄", "🐳", "🌵"];
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 190 190"><rect x="10" y="10" width="170" height="170" rx="36" fill="#ffd54f" stroke="#fff" stroke-width="8"/><text x="95" y="122" font-size="84" text-anchor="middle" font-family="Segoe UI Emoji, Apple Color Emoji, Noto Color Emoji">${faces[seed % faces.length]}</text></svg>`,
  );
}

const blankMedia = (over: Partial<Media>): Media => ({
  kind: "image",
  mime: "image/jpeg",
  fileName: null,
  size: null,
  caption: null,
  durationSecs: null,
  width: null,
  height: null,
  thumbnail: null,
  localPath: null,
  localUrl: null,
  waveform: null,
  ...over,
});

/**
 * Casos extras da conversa "midia" para o laboratório: álbuns (6 fotos com "+2", 2 e 3 itens),
 * figurinha sem miniatura e com miniatura inválida (o ícone quebrado), foto com miniatura
 * inválida, voz recebida já ouvida e voz própria ouvida pelo destinatário.
 */
function mediaExtras(seed: MockChatSeed, now: number): Message[] {
  const them = { jid: seed.jid, name: seed.displayName };
  const me = { jid: MOCK_OWN_JID, name: "Você" };
  let n = 0;
  const out: Message[] = [];
  const add = (who: { jid: Jid; name: string }, minutesAgo: number, media: Media, status: Message["status"] = "read", reactions: Message["reactions"] = []) =>
    out.push({
      key: { chat: seed.jid, id: `lab-x-${String(++n).padStart(3, "0")}`, fromMe: who.jid === MOCK_OWN_JID },
      sender: who.jid,
      senderName: who.name,
      timestamp: now - Math.round(minutesAgo * 60),
      content: { type: "media", media },
      status,
      quoted: null,
      reactions,
      edited: false,
      starred: false,
      forwarded: "no",
    });
  const pic = (i: number, downloaded: boolean, over: Partial<Media> = {}) => {
    const scene = SCENES[i % SCENES.length]!;
    const [w, h] = i % 3 === 0 ? [1200, 1600] : [1600, 1200];
    return blankMedia({
      width: w,
      height: h,
      size: 180_000 + i * 37_000,
      thumbnail: photoSvg(scene, Math.round(w / 14), Math.round(h / 14), 40 + i),
      localPath: downloaded ? `C:\\Users\\voce\\AppData\\Local\\emberzap\\media\\IMG-ALB-${i}.jpg` : null,
      localUrl: downloaded ? photoSvg(scene, w / 2, h / 2, 40 + i) : null,
      ...over,
    });
  };
  // Álbum de 6 (2×2 com "+2"), parte baixada; a última tem legenda.
  for (let i = 0; i < 6; i++) add(them, 19 - i * 0.3, pic(i, i % 2 === 0, i === 5 ? { caption: "Fotos do passeio de ontem 📸" } : {}), "read", i === 1 ? [{ sender: MOCK_OWN_JID, senderName: "Você", emoji: "😍", ts: now }] : []);
  // Figurinha sem miniatura nem arquivo, e uma com miniatura inválida (bytes que não são imagem).
  add(them, 16, blankMedia({ kind: "sticker", mime: "image/webp", size: 21_000, width: 512, height: 512 }));
  add(them, 15.5, blankMedia({ kind: "sticker", mime: "image/webp", width: 512, height: 512, thumbnail: "data:image/jpeg;base64,AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=" }));
  add(them, 15, blankMedia({ kind: "sticker", mime: "image/webp", width: 512, height: 512, thumbnail: labSticker(3), localUrl: labSticker(3), localPath: "C:\\Users\\voce\\AppData\\Local\\emberzap\\media\\STK-9.webp" }));
  // Foto com miniatura inválida (o caso da captura do usuário) e sem miniatura.
  add(them, 14, blankMedia({ width: 1280, height: 960, size: 936_960, thumbnail: "data:image/jpeg;base64,AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=" }));
  add(me, 13.5, blankMedia({ width: 960, height: 1280, size: 512_000 }));
  // Álbum de 2 e de 3 (próprios).
  add(me, 12, pic(7, true), "read");
  add(me, 11.8, pic(8, true), "read");
  add(them, 11, blankMedia({ kind: "voice", mime: "audio/ogg; codecs=opus", durationSecs: 9, size: 15_000, waveform: Array.from({ length: 64 }, (_, i) => Math.round(20 + 70 * Math.abs(Math.sin(i / 4)))), localPath: "C:\\Users\\voce\\AppData\\Local\\emberzap\\media\\PTT-OUVIDA.ogg" }), "played");
  add(me, 10, blankMedia({ kind: "voice", mime: "audio/ogg; codecs=opus", durationSecs: 21, size: 33_000, waveform: Array.from({ length: 64 }, (_, i) => Math.round(15 + 60 * Math.abs(Math.cos(i / 5)))), localPath: "C:\\Users\\voce\\AppData\\Local\\emberzap\\media\\PTT-MINHA.ogg" }), "played");
  for (let i = 0; i < 3; i++) add(me, 8 - i * 0.2, pic(10 + i, i !== 1), "delivered");
  // Documentos (cartão com "Baixar"/"Abrir"): um não baixado, de nome longo, e um baixado.
  add(them, 6, blankMedia({ kind: "document", mime: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", fileName: "Planilha de gastos do condomínio — novembro de 2026 (versão final).xlsx", size: 8_200 }));
  add(me, 5, blankMedia({ kind: "document", mime: "application/pdf", fileName: "contrato.pdf", size: 482_000, localPath: "C:\\Users\\voce\\Downloads\\contrato.pdf" }), "read");
  // Textos com prévia de link: cartão grande (imagem em cima) e pequeno (miniatura à esquerda).
  const link = (who: typeof them, minutesAgo: number, text: string, linkPreview: Message["linkPreview"]) =>
    out.push({
      key: { chat: seed.jid, id: `lab-x-${String(++n).padStart(3, "0")}`, fromMe: who.jid === MOCK_OWN_JID },
      sender: who.jid,
      senderName: who.name,
      timestamp: now - Math.round(minutesAgo * 60),
      content: { type: "text", text },
      status: "read",
      quoted: null,
      reactions: [],
      edited: false,
      starred: false,
      forwarded: "no",
      linkPreview,
    });
  link(them, 4, "✅ Kit 3 Camisetas Térmicas UV50\n\n🔥 DE R$ 122,90 | POR R$ 64,50 no Pix\n\nhttps://go.promozone.ai/mercadolivre/nHNeq0", {
    url: "https://go.promozone.ai/mercadolivre/nHNeq0",
    title: "3 CAMISAS TÉRMICAS UV50 PRO TREINO",
    description: "Toque para ver a oferta no Mercado Livre",
    domain: "go.promozone.ai",
    thumbnail: null,
    imageUrl: photoSvg("beach", 1000, 1000, 61),
    large: true,
  });
  link(me, 3, "Olha esse guia https://doc.rust-lang.org/book/", {
    url: "https://doc.rust-lang.org/book/",
    title: "The Rust Programming Language",
    description: "by Steve Klabnik, Carol Nichols, and Chris Krycho, with contributions from the Rust Community",
    domain: "doc.rust-lang.org",
    thumbnail: photoSvg("mountain", 200, 200, 62),
    imageUrl: null,
    large: false,
  });
  return out;
}

/** Tempo gasto gerando o histórico de `?n=` (o relatório de desempenho desconta da abertura). */
export let labGenMs = 0;

function messagesOf(jid: Jid): Message[] {
  let list = store.get(jid);
  if (!list) {
    const seed = seedFor(jid);
    const now = Math.floor(Date.now() / 1000);
    list = !seed || seed.script === "empty" ? [] : seed.script === "group" ? groupScript(seed, now) : seed.script === "media" ? [...mediaScript(seed, now), ...mediaExtras(seed, now)] : directScript(seed, now);
    // `?n=5000`: completa com histórico antigo até ter n mensagens (teste de desempenho).
    // `&posts=0.6`: 60% delas viram posts compridos de canal (teste de saltos ao rolar para cima).
    const params = new URLSearchParams(location.search);
    const n = Number(params.get("n") ?? 0);
    if (seed && list.length && n > list.length) {
      const t0 = performance.now();
      list = [...historyScript(seed, list[0]!.timestamp - 3600, n - list.length, Number(params.get("posts") ?? 0)), ...list];
      labGenMs = performance.now() - t0;
      notify(`histórico de ${list.length} mensagens gerado em ${Math.round(labGenMs)} ms`);
    }
    // Algumas favoritas e encaminhadas, para ver a estrela e o rótulo "Encaminhada".
    if (seed?.script === "direct") {
      list = list.map((m) => {
        const t = m.content.type === "text" ? m.content.text : "";
        if (t.startsWith("Esse é o eletricista")) return { ...m, forwarded: "once" };
        if (t.startsWith("Achei esse guia")) return { ...m, forwarded: "many", starred: true };
        if (t.startsWith("Ah, o código do portão")) return { ...m, starred: true };
        return m;
      });
    }
    store.set(jid, list);
  }
  return list;
}

function update(key: MessageKey, f: (m: Message) => Message) {
  const list = messagesOf(key.chat);
  const i = list.findIndex((m) => m.key.id === key.id);
  if (i >= 0) list[i] = f(list[i]!);
  emit({ type: "messagesChanged", chat: key.chat });
}

function pushOwn(chat: Jid, content: Message["content"], quoted: MessageKey | null): Message {
  const list = messagesOf(chat);
  const q = quoted ? list.find((m) => m.key.id === quoted.id) : null;
  const m: Message = {
    key: { chat, id: `lab-${Date.now().toString(36)}-${++seq}`, fromMe: true },
    sender: MOCK_OWN_JID,
    senderName: "Você",
    timestamp: Math.floor(Date.now() / 1000),
    content,
    status: "pending",
    quoted: q ? { id: q.key.id, sender: q.sender, senderName: q.senderName, preview: q.content.type === "text" ? q.content.text : "Mensagem" } : null,
    reactions: [],
    edited: false,
    starred: false,
    forwarded: "no",
  };
  list.push(m);
  emit({ type: "messagesChanged", chat });
  const steps: [number, Message["status"]][] = [
    [700, "sent"],
    [1600, "delivered"],
    [3200, "read"],
  ];
  for (const [ms, status] of steps) setTimeout(() => update(m.key, (x) => ({ ...x, status })), ms);
  return m;
}

const mimeOf = (name: string) => {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  if (["png", "gif", "webp", "bmp"].includes(ext)) return `image/${ext}`;
  if (["jpg", "jpeg"].includes(ext)) return "image/jpeg";
  if (["mp4", "webm"].includes(ext)) return `video/${ext}`;
  return "application/octet-stream";
};

/* ---- áudio ------------------------------------------------------------------------------- */

let playback: PlaybackState = { path: null, positionMs: 0, durationMs: 0, playing: false, speed: 1 };
let playTimer: ReturnType<typeof setInterval> | null = null;

function durationFor(path: string): number {
  for (const list of store.values())
    for (const m of list) if (m.content.type === "media" && m.content.media.localPath === path) return (m.content.media.durationSecs ?? 10) * 1000;
  return 10_000;
}

function tick() {
  if (!playback.playing) return;
  const next = playback.positionMs + 100 * playback.speed;
  playback = next >= playback.durationMs ? { ...playback, positionMs: playback.durationMs, playing: false } : { ...playback, positionMs: next };
  emitAudio({ type: "playback", state: playback });
}

function startTimer() {
  playTimer ??= setInterval(tick, 100);
}

let recTimer: ReturnType<typeof setInterval> | null = null;
let recStart = 0;
let recLevels: number[] = [];

/** Liga uma gravação de mentira (o laboratório usa para mostrar a barra de gravação). */
function startRecordingSim() {
  recStart = Date.now();
  recLevels = [];
  recTimer ??= setInterval(() => {
    const level = Math.min(1, Math.abs(Math.sin(Date.now() / 180)) * 0.7 + Math.random() * 0.3);
    recLevels.push(level);
    emitAudio({ type: "recording", level, elapsedMs: Date.now() - recStart });
  }, 100);
}

const notify = (what: string) => console.info(`[lab] ${what}`);

const labLists: ChatList[] = [
  { id: "l1", name: "Família", color: null, chatCount: 3 },
  { id: "l2", name: "Trabalho", color: null, chatCount: 5 },
];

/** Fixadas por conversa. `?pinned=1` começa com a última mensagem de texto fixada (capturas). */
const labPins = new Map<Jid, PinnedMessage[]>();

function pinsOf(jid: Jid): PinnedMessage[] {
  if (!labPins.has(jid) && new URLSearchParams(location.search).has("pinned")) {
    const last = [...messagesOf(jid)].reverse().find((m) => m.content.type === "text");
    labPins.set(jid, last ? [{ message: last, expiresAt: Date.now() / 1000 + 7 * 86_400 }] : []);
  }
  return labPins.get(jid) ?? [];
}

const labApi: Partial<Api> = {
  account: async () => ({ jid: MOCK_OWN_JID, pushName: "Você" }),
  listPinned: async (jid: Jid) => pinsOf(jid),
  pinMessage: async (key: MessageKey, pinned: boolean, durationSecs: number) => {
    const list = pinsOf(key.chat).filter((p) => p.message.key.id !== key.id);
    const message = messagesOf(key.chat).find((m) => m.key.id === key.id);
    if (pinned && message) list.unshift({ message, expiresAt: Date.now() / 1000 + durationSecs });
    labPins.set(key.chat, list.slice(0, 3));
    emit({ type: "messagesChanged", chat: key.chat });
  },
  messageStickerFavorite: async () => null,
  groupParticipants: async (jid: Jid) => {
    const seen = new Map<Jid, string>();
    for (const m of messagesOf(jid)) if (!m.key.fromMe && m.senderName) seen.set(m.sender, m.senderName);
    // Um membro só com nome de perfil, para a lista mostrar o "~Nome".
    seen.set("5511900002222@s.whatsapp.net", "Tiago Moreira");
    return [...seen].map(([pjid, name], i) => ({ jid: pjid, name, pushName: i === 0 ? "Tiago" : null, saved: i !== seen.size - 1 }));
  },
  getChat: async (jid: Jid): Promise<Chat | null> => {
    const seed = seedFor(jid);
    if (!seed) return null;
    const list = messagesOf(jid);
    return {
      jid,
      kind: seed.kind,
      displayName: seed.displayName,
      lastTs: list[list.length - 1]?.timestamp ?? 0,
      lastPreview: null,
      unread: 0,
      archived: false,
      pinned: seed.script === "group",
      mutedUntil: seed.script === "group" ? Number.MAX_SAFE_INTEGER : null,
      avatarUrl: seed.avatar ? avatarFor(seed.displayName) : null,
      lastMessage: lastMessageOf(list[list.length - 1]),
      disappearingSecs: null,
      lists: [],
    };
  },
  listMessages: async (chat, before, limit) => {
    // `?delay=0` tira a espera simulada do "banco" (mede só a interface).
    await new Promise((r) => setTimeout(r, Number(new URLSearchParams(location.search).get("delay") ?? 60)));
    const list = messagesOf(chat);
    const end = before ? list.findIndex((m) => m.key.id === before.id) : list.length;
    const stop = end < 0 ? list.length : end;
    return structuredClone(list.slice(Math.max(0, stop - limit), stop));
  },
  markRead: async () => undefined,
  subscribePresence: async (jid) => {
    const mode = new URLSearchParams(location.search).get("presence") ?? "offline";
    const lastSeen = Math.floor(new Date().setHours(14, 3, 0, 0) / 1000);
    setTimeout(() => emit({ type: "presence", jid, online: mode === "online", lastSeen: mode === "online" ? null : Math.min(lastSeen, Math.floor(Date.now() / 1000) - 600) }), 150);
  },
  sendText: async (chat, text, quoted) => {
    pushOwn(chat, { type: "text", text }, quoted);
  },
  sendMedia: async (chat, path, kind: MediaKind, caption) => {
    const url = temp.get(path) ?? null;
    pushOwn(
      chat,
      {
        type: "media",
        media: {
          kind,
          mime: mimeOf(path),
          fileName: path.split(/[\\/]/).pop() ?? null,
          size: url ? Math.round((url.length * 3) / 4) : null,
          caption,
          durationSecs: null,
          width: null,
          height: null,
          thumbnail: kind === "image" || kind === "sticker" ? url : null,
          localPath: path,
          localUrl: url,
          waveform: null,
        },
      },
      null,
    );
  },
  downloadMedia: async (key) => {
    const m = messagesOf(key.chat).find((x) => x.key.id === key.id);
    if (!m || m.content.type !== "media") return;
    const media = m.content.media;
    const q = new URLSearchParams(location.search);
    downloads.push(key.id);
    notify(`downloadMedia(${key.id})`);
    // `?dlms=` muda a espera (ex.: 600000 para capturar o anel); `?dlfail=1` faz tudo falhar.
    setTimeout(() => {
      if (media.kind === "video" || media.kind === "gif" || q.get("dlfail") === "1") {
        emit({ type: "mediaFailed", key, message: media.kind === "video" || media.kind === "gif" ? "Simulação: vídeo indisponível no laboratório." : "O arquivo não está mais disponível no servidor." });
        return;
      }
      const ext = media.kind === "voice" || media.kind === "audio" ? "ogg" : media.kind === "sticker" ? "webp" : media.kind === "document" ? "bin" : "jpg";
      const localPath = `C:\\Users\\voce\\AppData\\Local\\emberzap\\media\\${media.fileName ?? `${key.id}.${ext}`}`;
      const seedN = [...key.id].reduce((a, c) => a + c.charCodeAt(0), 0);
      const localUrl =
        media.kind === "image"
          ? (media.thumbnail?.startsWith("data:image/svg") ? media.thumbnail : photoSvg(SCENES[seedN % SCENES.length]!, (media.width ?? 1200) / 2, (media.height ?? 900) / 2, seedN))
          : media.kind === "sticker"
            ? labSticker(seedN)
            : (media.thumbnail ?? "");
      update(key, (x) => (x.content.type === "media" ? { ...x, content: { type: "media", media: { ...x.content.media, localPath, localUrl } } } : x));
      emit({ type: "mediaDownloaded", key, localPath, localUrl });
    }, Number(q.get("dlms") ?? 1400));
  },
  react: async (key, emoji) => {
    update(key, (m) => {
      const others = m.reactions.filter((r) => r.sender !== MOCK_OWN_JID);
      return { ...m, reactions: emoji ? [...others, { sender: MOCK_OWN_JID, senderName: "Você", emoji, ts: Math.floor(Date.now() / 1000) }] : others };
    });
  },
  revoke: async (key) => update(key, (m) => ({ ...m, content: { type: "revoked" }, reactions: [] })),
  edit: async (key, text) => update(key, (m) => ({ ...m, content: { type: "text", text }, edited: true })),
  setTyping: async (chat, typing) => notify(`setTyping(${chat}, ${typing})`),
  openPath: async (path) => notify(`openPath(${path})`),
  revealPath: async (path) => notify(`revealPath(${path})`),
  saveTemp: async (fileName, b64) => {
    const path = `C:\\Users\\voce\\AppData\\Local\\Temp\\emberzap\\${Date.now()}-${fileName}`;
    temp.set(path, `data:${mimeOf(fileName)};base64,${b64}`);
    return path;
  },
  voiceStart: async () => startRecordingSim(),
  voiceStop: async (chat) => {
    if (recTimer) clearInterval(recTimer);
    recTimer = null;
    const secs = Math.max(1, Math.round((Date.now() - recStart) / 1000));
    if (!chat) return null;
    const path = `C:\\Users\\voce\\AppData\\Local\\Temp\\emberzap\\voz-${Date.now()}.ogg`;
    const waveform = Array.from({ length: 64 }, (_, i) => Math.round((recLevels[Math.floor((i * recLevels.length) / 64)] ?? 0.3) * 100));
    pushOwn(chat, { type: "media", media: { kind: "voice", mime: "audio/ogg", fileName: null, size: secs * 1800, caption: null, durationSecs: secs, width: null, height: null, thumbnail: null, localPath: path, localUrl: null, waveform } }, null);
    return { path, durationSecs: secs, waveform };
  },
  audioPlay: async (path) => {
    playback = { path, positionMs: 0, durationMs: durationFor(path), playing: true, speed: playback.speed };
    emitAudio({ type: "playback", state: playback });
    startTimer();
  },
  audioToggle: async () => {
    playback = { ...playback, playing: !playback.playing };
    emitAudio({ type: "playback", state: playback });
  },
  audioStop: async () => {
    playback = { ...playback, playing: false, positionMs: 0 };
    emitAudio({ type: "playback", state: playback });
  },
  audioSeek: async (positionMs) => {
    playback = { ...playback, positionMs };
    emitAudio({ type: "playback", state: playback });
  },
  audioSpeed: async (speed) => {
    playback = { ...playback, speed };
    emitAudio({ type: "playback", state: playback });
  },
  audioState: async () => playback,
  getSettings: async () => DEFAULT_SETTINGS,
  listChats: async () => (await Promise.all(Object.values(LAB_CHATS).map((c) => labApi.getChat!(c.jid)))).filter((c): c is Chat => !!c),
  starMessages: async (keys, starred) => keys.forEach((k) => update(k, (m) => ({ ...m, starred }))),
  listStarred: async (chat) => structuredClone((chat ? messagesOf(chat) : [...store.values()].flat()).filter((m) => m.starred)),
  forwardMessages: async (keys, toChats) => notify(`forwardMessages(${keys.length} → ${toChats.join(", ")})`),
  listGroupMembers: async () =>
    Object.values(LAB_CHATS)
      .filter((c) => c.kind === "group")
      .map((c) => ({ chat: c.jid, names: ["Ana Souza", "Bruno Lima", "Carla Dias", "~Duda", "+55 11 99999-0000"] })),
  getMessageInfo: async (key) => {
    const m = messagesOf(key.chat).find((x) => x.key.id === key.id);
    const group = key.chat.endsWith("@g.us");
    const ts = m?.timestamp ?? Math.floor(Date.now() / 1000);
    const people = group
      ? [
          { jid: "5511991112233@s.whatsapp.net", name: "Ana Souza", saved: true },
          { jid: "5521992223344@s.whatsapp.net", name: "Duda", saved: false },
          { jid: "5531993334455@s.whatsapp.net", name: "Bruno Lima", saved: true },
        ]
      : [{ jid: key.chat, name: seedFor(key.chat)?.displayName ?? "Contato", saved: true }];
    return {
      group,
      recipients: people.map((p, i) => ({ ...p, avatarUrl: null, deliveredAt: ts + 3 + i, readAt: i < 2 ? ts + 90 + i * 30 : null, playedAt: null })),
      expected: group ? 5 : 1,
    };
  },
  deleteForMe: async (keys) => {
    for (const k of keys) {
      const list = messagesOf(k.chat);
      const i = list.findIndex((m) => m.key.id === k.id);
      if (i >= 0) list.splice(i, 1);
    }
    if (keys[0]) emit({ type: "messagesChanged", chat: keys[0].chat });
  },
  exportChat: async (chat, format, path, includeMedia) => {
    notify(`exportChat(${chat}, ${format}, ${path}, mídia=${includeMedia})`);
    return includeMedia ? path.replace(/\.[a-z]+$/i, ".zip") : path;
  },
  reportChat: async (chat, block) => notify(`reportChat(${chat}, bloquear=${block})`),
  getBlocklist: async () => [],
  listChatLists: async () => labLists.map((l) => ({ ...l })),
  createChatList: async (name, color) => {
    const l = { id: `l${labLists.length + 1}`, name, color, chatCount: 0 };
    labLists.push(l);
    return l;
  },
  setChatInList: async (chat, listId, inList) => notify(`setChatInList(${chat}, ${listId}, ${inList})`),
};

function lastMessageOf(m: Message | undefined): LastMessage | null {
  if (!m) return null;
  const c = m.content;
  const base = { fromMe: m.key.fromMe, senderName: m.key.fromMe ? "Você" : (m.senderName.split(" ")[0] ?? m.senderName), senderSaved: true, status: m.status };
  switch (c.type) {
    case "text":
      return { ...base, kind: "text", text: c.text.replace(/\s+/g, " "), durationSecs: null };
    case "media":
      return { ...base, kind: c.media.kind, text: c.media.caption ?? (c.media.kind === "document" ? c.media.fileName : null), durationSecs: c.media.durationSecs };
    case "location":
      return { ...base, kind: "location", text: c.name, durationSecs: null };
    case "contactCard":
      return { ...base, kind: "contactCard", text: c.displayName, durationSecs: null };
    case "system":
      return { ...base, kind: "system", text: c.text, durationSecs: null };
    case "revoked":
      return { ...base, kind: "revoked", text: null, durationSecs: null };
    case "unsupported":
      return { ...base, kind: "unsupported", text: c.what, durationSecs: null };
  }
}

function avatarFor(name: string): string {
  const h = [...name].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7);
  const hue = h % 360;
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue} 60% 62%)"/><stop offset="1" stop-color="hsl(${(hue + 40) % 360} 55% 42%)"/></linearGradient></defs><rect width="96" height="96" fill="url(#g)"/><circle cx="48" cy="38" r="17" fill="#fff" opacity=".9"/><path d="M16 92c4-20 18-30 32-30s28 10 32 30z" fill="#fff" opacity=".9"/></svg>`,
  );
}

export const labBackend: Partial<ChatBackend> = {
  api: new Proxy(labApi as Api, {
    get: (target, prop: string) => target[prop as keyof Api] ?? (async () => notify(`${prop}() não simulado`)),
  }),
  // Um invólucro por inscrição: o mesmo manipulador inscrito duas vezes (StrictMode) não pode
  // ser removido pela desinscrição atrasada da primeira.
  onBackendEvent: async (handler) => {
    const h = (e: BackendEvent) => handler(e);
    backendListeners.add(h);
    return () => void backendListeners.delete(h);
  },
  onAudioEvent: async (handler) => {
    const h = (e: AudioEvent) => handler(e);
    audioListeners.add(h);
    return () => void audioListeners.delete(h);
  },
  native: false,
};

/** Mensagem recebida de mentira, como se tivesse chegado do celular. */
export function simulateIncoming(chat: Jid, text: string) {
  const seed = seedFor(chat);
  const list = messagesOf(chat);
  const sender = seed?.kind === "group" ? { jid: "5521992223344@s.whatsapp.net", name: "Bruno Lima" } : { jid: chat, name: seed?.displayName ?? chat };
  list.push({
    key: { chat, id: `lab-in-${Date.now().toString(36)}-${++seq}`, fromMe: false },
    sender: sender.jid,
    senderName: sender.name,
    timestamp: Math.floor(Date.now() / 1000),
    content: { type: "text", text },
    status: "read",
    quoted: null,
    reactions: [],
    edited: false,
    starred: false,
    forwarded: "no",
  });
  emit({ type: "messagesChanged", chat });
}

/** Eventos de "digitando…" para o laboratório mostrar o cabeçalho ativo. */
export function simulateActivity(chat: Jid, participants: Jid[], activity: "typing" | "recording") {
  const fire = () => participants.forEach((participant) => emit({ type: "activity", chat, participant, activity }));
  fire();
  setInterval(fire, 4000);
}

export { startRecordingSim };
