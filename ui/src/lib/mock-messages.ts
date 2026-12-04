// Mensagens de exemplo usadas pelo backend simulado (`mock.ts`) e pelo laboratório do painel da
// conversa (`chat/lab.tsx`). Cobre todos os tipos de `MessageContent` e de `MediaKind`, todos os
// status, citações, reações, edição, mensagens apagadas e de sistema, em vários dias. Imagens e
// avatares são SVG gerado aqui, como data URL — nada externo.
import type { Jid, Media, MediaKind, Message, MessageContent, MessageStatus, Quoted, Reaction } from "./types";

export interface MockChatSeed {
  jid: Jid;
  kind: "direct" | "group";
  displayName: string;
}

/** JID da conta nas mensagens simuladas ("Você"). */
/** Mesmo JID da conta do backend simulado da casca (`mock.ts`). */
export const MOCK_OWN_JID = "5511999990000@s.whatsapp.net";
export const MOCK_OWN_NAME = "Você";

/* ---------------------------------------------------------------------------------------------
   Imagens geradas
   --------------------------------------------------------------------------------------------- */

export const svgUrl = (svg: string) => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;

function hash(s: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193) >>> 0;
  return h;
}

function rand(seed: number) {
  let x = seed || 1;
  return () => {
    x ^= x << 13;
    x ^= x >>> 17;
    x ^= x << 5;
    return ((x >>> 0) % 10_000) / 10_000;
  };
}

const AVATAR_COLORS = ["#00a884", "#53bdeb", "#fc9775", "#a281f0", "#ff72a1", "#ffd279", "#35cd96", "#7f66ff"];

/** Avatar com iniciais sobre degradê. */
export function avatarSvg(name: string): string {
  const h = hash(name);
  const a = AVATAR_COLORS[h % AVATAR_COLORS.length]!;
  const b = AVATAR_COLORS[(h >>> 4) % AVATAR_COLORS.length]!;
  const letters = name
    .replace(/[^\p{L} ]/gu, "")
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((w) => w[0]!.toUpperCase())
    .join("");
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs><rect width="96" height="96" fill="url(#g)"/><text x="48" y="60" font-family="Segoe UI, sans-serif" font-size="36" font-weight="600" fill="#fff" text-anchor="middle">${letters}</text></svg>`,
  );
}

type Scene = "beach" | "mountain" | "city" | "food" | "pet" | "sunset" | "doc" | "party";

/** "Foto" vetorial: céu, sol e relevo, com paleta por cena. */
export function photoSvg(scene: Scene, w: number, h: number, seed = 1): string {
  const r = rand(seed * 7919 + w);
  const palettes: Record<Scene, [string, string, string, string]> = {
    beach: ["#5ec5f2", "#bde9ff", "#f2d39b", "#1f8fb8"],
    mountain: ["#6b8fd6", "#c9d7f5", "#3d5a80", "#98c1d9"],
    city: ["#1b2a4a", "#4b5d8a", "#0e1628", "#f6c453"],
    food: ["#f4a261", "#ffe8cc", "#e76f51", "#2a9d8f"],
    pet: ["#d9c3a5", "#f7efe5", "#8d6e53", "#3b2f2f"],
    sunset: ["#ff7e5f", "#feb47b", "#6a3d6b", "#2d1e3e"],
    doc: ["#ffffff", "#f1f3f4", "#c7ccd1", "#5f6b73"],
    party: ["#7b2ff7", "#f107a3", "#ffd166", "#06d6a0"],
  };
  const [sky, sky2, land, accent] = palettes[scene];
  const hills = Array.from({ length: 3 }, (_, i) => {
    const y = h * (0.55 + i * 0.12);
    const pts = Array.from({ length: 7 }, (_, k) => `${(w * k) / 6},${y - r() * h * 0.18}`).join(" L");
    return `<path d="M0,${h} L${pts} L${w},${h} Z" fill="${i === 2 ? land : accent}" opacity="${0.55 + i * 0.2}"/>`;
  }).join("");
  const extra =
    scene === "city"
      ? Array.from({ length: 9 }, (_, i) => {
          const bw = w / 10;
          const bh = h * (0.25 + r() * 0.45);
          return `<rect x="${i * bw * 1.1}" y="${h - bh}" width="${bw}" height="${bh}" fill="#111a2e"/><rect x="${i * bw * 1.1 + bw * 0.3}" y="${h - bh + 10}" width="${bw * 0.15}" height="${bw * 0.15}" fill="${accent}"/>`;
        }).join("")
      : scene === "food"
        ? `<ellipse cx="${w / 2}" cy="${h * 0.62}" rx="${w * 0.34}" ry="${h * 0.22}" fill="#fff"/><ellipse cx="${w / 2}" cy="${h * 0.6}" rx="${w * 0.24}" ry="${h * 0.14}" fill="${land}"/><circle cx="${w * 0.45}" cy="${h * 0.57}" r="${h * 0.04}" fill="${accent}"/><circle cx="${w * 0.56}" cy="${h * 0.62}" r="${h * 0.035}" fill="#ffd166"/>`
        : scene === "pet"
          ? `<ellipse cx="${w / 2}" cy="${h * 0.66}" rx="${w * 0.22}" ry="${h * 0.2}" fill="${land}"/><circle cx="${w / 2}" cy="${h * 0.42}" r="${h * 0.15}" fill="${land}"/><path d="M${w / 2 - h * 0.13},${h * 0.32} l${h * 0.04},-${h * 0.12} l${h * 0.06},${h * 0.08}Z M${w / 2 + h * 0.13},${h * 0.32} l-${h * 0.04},-${h * 0.12} l-${h * 0.06},${h * 0.08}Z" fill="${land}"/><circle cx="${w / 2 - h * 0.05}" cy="${h * 0.41}" r="${h * 0.017}" fill="${accent}"/><circle cx="${w / 2 + h * 0.05}" cy="${h * 0.41}" r="${h * 0.017}" fill="${accent}"/>`
          : scene === "party"
            ? Array.from({ length: 40 }, () => `<rect x="${r() * w}" y="${r() * h}" width="${6 + r() * 8}" height="${3 + r() * 4}" fill="${[sky2, land, accent, "#fff"][Math.floor(r() * 4)]}" transform="rotate(${r() * 180} ${r() * w} ${r() * h})"/>`).join("")
            : scene === "doc"
              ? Array.from({ length: 14 }, (_, i) => `<rect x="${w * 0.1}" y="${h * 0.12 + i * h * 0.055}" width="${w * (0.5 + r() * 0.3)}" height="${h * 0.018}" rx="2" fill="${i === 0 ? accent : land}"/>`).join("")
              : "";
  const sun = scene === "doc" || scene === "city" ? "" : `<circle cx="${w * (0.2 + r() * 0.6)}" cy="${h * 0.28}" r="${Math.min(w, h) * 0.09}" fill="#fff6d5" opacity="0.9"/>`;
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${sky}"/><stop offset="1" stop-color="${sky2}"/></linearGradient></defs><rect width="${w}" height="${h}" fill="url(#s)"/>${sun}${scene === "doc" || scene === "party" ? "" : hills}${extra}</svg>`,
  );
}

function stickerSvg(seed: number): string {
  const faces = ["😺", "🦊", "🐸", "🐼"];
  const face = faces[seed % faces.length]!;
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 160"><circle cx="80" cy="80" r="70" fill="#fff" stroke="#00000022" stroke-width="2"/><text x="80" y="104" font-size="76" text-anchor="middle" font-family="Segoe UI Emoji, Apple Color Emoji, Noto Color Emoji">${face}</text><text x="80" y="146" font-size="18" font-weight="700" text-anchor="middle" fill="#ff4f7b" font-family="Segoe UI, sans-serif">${["valeu!", "bom dia", "kkkk", "partiu"][seed % 4]}</text></svg>`,
  );
}

function waveform(seed: number): number[] {
  const r = rand(seed * 104729);
  let v = 30;
  return Array.from({ length: 64 }, (_, i) => {
    v = Math.max(5, Math.min(100, v + (r() - 0.5) * 45));
    const envelope = Math.sin((Math.PI * (i + 2)) / 68);
    return Math.round(v * (0.35 + 0.65 * envelope));
  });
}

/* ---------------------------------------------------------------------------------------------
   Montagem
   --------------------------------------------------------------------------------------------- */

interface Person {
  jid: Jid;
  name: string;
}

const ME: Person = { jid: MOCK_OWN_JID, name: MOCK_OWN_NAME };

const GROUP_PEOPLE: Person[] = [
  { jid: "5511991112233@s.whatsapp.net", name: "Ana Souza" },
  { jid: "5521992223344@s.whatsapp.net", name: "Bruno Lima" },
  { jid: "5531993334455@s.whatsapp.net", name: "Carla Mendes" },
  { jid: "5541994445566@s.whatsapp.net", name: "Diego Rocha" },
  { jid: "5551995556677@s.whatsapp.net", name: "Elisa Martins" },
];

const mediaPath = (name: string) => `C:\\Users\\voce\\Downloads\\emberzap\\${name}`;

function media(kind: MediaKind, over: Partial<Media> = {}): Media {
  const mime: Record<MediaKind, string> = {
    image: "image/jpeg",
    video: "video/mp4",
    gif: "video/mp4",
    audio: "audio/mpeg",
    voice: "audio/ogg; codecs=opus",
    document: "application/pdf",
    sticker: "image/webp",
  };
  return {
    kind,
    mime: mime[kind],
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
  };
}

function photo(scene: Scene, w: number, h: number, seed: number, downloaded: boolean, over: Partial<Media> = {}): Media {
  const tw = Math.round(w / 12);
  const th = Math.round(h / 12);
  const name = `IMG-2026${String(1000 + seed).slice(-4)}-WA${String(seed).padStart(4, "0")}.jpg`;
  return media("image", {
    width: w,
    height: h,
    size: Math.round(w * h * 0.32),
    thumbnail: photoSvg(scene, tw, th, seed),
    localPath: downloaded ? mediaPath(name) : null,
    localUrl: downloaded ? photoSvg(scene, w / 2, h / 2, seed) : null,
    ...over,
  });
}

class Builder {
  readonly list: Message[] = [];
  private n = 0;

  constructor(
    private readonly chat: Jid,
    private readonly prefix: string,
    private readonly now: number,
  ) {}

  /** Horário: `daysAgo` dias atrás, às hh:mm; hoje nunca passa de agora. */
  at(daysAgo: number, hh: number, mm: number): number {
    const d = new Date(this.now * 1000);
    d.setDate(d.getDate() - daysAgo);
    d.setHours(hh, mm, Math.floor((this.n * 7) % 60), 0);
    const ts = Math.floor(d.getTime() / 1000);
    return daysAgo === 0 ? Math.min(ts, this.now - 60) : ts;
  }

  /** Minutos antes de agora (para o fim da conversa de hoje). */
  ago(minutes: number): number {
    return this.now - Math.round(minutes * 60);
  }

  add(
    from: Person,
    ts: number,
    content: MessageContent,
    opts: { status?: MessageStatus; quote?: Message; reactions?: [Person, string][]; edited?: boolean } = {},
  ): Message {
    const fromMe = from.jid === ME.jid;
    const id = `${this.prefix}-${String(++this.n).padStart(4, "0")}`;
    const quoted: Quoted | null = opts.quote
      ? { id: opts.quote.key.id, sender: opts.quote.sender, senderName: opts.quote.senderName, preview: previewText(opts.quote) }
      : null;
    const reactions: Reaction[] = (opts.reactions ?? []).map(([who, emoji], i) => ({ sender: who.jid, senderName: who.name, emoji, ts: ts + 30 + i * 11 }));
    const m: Message = {
      key: { chat: this.chat, id, fromMe },
      sender: from.jid,
      senderName: from.name,
      timestamp: ts,
      content,
      status: opts.status ?? "read",
      quoted,
      reactions,
      edited: opts.edited ?? false,
      starred: false,
      forwarded: "no",
    };
    this.list.push(m);
    return m;
  }

  text(from: Person, ts: number, text: string, opts?: Parameters<Builder["add"]>[3]) {
    return this.add(from, ts, { type: "text", text }, opts);
  }

  system(ts: number, text: string) {
    return this.add({ jid: this.chat, name: "" }, ts, { type: "system", text });
  }

  sorted(): Message[] {
    return [...this.list].sort((a, b) => a.timestamp - b.timestamp);
  }
}

/** Prévia da citação no mesmo formato do backend real (`MessageContent::preview` do núcleo), que
 *  a interface converte em ícone + texto. */
function previewText(m: Message): string {
  const c = m.content;
  switch (c.type) {
    case "text":
      return c.text;
    case "media": {
      const label: Record<MediaKind, string> = { image: "📷 Foto", video: "🎥 Vídeo", gif: "GIF", audio: "🎵 Áudio", voice: "🎤 Mensagem de voz", document: "📄 Documento", sticker: "Figurinha" };
      if (c.media.caption) return `${label[c.media.kind]}: ${c.media.caption}`;
      return c.media.kind === "document" ? `📄 ${c.media.fileName ?? "Documento"}` : label[c.media.kind];
    }
    case "location":
      return `📍 ${c.name ?? "Localização"}`;
    case "contactCard":
      return `👤 ${c.displayName}`;
    default:
      return "Mensagem";
  }
}

const FILLER_THEM = [
  "Bom dia! Tudo certo por aí?",
  "Viu o jogo ontem? Que virada 😱",
  "Tô saindo do trabalho agora",
  "Me lembra de te devolver o livro",
  "Hahaha verdade",
  "Pode ser no sábado à tarde?",
  "Chegou aqui, obrigado!",
  "Vou ver e te falo",
  "Tá chovendo muito aí também?",
  "Mandei o comprovante por e-mail",
  "Que saudade de vocês ❤️",
  "Combinado então 👍",
  "Esqueci completamente, foi mal 🙈",
  "Você conhece algum eletricista bom?",
  "Sim sim, pode deixar",
];

const FILLER_ME = [
  "Tudo ótimo, e você?",
  "Vi sim! Inacreditável",
  "Beleza, me avisa quando chegar",
  "Kkkkk",
  "Sábado fica perfeito",
  "Por nada!",
  "Sem pressa",
  "Aqui tá garoando só",
  "Recebi, valeu",
  "Também! Precisamos marcar algo",
  "Fechado ✅",
  "Tranquilo, acontece",
  "Conheço, vou te passar o contato",
  "Show",
];

/** Histórico antigo para a paginação ter o que buscar: semanas a meses atrás. */
function filler(b: Builder, other: Person[], fromDays: number, toDays: number, count: number, seed: number) {
  const r = rand(seed);
  // Conversas em rajadas: alguns dias com 2–6 mensagens seguidas, como na vida real.
  const bursts = Math.max(1, Math.round(count / 4));
  let made = 0;
  for (let k = 0; k < bursts && made < count; k++) {
    const day = Math.round(fromDays - ((fromDays - toDays) * k) / bursts);
    let minute = (8 + Math.floor(r() * 13)) * 60 + Math.floor(r() * 60);
    const size = Math.min(count - made, 2 + Math.floor(r() * 5));
    let mine = r() < 0.5;
    for (let i = 0; i < size; i++) {
      if (r() < 0.55) mine = !mine;
      const who = mine ? ME : other[Math.floor(r() * other.length)]!;
      const bank = mine ? FILLER_ME : FILLER_THEM;
      b.text(who, b.at(day, Math.floor(minute / 60) % 24, minute % 60), bank[Math.floor(r() * bank.length)]!);
      minute += 1 + Math.floor(r() * 6);
      made++;
    }
  }
}

const VCARD = (name: string, phone: string) => `BEGIN:VCARD\nVERSION:3.0\nFN:${name}\nTEL;type=CELL;waid=${phone.replace(/\D/g, "")}:${phone}\nEND:VCARD`;

/* ---------------------------------------------------------------------------------------------
   Roteiros
   --------------------------------------------------------------------------------------------- */

/** Conversa direta com tudo: formatação, todos os status, citações, reações, mídia, cartões. */
export function directScript(chat: MockChatSeed, now: number): Message[] {
  const them: Person = { jid: chat.jid, name: chat.displayName };
  const b = new Builder(chat.jid, `d${hash(chat.jid) % 9973}`, now);
  const s = hash(chat.jid);

  b.system(b.at(400, 9, 0), "As mensagens e as ligações são protegidas com a criptografia de ponta a ponta. Ninguém fora desta conversa pode ler ou ouvir o que é enviado.");
  b.text(them, b.at(322, 0, 2), "Feliz ano novo!! 🎆🥂 Que 2026 seja incrível pra você");
  b.text(ME, b.at(322, 0, 9), "Feliz ano novo! Muita saúde e paz pra vocês ❤️");
  b.add(them, b.at(320, 14, 30), { type: "contactCard", displayName: "Marcos Eletricista", vcard: VCARD("Marcos Eletricista", "+55 11 97777-1234") });
  b.text(them, b.at(320, 14, 31), "Esse é o eletricista que te falei, muito bom e cobra justo");
  filler(b, [them], 300, 9, 110, s);

  // Semana passada
  const plan = b.text(them, b.at(6, 19, 12), "Bora marcar aquele churrasco? Tô pensando no domingo dia 23");
  b.text(ME, b.at(6, 19, 20), "*Bora!* Domingo tá ótimo pra mim", { quote: plan, reactions: [[them, "🔥"]] });
  b.add(them, b.at(6, 19, 25), { type: "location", latitude: -23.587416, longitude: -46.657634, name: "Parque Ibirapuera — Portão 3" });
  b.text(them, b.at(6, 19, 25), "Que tal aqui? Tem churrasqueira perto do lago");
  b.add(ME, b.at(5, 10, 3), {
    type: "media",
    media: media("document", { fileName: "Lista de compras - churrasco.pdf", size: 184_320, thumbnail: photoSvg("doc", 60, 80, 3), localPath: mediaPath("Lista de compras - churrasco.pdf") }),
  });
  b.text(them, b.at(5, 10, 9), "Perfeito, imprimo e levo");
  b.add(them, b.at(3, 21, 40), { type: "unsupported", what: "enquete" });

  // Ontem
  b.add(them, b.at(1, 8, 15), { type: "media", media: media("voice", { durationSecs: 23, size: 41_000, waveform: waveform(s + 1) }) });
  b.add(ME, b.at(1, 8, 30), {
    type: "media",
    media: media("voice", { durationSecs: 9, size: 16_400, waveform: waveform(s + 2), localPath: mediaPath("PTT-20261117-WA0004.ogg") }),
  }, { status: "played" });
  const pic = b.add(them, b.at(1, 12, 47), { type: "media", media: photo("food", 1200, 900, s % 97, true, { caption: "Testei a receita da sua mãe 😋" }) }, { reactions: [[ME, "😍"]] });
  b.text(ME, b.at(1, 12, 52), "Ficou *lindo*! Ela vai ficar orgulhosa", { quote: pic });
  b.text(
    them,
    b.at(1, 18, 4),
    "Pra domingo eu levo:\n- carvão\n- _pão de alho_\n- ~refri~ suco natural\n\nVocê fica com:\n1. carne\n2. gelo\n3. a caixinha de som 🔊",
  );
  b.text(ME, b.at(1, 18, 10), "> Você fica com: carne, gelo e caixinha\nFechado, deixa comigo");
  b.text(them, b.at(1, 18, 12), "Ah, o código do portão do estacionamento é `4821#`");
  b.text(ME, b.at(1, 22, 30), "Achei esse guia: https://pt.wikipedia.org/wiki/Churrasco e também www.receitas.com.br/picanha.");

  // Hoje
  b.text(them, b.ago(190), "Bom dia! ☀️");
  b.text(them, b.ago(189), "Conseguiu ver a previsão do tempo pra domingo?");
  b.text(ME, b.ago(150), "Bom dia! Vai fazer sol, 28 °C 🌞", { status: "read" });
  b.add(them, b.ago(140), { type: "revoked" });
  b.text(them, b.ago(139), "Mandei errado, era pro grupo da família 😅");
  b.text(ME, b.ago(130), "😂");
  b.text(ME, b.ago(129), "Acontece nas melhores famílias", { status: "read", edited: true });
  b.add(ME, b.ago(100), { type: "revoked" }, { status: "read" });
  const q = b.text(them, b.ago(60), "Você vai querer que eu passe aí pra te buscar?");
  b.add(them, b.ago(59), { type: "media", media: media("sticker", { thumbnail: stickerSvg(s), localUrl: stickerSvg(s), localPath: mediaPath("STK-1.webp") }) });
  b.text(ME, b.ago(40), "Se não for atrapalhar, quero sim! 🙏", { quote: q, status: "read", reactions: [[them, "❤️"]] });
  b.text(ME, b.ago(25), "Umas 11h tá bom?", { status: "delivered" });
  b.add(ME, b.ago(12), { type: "media", media: photo("sunset", 900, 1200, s % 89, true, { caption: "Vista daqui de casa agora" }) }, { status: "delivered" });
  b.text(ME, b.ago(8), "👍🏽❤️", { status: "sent" });
  b.text(ME, b.ago(3), "Vou levar também o violão, se der", { status: "pending" });
  b.text(ME, b.ago(2), "E aquela cadeira de praia", { status: "failed" });
  b.text(ME, b.ago(1.5), "Na verdade 10h50, pode ser?", { status: "read", edited: true });
  return b.sorted();
}

/** Conversa direta com foco em mídia: fotos baixadas ou não, vídeo, GIF, áudio, documentos. */
export function mediaScript(chat: MockChatSeed, now: number): Message[] {
  const them: Person = { jid: chat.jid, name: chat.displayName };
  const b = new Builder(chat.jid, `m${hash(chat.jid) % 9973}`, now);
  const s = hash(chat.jid);
  filler(b, [them], 160, 8, 100, s + 5);

  b.text(them, b.at(7, 20, 1), "Te mandando as fotos da viagem! 🏖️");
  b.add(them, b.at(7, 20, 2), { type: "media", media: photo("beach", 1600, 1200, 11, true) }, { reactions: [[ME, "😍"]] });
  b.add(them, b.at(7, 20, 2), { type: "media", media: photo("mountain", 1200, 1600, 12, true, { caption: "Trilha do segundo dia, *8 km* subindo 🥵" }) });
  b.add(them, b.at(7, 20, 3), { type: "media", media: photo("city", 1600, 900, 13, false) });
  b.add(them, b.at(7, 20, 3), { type: "media", media: photo("pet", 1080, 1080, 14, false, { caption: "E o Thor esperando a gente voltar" }) });
  b.text(ME, b.at(7, 20, 30), "Que lugar lindo!!! Onde é a da trilha?");
  b.add(them, b.at(2, 11, 4), {
    type: "media",
    media: media("video", { durationSecs: 47, width: 1280, height: 720, size: 8_912_384, thumbnail: photoSvg("beach", 128, 72, 21) }),
  });
  b.add(them, b.at(2, 11, 5), { type: "media", media: media("gif", { durationSecs: 3, width: 480, height: 270, size: 512_000, thumbnail: photoSvg("party", 96, 54, 22) }) });
  b.add(ME, b.at(2, 11, 10), {
    type: "media",
    media: media("audio", { fileName: "Trilha sonora da viagem.mp3", durationSecs: 214, size: 5_242_880, localPath: mediaPath("Trilha sonora da viagem.mp3") }),
  });

  b.add(them, b.at(1, 9, 30), { type: "media", media: media("document", { fileName: "Roteiro_viagem_final.docx", size: 48_640 }) });
  b.add(them, b.at(1, 9, 31), {
    type: "media",
    media: media("document", { fileName: "Orçamento.xlsx", size: 22_118, mime: "application/vnd.ms-excel", caption: "Planilha com os gastos divididos" }),
  });
  b.add(ME, b.at(1, 9, 50), { type: "media", media: media("document", { fileName: "fotos-originais.zip", size: 734_003_200, localPath: mediaPath("fotos-originais.zip") }) });

  b.add(them, b.ago(80), { type: "media", media: media("voice", { durationSecs: 48, size: 82_000, waveform: waveform(s + 7) }) });
  b.add(ME, b.ago(70), {
    type: "media",
    media: media("voice", { durationSecs: 14, size: 24_000, waveform: null, localPath: mediaPath("PTT-20261118-WA0002.ogg") }),
  }, { status: "delivered" });
  b.add(them, b.ago(20), { type: "media", media: media("sticker", { thumbnail: stickerSvg(s + 2) }) });
  b.add(ME, b.ago(5), { type: "media", media: photo("food", 1080, 1350, 31, true, { caption: "Jantar de hoje" }) }, { status: "sent" });
  return b.sorted();
}

/** Grupo com vários remetentes, sistema, citações cruzadas e reações de muita gente. */
export function groupScript(chat: MockChatSeed, now: number): Message[] {
  const [ana, bruno, carla, diego, elisa] = GROUP_PEOPLE as [Person, Person, Person, Person, Person];
  const b = new Builder(chat.jid, `g${hash(chat.jid) % 9973}`, now);
  const s = hash(chat.jid);

  b.system(b.at(380, 10, 0), `Você criou o grupo "${chat.displayName}"`);
  b.system(b.at(380, 10, 1), "Você adicionou Ana Souza, Bruno Lima e Carla Mendes");
  b.text(ana, b.at(380, 10, 5), "Eba, grupo novo! 🎉");
  b.system(b.at(200, 15, 0), "Ana Souza adicionou Diego Rocha");
  filler(b, [ana, bruno, carla, diego], 190, 10, 120, s + 3);
  b.system(b.at(9, 9, 0), "Carla Mendes mudou a descrição do grupo");
  b.system(b.at(8, 18, 0), "Diego Rocha adicionou Elisa Martins");
  b.text(elisa, b.at(8, 18, 2), "Oi gente! Obrigada por me adicionarem 😊", { reactions: [[ana, "👋"], [bruno, "👋"], [ME, "❤️"]] });

  // Semana passada
  b.text(bruno, b.at(5, 20, 0), "Pessoal, *reunião de condomínio* quinta às 19h. Quem vai?");
  b.text(carla, b.at(5, 20, 3), "Eu vou");
  b.text(diego, b.at(5, 20, 4), "Não consigo, tenho aula 😕");
  b.add(ana, b.at(5, 20, 10), { type: "unsupported", what: "enquete" });
  b.add(bruno, b.at(4, 9, 15), {
    type: "media",
    media: media("document", { fileName: "Ata da reunião - outubro.pdf", size: 1_572_864, thumbnail: photoSvg("doc", 60, 80, 8) }),
  });

  // Ontem
  const pizza = b.text(ana, b.at(1, 19, 30), "Alguém topa pizza hoje? 🍕");
  b.text(bruno, b.at(1, 19, 31), "Eu!!!");
  b.text(bruno, b.at(1, 19, 31), "Mas só se for de calabresa");
  b.text(carla, b.at(1, 19, 33), "Tô dentro, mas chego 20h30", { quote: pizza });
  b.add(diego, b.at(1, 19, 40), { type: "media", media: media("voice", { durationSecs: 31, size: 52_000, waveform: waveform(s + 9) }) });
  b.text(ME, b.at(1, 19, 45), "Vou também! Levo o refri", { reactions: [[ana, "👍"], [bruno, "👍"], [carla, "👍"], [diego, "😂"]] });
  b.add(ana, b.at(1, 21, 50), { type: "media", media: photo("party", 1600, 1067, 41, true, { caption: "Melhor noite! 🥳" }) }, {
    reactions: [[bruno, "❤️"], [carla, "❤️"], [ME, "❤️"], [elisa, "😍"], [diego, "🔥"]],
  });
  b.add(carla, b.at(1, 22, 10), { type: "location", latitude: -22.970722, longitude: -43.182365, name: null });
  b.text(carla, b.at(1, 22, 10), "Esqueci meu casaco aí, alguém pega pra mim?");

  // Hoje
  b.text(elisa, b.ago(200), "Bom dia, grupo! ☕");
  b.add(bruno, b.ago(180), { type: "revoked" });
  const doc = b.add(diego, b.ago(150), {
    type: "media",
    media: media("document", { fileName: "Escala de limpeza - novembro.xlsx", size: 31_744, mime: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", localPath: mediaPath("Escala de limpeza - novembro.xlsx") }),
  });
  b.text(ana, b.ago(140), "Diego, você me colocou duas vezes na mesma semana 😤", { quote: doc });
  b.text(diego, b.ago(138), "Ops, corrigido! Era a _Carla_ na segunda", { edited: true });
  b.text(carla, b.ago(130), "~Obrigada~ nada 😂");
  b.add(bruno, b.ago(90), { type: "contactCard", displayName: "Dra. Paula (veterinária)", vcard: VCARD("Dra. Paula", "+55 11 95555-0101") });
  b.text(bruno, b.ago(89), "Pra quem perguntou da veterinária");
  b.add(elisa, b.ago(60), { type: "media", media: media("sticker", { thumbnail: stickerSvg(s + 1), localUrl: stickerSvg(s + 1) }) });
  b.add(ana, b.ago(45), { type: "media", media: photo("pet", 1080, 1350, 51, false, { caption: "Olha quem apareceu no portão" }) });
  b.text(ME, b.ago(30), "Que fofo!! É de alguém do prédio?", { status: "read" });
  b.text(carla, b.ago(28), "Acho que é do 302");
  b.text(ME, b.ago(10), "Vou descer lá pra ver", { status: "delivered", reactions: [[ana, "🙏"]] });
  b.text(ME, b.ago(4), "@Ana Souza me espera aí", { status: "sent" });
  return b.sorted();
}

const LONG_TEXTS = [
  "Olha, pensei melhor sobre aquilo que você falou ontem e acho que faz sentido sim. Vamos tentar do seu jeito e, se não der certo, a gente volta pro plano antigo.",
  "Lembrete:\n- pagar a conta de luz\n- buscar a encomenda\n- *ligar* pro dentista",
  "Cheguei! O trânsito tava _horrível_, levei quase uma hora e meia pra atravessar a cidade.",
  "Segue o link que eu comentei: https://exemplo.com.br/artigo-interessante",
];

/** Post comprido de canal: vários parágrafos de tamanhos diferentes (`?posts=` no laboratório). */
function channelPost(r: () => number): string {
  const paragraphs = 2 + Math.floor(r() * 6);
  const out: string[] = [];
  for (let p = 0; p < paragraphs; p++) out.push(LONG_TEXTS[Math.floor(r() * 3)]!.repeat(1 + Math.floor(r() * 3)));
  return `*Novidade do dia* 📢\n\n${out.join("\n\n")}`;
}

/**
 * Histórico longo e variado, todo antes de `beforeTs` (laboratório de desempenho: `?n=5000`).
 * Sobretudo texto, com fotos, voz, documentos, citações e reações espalhadas, ~14 por dia.
 * `posts` é a fração de posts compridos de canal (padrão: nenhum).
 */
export function historyScript(chat: MockChatSeed, beforeTs: number, count: number, posts = 0): Message[] {
  const them: Person = { jid: chat.jid, name: chat.displayName };
  const people = chat.kind === "group" ? GROUP_PEOPLE : [them];
  const b = new Builder(chat.jid, `h${hash(chat.jid) % 9973}`, beforeTs);
  const r = rand(hash(chat.jid) + count);
  // Miniaturas compartilhadas: gerar SVG por mensagem custaria mais que o próprio teste.
  const scenes: Scene[] = ["beach", "mountain", "city", "food", "pet", "sunset", "party"];
  const thumbs = scenes.map((sc, i) => photoSvg(sc, 100, 75, i + 1));
  const waves = [waveform(1), waveform(2), waveform(3)];
  const perDay = 14;
  const days = Math.ceil(count / perDay);
  let prev: Message | null = null;
  for (let i = 0; i < count; i++) {
    const day = days - Math.floor(i / perDay);
    const slot = i % perDay;
    const ts = b.at(day, 8 + Math.floor((slot * 14) / perDay), (slot * 7) % 60);
    const mine = r() < 0.45;
    const who = mine ? ME : people[Math.floor(r() * people.length)]!;
    const roll = r();
    const opts: Parameters<Builder["add"]>[3] = {};
    if (prev && r() < 0.04) opts.quote = prev;
    if (r() < 0.05) opts.reactions = [[mine ? them : ME, ["👍", "❤️", "😂"][Math.floor(r() * 3)]!]];
    let m: Message;
    if (posts > 0 && r() < posts) {
      m = b.text(who, ts, channelPost(r), opts);
    } else if (roll < 0.05) {
      const k = Math.floor(r() * thumbs.length);
      m = b.add(who, ts, { type: "media", media: media("image", { width: 1200, height: 900, size: 240_000, thumbnail: thumbs[k]!, localPath: null, localUrl: null, caption: r() < 0.4 ? "Olha isso" : null }) }, opts);
    } else if (roll < 0.08) {
      m = b.add(who, ts, { type: "media", media: media("voice", { durationSecs: 4 + Math.floor(r() * 50), size: 30_000, waveform: waves[i % 3]! }) }, opts);
    } else if (roll < 0.1) {
      m = b.add(who, ts, { type: "media", media: media("document", { fileName: `Arquivo ${i}.pdf`, size: 120_000 + i * 10 }) }, opts);
    } else if (roll < 0.14) {
      m = b.text(who, ts, LONG_TEXTS[Math.floor(r() * LONG_TEXTS.length)]!, opts);
    } else {
      const bank = mine ? FILLER_ME : FILLER_THEM;
      m = b.text(who, ts, bank[Math.floor(r() * bank.length)]!, opts);
    }
    prev = m;
  }
  return b.sorted();
}

/** Histórico inicial de uma conversa simulada, em ordem cronológica. */
export function sampleMessages(chat: MockChatSeed, now: number): Message[] {
  // Aceita milissegundos por engano: mensagens no ano 58000 não ajudam ninguém.
  const secs = now > 1e12 ? Math.floor(now / 1000) : now;
  if (chat.kind === "group") return groupScript(chat, secs);
  return hash(chat.jid) % 3 === 2 ? mediaScript(chat, secs) : directScript(chat, secs);
}
