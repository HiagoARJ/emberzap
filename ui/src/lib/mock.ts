/**
 * Backend simulado para `pnpm dev` no navegador (nunca entra no build de produção: `ipc.ts` só o
 * importa com `import.meta.env.DEV` ou `--mode demo`). Estado em memória, com latência plausível.
 *
 * Fluxo: starting → waitingForQr (~2,5 s) → connecting → syncing (conversas chegando em lotes) →
 * online. Parâmetros de URL para ver cada estado:
 *   ?pairing=1         QR permanente (o código gira a cada 20 s)
 *   ?pairing=code      já mostra um código de pareamento por número
 *   ?conn=online       pula o pareamento (conta já conectada)
 *   ?conn=connecting|syncing|offline   pula o pareamento e para nesse estado
 *   ?chats=3000        acrescenta conversas sintéticas (teste da lista virtualizada)
 *   ?effect=mica       launchInfo informa vidro aplicado (padrão: none)
 *   ?error=1           emite um erro de backend logo depois de conectar
 *
 * Personalização: `import_background`/`import_app_icon` "copiam" o arquivo (no navegador, o data URL
 * que o `save_temp` guardou vira a `url`); `get_settings` preenche `imageUrl` a partir de `imagePath`,
 * como o backend de verdade. `__fzMock.sampleBackground()` devolve uma imagem de exemplo.
 *
 * No console: `__fzMock.openChat(jid)`, `__fzMock.emit(evento)`, `__fzMock.incoming(jid, texto)`.
 *
 * Ações da lista (arquivar, silenciar, fixar, não lida, limpar, apagar), perfil, privacidade,
 * bloqueados, dispositivos de áudio e a galeria também são simulados aqui. Status, canais e
 * ligações vêm dos simuladores dos agentes dessas telas (`ui/src/<x>/mock-<x>.ts`, carregados se
 * existirem); sem eles, respostas vazias plausíveis.
 */
import type { Invoker, Listener } from "./ipc";
import { sampleMessages, type MockChatSeed } from "./mock-messages";
import {
  DEFAULT_CHAT_BACKGROUND,
  type AudioDevices,
  type GalleryQuery,
  type LastMessage,
  type PrivacySettings,
  type Profile,
  DEFAULT_SETTINGS,
  DEFAULT_AUTO_DOWNLOAD,
  type AutoDownloadRules,
  type Account,
  type AudioEvent,
  type BackendEvent,
  type Chat,
  type ChatBackground,
  type ChatKind,
  type ConnectionState,
  type Contact,
  type ImportedFile,
  type Jid,
  type MediaKind,
  type Message,
  type MessageContent,
  type MessageKey,
  type MessageStatus,
  type PlaybackState,
  type Settings,
  type VoiceNote,
  type WindowEffect,
} from "./types";

/* ------------------------------------------------------------------------------------------
   Utilidades
   ------------------------------------------------------------------------------------------ */

const params = typeof window !== "undefined" ? new URLSearchParams(window.location.search) : new URLSearchParams();
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
const nowSecs = () => Math.floor(Date.now() / 1000);
const MIN = 60;
const HOUR = 3600;
const DAY = 86400;

function mulberry32(seed: number) {
  let a = seed;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const rnd = mulberry32(20261118);
const pick = <T>(arr: readonly T[]): T => arr[Math.floor(rnd() * arr.length)]!;

function hash(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

let idSeq = 0;
const newId = () => `3EB0${(Date.now() + idSeq++).toString(16).toUpperCase()}${Math.floor(rnd() * 1e6).toString(16).toUpperCase()}`;

const svgUrl = (svg: string) => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;

/* ------------------------------------------------------------------------------------------
   "Fotos" geradas (SVG): retrato, paisagem ou formas, sempre iguais para o mesmo JID.
   ------------------------------------------------------------------------------------------ */

const HUES = [8, 24, 38, 150, 172, 192, 210, 228, 262, 290, 330];

function avatarSvg(jid: string, kind: ChatKind): string {
  const h = hash(jid);
  const hue = HUES[h % HUES.length]!;
  const hue2 = (hue + 40 + (h % 60)) % 360;
  const style = kind === "direct" ? hash(`${jid}#estilo`) % 3 : 1 + (hash(`${jid}#estilo`) % 2);
  const bg = `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue} 55% 62%)"/><stop offset="1" stop-color="hsl(${hue2} 50% 38%)"/></linearGradient></defs><rect width="96" height="96" fill="url(#g)"/>`;
  let fg: string;
  if (style === 0) {
    const skin = ["#f1c7a5", "#d9a37e", "#a8714f", "#7a4b32", "#f5d6bd"][h % 5];
    const hair = ["#2b1d14", "#5a3a22", "#c58b4a", "#1b1b1b", "#8c5a3c"][(h >>> 3) % 5];
    const shirt = `hsl(${(hue + 180) % 360} 35% 30%)`;
    fg = `<ellipse cx="48" cy="104" rx="40" ry="32" fill="${shirt}"/><rect x="40" y="56" width="16" height="16" fill="${skin}"/><circle cx="48" cy="44" r="19" fill="${skin}"/><path d="M29 42c0-14 9-22 19-22s19 8 19 22c-4-7-11-10-19-10s-15 3-19 10z" fill="${hair}"/>`;
  } else if (style === 1) {
    fg = `<circle cx="70" cy="28" r="10" fill="hsl(48 95% 75%)" opacity=".9"/><path d="M0 70 28 42l18 18 14-12 36 30v18H0z" fill="hsl(${hue2} 35% 24%)" opacity=".85"/><path d="M0 82 20 66l22 14 18-10 36 16v10H0z" fill="hsl(${hue2} 30% 16%)"/>`;
  } else {
    fg = `<circle cx="30" cy="34" r="22" fill="#fff" opacity=".18"/><circle cx="66" cy="62" r="26" fill="#fff" opacity=".14"/><rect x="40" y="18" width="30" height="30" rx="8" fill="#fff" opacity=".12" transform="rotate(18 55 33)"/>`;
  }
  return svgUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96">${bg}${fg}</svg>`);
}

function mediaSvg(seed: string, w = 320, h = 240, label = ""): string {
  const x = hash(seed);
  const hue = HUES[x % HUES.length]!;
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="hsl(${hue} 60% 70%)"/><stop offset="1" stop-color="hsl(${(hue + 30) % 360} 50% 45%)"/></linearGradient></defs><rect width="${w}" height="${h}" fill="url(#s)"/><circle cx="${w * 0.75}" cy="${h * 0.3}" r="${h * 0.12}" fill="#fff6c8"/><path d="M0 ${h * 0.75} L${w * 0.3} ${h * 0.45} L${w * 0.55} ${h * 0.68} L${w * 0.72} ${h * 0.55} L${w} ${h * 0.8} V${h} H0z" fill="hsl(${(hue + 160) % 360} 30% 25%)"/>${label ? `<text x="12" y="${h - 12}" font-family="Segoe UI" font-size="14" fill="#fff">${label}</text>` : ""}</svg>`,
  );
}

/* ------------------------------------------------------------------------------------------
   Sementes
   ------------------------------------------------------------------------------------------ */

const ME: Account = { jid: "5511999990000@s.whatsapp.net", pushName: "Hiago" };

interface Seed {
  jid: Jid;
  kind: ChatKind;
  name: string;
  /** Segundos atrás da última mensagem. */
  ago: number;
  last: string;
  unread?: number;
  pinned?: boolean;
  muted?: "forever" | number;
  archived?: boolean;
  /** Foto: "now" já vem na lista; "fetch" só depois do fetch_avatar; ausente = sem foto. */
  photo?: "now" | "fetch";
  lastFromMe?: boolean;
  /** Mensagens temporárias (segundos). */
  disappearing?: number;
  /** Conversa de enchimento (`?chats=N`): histórico só quando abrir. */
  synthetic?: boolean;
}

const dm = (n: string) => `55${n}@s.whatsapp.net`;
const grp = (n: string) => `120363${n}@g.us`;

const SEEDS: Seed[] = [
  { jid: dm("11987654321"), kind: "direct", name: "Mãe ❤️", ago: 4 * MIN, last: "Não esquece de levar o guarda-chuva, vai chover à tarde", unread: 2, pinned: true, photo: "now" },
  { jid: grp("041122334455"), kind: "group", name: "Família Araújo", ago: 11 * MIN, last: "Tia Célia: Quem vai trazer a sobremesa no domingo?", unread: 7, pinned: true, photo: "now" },
  { jid: dm("11991234567"), kind: "direct", name: "Pedro Henrique", ago: 18 * MIN, last: "Fechou, te vejo lá às 19h", photo: "fetch", lastFromMe: true, disappearing: 7 * DAY },
  { jid: dm("21998877665"), kind: "direct", name: "Ana Beatriz Souza", ago: 47 * MIN, last: "Mandei o PDF do contrato, dá uma olhada quando puder 🙏", unread: 1, photo: "now" },
  { jid: grp("055566677788"), kind: "group", name: "Churrasco de sábado 🔥", ago: 1 * HOUR + 20 * MIN, last: "Lucas: Eu levo o carvão e o gelo", unread: 23, photo: "fetch" },
  { jid: dm("11976543210"), kind: "direct", name: "João Victor", ago: 2 * HOUR + 5 * MIN, last: "Vídeo", photo: "fetch" },
  { jid: "120363198765432100@newsletter", kind: "newsletter", name: "Rust Brasil", ago: 3 * HOUR, last: "Rust 1.92 lançado: novidades no borrow checker e no cargo", unread: 4, muted: "forever", photo: "now" },
  { jid: dm("31987651234"), kind: "direct", name: "Camila Rodrigues", ago: 5 * HOUR, last: "Áudio", lastFromMe: true },
  { jid: grp("066677788899"), kind: "group", name: "Condomínio Bloco B", ago: 6 * HOUR, last: "Síndico: Aviso: a água será desligada amanhã das 9h às 12h", unread: 128, muted: "forever", photo: "now" },
  { jid: dm("11955554444"), kind: "direct", name: "Lucas Oliveira", ago: 8 * HOUR, last: "Foto", photo: "fetch", lastFromMe: true },
  { jid: dm("11934567890"), kind: "direct", name: "Dr. Ricardo (Dentista)", ago: 22 * HOUR, last: "Sua consulta está confirmada para quinta-feira às 14h30.", photo: "now" },
  { jid: grp("077788899900"), kind: "group", name: "Faculdade — Eng. Software", ago: 1 * DAY + 2 * HOUR, last: "Marina: Alguém tem o slide da aula de compiladores?", unread: 3, photo: "fetch", disappearing: 90 * DAY },
  { jid: dm("41991112222"), kind: "direct", name: "Fernanda Lima", ago: 1 * DAY + 6 * HOUR, last: "Obrigada pelo presente, amei!! 🥰", photo: "fetch" },
  { jid: dm("11922223333"), kind: "direct", name: "Rafael Costa", ago: 2 * DAY, last: "Bora jogar hoje à noite?", lastFromMe: true },
  { jid: grp("088899900011"), kind: "group", name: "Futebol de quinta ⚽", ago: 2 * DAY + 3 * HOUR, last: "Gustavo: Figurinha", muted: 7 * DAY, photo: "now" },
  { jid: dm("11966667777"), kind: "direct", name: "Juliana Martins", ago: 3 * DAY, last: "Localização", photo: "fetch" },
  { jid: dm("21912345678"), kind: "direct", name: "+55 21 91234-5678", ago: 3 * DAY + 5 * HOUR, last: "Olá! Seu pedido #48213 saiu para entrega." },
  { jid: dm("11988880000"), kind: "direct", name: "Thiago Almeida", ago: 4 * DAY, last: "Figurinha", photo: "fetch", lastFromMe: true },
  { jid: grp("099900011122"), kind: "group", name: "Equipe Projeto Ferro", ago: 5 * DAY, last: "Bruno: Documento: checklist-deploy.pdf", photo: "fetch" },
  { jid: dm("11977776666"), kind: "direct", name: "Vovó Lurdes", ago: 6 * DAY, last: "Deus te abençoe meu neto 🙏🙏", photo: "now" },
  { jid: dm("85999990001"), kind: "direct", name: "Marina Silva", ago: 9 * DAY, last: "Apagada", photo: "fetch" },
  { jid: dm("11944443333"), kind: "direct", name: "Gustavo Pereira", ago: 17 * DAY, last: "Contato: Ana Souza" },
  { jid: dm("11933332222"), kind: "direct", name: "Letícia Araújo", ago: 45 * DAY, last: "GIF", photo: "fetch", lastFromMe: true },
  { jid: dm("11900001111"), kind: "direct", name: "Loja Bom Preço", ago: 2 * DAY, last: "Ofertas da semana: até 40% em eletrônicos!", unread: 5, archived: true, photo: "now" },
  { jid: grp("011122233344"), kind: "group", name: "Turma do 3º ano (2015)", ago: 70 * DAY, last: "Carla: Saudades de vocês!", archived: true },
  { jid: grp("022233344455"), kind: "group", name: "Clube do livro 📚", ago: 4 * DAY, last: "Bia: Próximo livro: Torto Arado", unread: 2, archived: true, photo: "fetch" },
];

const PARTICIPANTS = [
  { jid: dm("11911110001"), name: "Tia Célia" },
  { jid: dm("11911110002"), name: "Lucas" },
  { jid: dm("11911110003"), name: "Marina" },
  { jid: dm("11911110004"), name: "Bruno" },
  { jid: dm("11911110005"), name: "Gustavo" },
  { jid: dm("11911110006"), name: "Carla" },
  { jid: dm("11911110007"), name: "Bia" },
  { jid: dm("11911110008"), name: "Síndico" },
];

/** Participantes sem contato salvo: a lista mostra "~Nome:". */
const UNSAVED = new Set(["Síndico", "Bia"]);

const PHRASES = [
  "Oi! Tudo bem?",
  "Tudo ótimo, e você?",
  "Viu o jogo ontem?",
  "Vou ver aqui e te falo",
  "Pode ser amanhã?",
  "Beleza, combinado",
  "Kkkkkkk",
  "Acabei de chegar em casa",
  "Me manda depois por favor",
  "Que horas você sai?",
  "Tô no trânsito, já já respondo",
  "Perfeito! 👏",
  "Hoje não vai dar, foi mal",
  "Valeu demais!",
  "Bom dia ☀️",
  "Você viu a mensagem que eu mandei?",
  "Sim, vi agora",
  "Depois a gente conversa melhor",
];

const REPLIES = ["Opa! 😄", "Entendi, valeu!", "Kkkkk verdade", "Pode deixar", "Show, combinado então", "Agora não posso falar, te ligo mais tarde", "👍"];

/* ------------------------------------------------------------------------------------------
   Estado
   ------------------------------------------------------------------------------------------ */

interface ChatRec {
  chat: Chat;
  seed: Seed;
  photoUrl: string | null;
  messages: Message[] | null;
}

/** Mensagens fixadas por conversa (comando `pin_message`). */
const mockPins = new Map<Jid, { key: MessageKey; expiresAt: number }[]>();

const db = {
  conn: { state: "starting" } as ConnectionState,
  account: null as Account | null,
  chats: new Map<Jid, ChatRec>(),
  activeChat: null as Jid | null,
  badge: 0,
  settings: loadSettings(),
  temp: new Map<string, string>(),
  /** Arquivos "importados" para a pasta de dados: caminho → URL carregável. */
  files: loadFiles(),
  playback: { path: null, positionMs: 0, durationMs: 0, playing: false, speed: 1 } as PlaybackState,
  recording: null as { startedAt: number; timer: ReturnType<typeof setInterval> } | null,
  profile: null as Profile | null,
  privacy: {
    lastSeen: "contacts",
    online: "all",
    profilePhoto: "contacts",
    about: "all",
    groups: "contactBlacklist",
    readReceipts: "all",
    defaultDisappearingSecs: null,
  } as PrivacySettings,
  blocked: [{ jid: dm("21955550000"), name: null, pushName: "Promoções Já", displayName: "+55 21 95555-0000", avatarUrl: null }] as Contact[],
  /** Listas do usuário (`Chat.lists` guarda os ids); "Família" já vem com duas conversas. */
  chatLists: [
    { id: "lista-familia", name: "Família", color: "#f2c14e" },
    { id: "lista-trabalho", name: "Trabalho", color: "#53bdeb" },
  ] as { id: string; name: string; color: string | null }[],
};

/** Conversas que já começam em alguma lista (aplicado em `buildRec`). */
const SEED_LISTS: Record<Jid, string[]> = {
  [dm("11987654321")]: ["lista-familia"],
  [grp("041122334455")]: ["lista-familia"],
  [grp("099900011122")]: ["lista-trabalho"],
};

const SETTINGS_KEY = "emberzap.mock.settings";
const FILES_KEY = "emberzap.mock.files";

function withSettingsDefaults(raw: Partial<Settings>): Settings {
  const bg = (b: Partial<ChatBackground> | undefined): ChatBackground => ({ ...DEFAULT_CHAT_BACKGROUND, ...(b ?? {}) });
  const overrides: Record<Jid, ChatBackground> = {};
  for (const [jid, b] of Object.entries(raw.chatBackgroundOverrides ?? {})) overrides[jid] = bg(b);
  const rules = (r: Partial<AutoDownloadRules> | undefined): AutoDownloadRules => ({ ...DEFAULT_AUTO_DOWNLOAD, ...(r ?? {}) });
  const autoOverrides: Record<Jid, AutoDownloadRules> = {};
  for (const [jid, r] of Object.entries(raw.autoDownloadOverrides ?? {})) autoOverrides[jid] = rules(r);
  return {
    ...DEFAULT_SETTINGS,
    ...raw,
    chatBackgroundDark: bg(raw.chatBackgroundDark),
    chatBackgroundLight: bg(raw.chatBackgroundLight),
    chatBackgroundOverrides: overrides,
    autoDownloadEnabled: raw.autoDownloadEnabled ?? DEFAULT_SETTINGS.autoDownloadEnabled,
    autoDownload: rules(raw.autoDownload),
    autoDownloadOverrides: autoOverrides,
  };
}

function loadSettings(): Settings {
  try {
    const raw = localStorage.getItem(SETTINGS_KEY);
    if (raw) return withSettingsDefaults(JSON.parse(raw) as Partial<Settings>);
  } catch {
    /* sem storage: padrão */
  }
  return withSettingsDefaults({});
}

function loadFiles(): Map<string, string> {
  try {
    const raw = localStorage.getItem(FILES_KEY);
    if (raw) return new Map(Object.entries(JSON.parse(raw) as Record<string, string>));
  } catch {
    /* sem storage */
  }
  return new Map();
}

function saveFiles() {
  try {
    localStorage.setItem(FILES_KEY, JSON.stringify(Object.fromEntries(db.files)));
  } catch {
    /* imagem grande demais para o storage: vale só nesta sessão */
  }
}

/** "Copia" um arquivo para a pasta de dados, como o backend faz com fundos e ícones. */
function importFile(source: string, folder: string, fileName?: string): ImportedFile {
  const url = db.temp.get(source) ?? db.files.get(source);
  if (!url) throw new Error("Não foi possível ler a imagem escolhida.");
  if (!url.startsWith("data:image/")) throw new Error("O arquivo escolhido não é uma imagem.");
  const ext = baseName(source).split(".").pop()?.toLowerCase() || "png";
  const path = `C:\\Users\\voce\\AppData\\Roaming\\emberzap\\${folder}\\${fileName ?? `${Date.now().toString(36)}.${ext}`}`;
  db.files.set(path, url);
  saveFiles();
  return { path, url };
}

/** Preenche `imageUrl` a partir de `imagePath`, como o backend de verdade. */
function withImageUrls(s: Settings): Settings {
  const fill = (b: ChatBackground): ChatBackground => (b.imagePath && db.files.has(b.imagePath) ? { ...b, imageUrl: db.files.get(b.imagePath)! } : b);
  return {
    ...s,
    chatBackgroundDark: fill(s.chatBackgroundDark),
    chatBackgroundLight: fill(s.chatBackgroundLight),
    chatBackgroundOverrides: Object.fromEntries(Object.entries(s.chatBackgroundOverrides).map(([k, b]) => [k, fill(b)])),
  };
}

/** Paisagem de exemplo para o papel de parede (capturas e testes no console). */
function sampleBackground(): ImportedFile {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 1000"><defs><linearGradient id="c" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#f6b37f"/><stop offset=".55" stop-color="#f08a7e"/><stop offset="1" stop-color="#6a4c93"/></linearGradient></defs><rect width="1600" height="1000" fill="url(#c)"/><circle cx="1120" cy="430" r="120" fill="#fff3d6" opacity=".9"/><path d="M0 640 260 470 470 590 720 400 980 610 1220 480 1600 640V1000H0z" fill="#4b3a78"/><path d="M0 760 300 640 560 730 860 600 1120 720 1400 640 1600 700V1000H0z" fill="#2f2654"/><path d="M0 860 380 790 700 850 1040 780 1360 840 1600 800V1000H0z" fill="#1b1736"/></svg>`;
  const path = "C:\\Users\\voce\\AppData\\Roaming\\emberzap\\backgrounds\\exemplo.svg";
  const url = svgUrl(svg);
  db.files.set(path, url);
  return { path, url };
}

/* ------------------------------------------------------------------------------------------
   Eventos
   ------------------------------------------------------------------------------------------ */

const handlers = new Map<string, Set<(p: unknown) => void>>();

function emitRaw(event: string, payload: unknown) {
  const set = handlers.get(event);
  if (!set) return;
  setTimeout(() => {
    for (const h of set) {
      // Um ouvinte com defeito não pode calar os outros.
      try {
        h(payload);
      } catch (e) {
        console.error(`mock: ouvinte de ${event} falhou`, e);
      }
    }
  }, 0);
}
const emit = (ev: BackendEvent) => emitRaw("wa://event", ev);
const emitAudio = (ev: AudioEvent) => emitRaw("audio://state", ev);

function setConn(s: ConnectionState) {
  db.conn = s;
  emit({ type: "connection", state: s });
}

/* ------------------------------------------------------------------------------------------
   Mensagens
   ------------------------------------------------------------------------------------------ */

const MEDIA_LABEL: Record<MediaKind, string> = {
  image: "Foto",
  video: "Vídeo",
  gif: "GIF",
  audio: "Áudio",
  voice: "Mensagem de voz",
  document: "Documento",
  sticker: "Figurinha",
};

/** Prévia em texto (o `lastPreview` antigo), sem emoji de mídia. */
function previewOf(m: Message, kind: ChatKind): string {
  const c: MessageContent = m.content;
  let body: string;
  switch (c.type) {
    case "text":
      body = c.text;
      break;
    case "media":
      body = c.media.caption || (c.media.kind === "document" ? (c.media.fileName ?? "Documento") : MEDIA_LABEL[c.media.kind]);
      break;
    case "location":
      body = c.name ?? "Localização";
      break;
    case "contactCard":
      body = c.displayName;
      break;
    case "revoked":
      body = m.key.fromMe ? "Você apagou esta mensagem" : "Esta mensagem foi apagada";
      break;
    case "system":
      return c.text;
    case "unsupported":
      body = "Mensagem não suportada";
      break;
  }
  if (kind === "group" && !m.key.fromMe) return `${m.senderName}: ${body}`;
  return body;
}

/** Resumo estruturado da última mensagem (`Chat.lastMessage`), como o backend real monta. */
function lastMessageOf(m: Message): LastMessage {
  const c = m.content;
  const base = {
    fromMe: m.key.fromMe,
    senderName: m.key.fromMe ? "Você" : (m.senderName.split(" ")[0] ?? m.senderName),
    senderSaved: m.key.fromMe || !UNSAVED.has(m.senderName),
    status: m.status,
    durationSecs: null as number | null,
  };
  switch (c.type) {
    case "text":
      return { ...base, kind: "text", text: c.text.replace(/\s+/g, " ") };
    case "media":
      return { ...base, kind: c.media.kind, text: c.media.caption ?? (c.media.kind === "document" ? c.media.fileName : null), durationSecs: c.media.durationSecs };
    case "location":
      return { ...base, kind: "location", text: c.name };
    case "contactCard":
      return { ...base, kind: "contactCard", text: c.displayName };
    case "revoked":
      return { ...base, kind: "revoked", text: null };
    case "system":
      return { ...base, kind: "system", text: c.text };
    case "unsupported":
      return { ...base, kind: "unsupported", text: null };
  }
}

function mkMessage(chat: Jid, fromMe: boolean, sender: { jid: Jid; name: string }, ts: number, content: MessageContent, status: MessageStatus = "read"): Message {
  return {
    key: { chat, id: newId(), fromMe },
    sender: sender.jid,
    senderName: sender.name,
    timestamp: ts,
    content,
    status: fromMe ? status : "read",
    quoted: null,
    reactions: [],
    edited: false,
    starred: false,
    forwarded: "no",
  };
}

/** Converte o texto da semente ("Foto", "Áudio", "Localização"…) no conteúdo equivalente. */
function contentFromSeed(jid: Jid, text: string): MessageContent {
  if (text === "Foto")
    return { type: "media", media: media("image", "image/jpeg", jid, { width: 1280, height: 960, size: 214_000 }) };
  if (text === "Áudio") {
    const wf = Array.from({ length: 64 }, (_, i) => Math.round(20 + 60 * Math.abs(Math.sin(i * 0.7 + (hash(jid) % 7)))));
    return { type: "media", media: { ...media("voice", "audio/ogg; codecs=opus", jid, { size: 38_000 }), durationSecs: 17, waveform: wf } };
  }
  if (text === "Localização") return { type: "location", latitude: -23.5614, longitude: -46.6559, name: null };
  if (text === "Vídeo") return { type: "media", media: { ...media("video", "video/mp4", jid, { width: 1280, height: 720, size: 4_200_000 }), durationSecs: 42 } };
  if (text === "GIF") return { type: "media", media: media("gif", "video/mp4", jid, { width: 480, height: 270, size: 380_000 }) };
  if (text === "Figurinha") return { type: "media", media: media("sticker", "image/webp", jid, { width: 512, height: 512, size: 24_000 }) };
  if (text === "Apagada") return { type: "revoked" };
  if (text.startsWith("Documento: ")) {
    const fileName = text.slice(11);
    return { type: "media", media: media("document", "application/pdf", jid, { fileName, size: 812_000 }) };
  }
  if (text.startsWith("Contato: ")) {
    const name = text.slice(9);
    return { type: "contactCard", displayName: name, vcard: `BEGIN:VCARD\nVERSION:3.0\nFN:${name}\nTEL;type=CELL:+55 11 90000-1234\nEND:VCARD` };
  }
  return { type: "text", text };
}

function media(kind: MediaKind, mime: string, seed: string, extra: Partial<{ width: number; height: number; size: number; fileName: string; caption: string }> = {}) {
  return {
    kind,
    mime,
    fileName: extra.fileName ?? null,
    size: extra.size ?? null,
    caption: extra.caption ?? null,
    durationSecs: null,
    width: extra.width ?? null,
    height: extra.height ?? null,
    thumbnail: kind === "image" || kind === "video" ? mediaSvg(seed, 64, 48) : null,
    localPath: null,
    localUrl: null,
    waveform: null,
  };
}

function fallbackMessages(rec: ChatRec, lastTs: number): Message[] {
  const { seed } = rec;
  const r = mulberry32(hash(seed.jid));
  const count = 10 + Math.floor(r() * 10);
  const other = seed.kind === "direct" ? { jid: seed.jid, name: seed.name } : null;
  const out: Message[] = [];
  let ts = lastTs - count * (20 * MIN + Math.floor(r() * 3 * HOUR));
  const unread = seed.unread ?? 0;
  for (let i = 0; i < count - 1; i++) {
    // As últimas `unread` mensagens são recebidas (senão o contador não fecha com o histórico).
    const fromMe = i < count - 1 - unread && r() < 0.45;
    const sender = fromMe ? { jid: ME.jid, name: "Você" } : (other ?? PARTICIPANTS[Math.floor(r() * PARTICIPANTS.length)]!);
    out.push(mkMessage(seed.jid, fromMe, sender, ts, { type: "text", text: PHRASES[Math.floor(r() * PHRASES.length)]! }));
    ts += 5 * MIN + Math.floor(r() * 2 * HOUR);
    if (ts >= lastTs) ts = lastTs - (count - i) * 30;
  }
  const lastFromMe = !!seed.lastFromMe && unread === 0;
  let lastSender = lastFromMe ? { jid: ME.jid, name: "Você" } : (other ?? { jid: PARTICIPANTS[0]!.jid, name: PARTICIPANTS[0]!.name });
  let lastText = seed.last;
  if (seed.kind === "group" && seed.last.includes(": ")) {
    const [who, ...rest] = seed.last.split(": ");
    lastSender = PARTICIPANTS.find((p) => p.name === who) ?? { jid: dm(`1191111${hash(who!) % 10000}`), name: who! };
    lastText = rest.join(": ");
  }
  out.sort((a, b) => a.timestamp - b.timestamp);
  out.push(mkMessage(seed.jid, lastFromMe, lastSender, lastTs, contentFromSeed(seed.jid, lastText), lastFromMe ? "delivered" : "read"));
  return out;
}

function ensureMessages(rec: ChatRec): Message[] {
  if (rec.messages) return rec.messages;
  const seedForAgent: MockChatSeed = { jid: rec.seed.jid, kind: rec.seed.kind === "direct" ? "direct" : "group", displayName: rec.seed.name };
  const lastTs = rec.chat.lastTs || nowSecs();
  let msgs: Message[] = [];
  try {
    // O roteiro termina um pouco antes; a última mensagem é a da semente, para cada conversa ter
    // a sua prévia (senão todas acabariam no mesmo "Na verdade 10h50, pode ser?").
    msgs = sampleMessages(seedForAgent, lastTs - 4 * MIN);
  } catch (e) {
    console.warn("mock: sampleMessages falhou", e);
  }
  rec.messages = msgs.length ? [...[...msgs].sort((a, b) => a.timestamp - b.timestamp), ...seedTail(rec, lastTs)] : fallbackMessages(rec, lastTs);
  return rec.messages;
}

/** Fecho da conversa pela semente: as não lidas recebidas e, por último, a mensagem da prévia. */
function seedTail(rec: ChatRec, lastTs: number): Message[] {
  const { seed } = rec;
  const unread = seed.unread ?? 0;
  const lastFromMe = !!seed.lastFromMe && unread === 0;
  const other = seed.kind === "direct" ? { jid: seed.jid, name: seed.name } : null;
  let lastSender = lastFromMe ? { jid: ME.jid, name: "Você" } : (other ?? { jid: PARTICIPANTS[0]!.jid, name: PARTICIPANTS[0]!.name });
  let lastText = seed.last;
  if (seed.kind === "group" && seed.last.includes(": ")) {
    const [who, ...rest] = seed.last.split(": ");
    lastSender = PARTICIPANTS.find((p) => p.name === who) ?? { jid: dm(`1191111${hash(who!) % 10000}`), name: who! };
    lastText = rest.join(": ");
  }
  const out: Message[] = [];
  // Algumas não lidas antes da última (até 3), para o separador "não lidas" ter o que mostrar.
  const r = mulberry32(hash(`${seed.jid}#tail`));
  const extra = Math.min(3, Math.max(0, unread - 1));
  for (let i = 0; i < extra; i++) {
    const who = other ?? PARTICIPANTS[Math.floor(r() * PARTICIPANTS.length)]!;
    out.push(mkMessage(seed.jid, false, who, lastTs - (extra - i) * 40, { type: "text", text: PHRASES[Math.floor(r() * PHRASES.length)]! }));
  }
  out.push(mkMessage(seed.jid, lastFromMe, lastSender, lastTs, contentFromSeed(seed.jid, lastText), lastFromMe ? "delivered" : "read"));
  return out;
}

function touchChat(rec: ChatRec) {
  const msgs = ensureMessages(rec);
  const last = msgs[msgs.length - 1];
  rec.chat = {
    ...rec.chat,
    lastTs: last?.timestamp ?? 0,
    lastPreview: last ? previewOf(last, rec.chat.kind) : null,
    lastMessage: last ? lastMessageOf(last) : null,
  };
}

/* ------------------------------------------------------------------------------------------
   Conversas
   ------------------------------------------------------------------------------------------ */

function buildRec(seed: Seed, base: number): ChatRec {
  const mutedUntil = seed.muted === "forever" ? Number.MAX_SAFE_INTEGER : seed.muted ? base + seed.muted : null;
  const photoUrl = seed.photo ? avatarSvg(seed.jid, seed.kind) : null;
  return {
    seed,
    photoUrl,
    messages: null,
    chat: {
      jid: seed.jid,
      kind: seed.kind,
      displayName: seed.name,
      lastTs: base - seed.ago,
      lastPreview: seed.last,
      unread: seed.unread ?? 0,
      archived: !!seed.archived,
      pinned: !!seed.pinned,
      mutedUntil,
      avatarUrl: seed.photo === "now" ? photoUrl : null,
      // Conversas de enchimento: prévia de texto simples, sem montar o histórico.
      lastMessage: {
        fromMe: !!seed.lastFromMe,
        senderName: seed.lastFromMe ? "Você" : seed.name.split(" ")[0]!,
        senderSaved: true,
        status: "read",
        kind: "text",
        text: seed.last,
        durationSecs: null,
      },
      disappearingSecs: seed.disappearing ?? null,
      lists: SEED_LISTS[seed.jid] ?? [],
    },
  };
}

const FIRST = ["Ana", "Bruno", "Carla", "Diego", "Elisa", "Felipe", "Gabriela", "Heitor", "Isabela", "Jorge", "Larissa", "Mateus", "Natália", "Otávio", "Paula", "Renato", "Sofia", "Tiago", "Vitória", "Wagner"];
const LAST = ["Silva", "Santos", "Oliveira", "Souza", "Lima", "Pereira", "Costa", "Rodrigues", "Almeida", "Nascimento", "Ferreira", "Gomes"];

function syntheticSeeds(n: number): Seed[] {
  const r = mulberry32(42);
  return Array.from({ length: n }, (_, i) => {
    const group = r() < 0.12;
    const num = String(11_900_000_000 + i * 7919).slice(0, 11);
    return {
      jid: group ? grp(String(500000000000 + i)) : dm(num),
      kind: group ? "group" : "direct",
      name: group ? `Grupo ${i + 1}` : `${FIRST[Math.floor(r() * FIRST.length)]} ${LAST[Math.floor(r() * LAST.length)]} ${i + 1}`,
      ago: Math.floor(r() * 400 * DAY) + 60 * DAY,
      last: PHRASES[Math.floor(r() * PHRASES.length)]!,
      unread: r() < 0.08 ? 1 + Math.floor(r() * 9) : 0,
      photo: r() < 0.5 ? "fetch" : undefined,
      lastFromMe: r() < 0.3,
      synthetic: true,
    } satisfies Seed;
  });
}

function populate(seeds: Seed[]) {
  const base = nowSecs();
  for (const s of seeds) {
    const rec = buildRec(s, base);
    // As sementes principais têm histórico já, para a prévia bater com a última mensagem.
    if (!s.synthetic) touchChat(rec);
    db.chats.set(s.jid, rec);
  }
}

function allSeeds(): Seed[] {
  const extra = Number(params.get("chats") ?? 0);
  return extra > 0 ? [...SEEDS, ...syntheticSeeds(Math.min(extra, 20000))] : SEEDS;
}

/* ------------------------------------------------------------------------------------------
   Fluxo de conexão
   ------------------------------------------------------------------------------------------ */

const randomQr = () =>
  `2@${Array.from({ length: 64 }, () => "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"[Math.floor(Math.random() * 64)]).join("")},${btoa(String(Math.random())).slice(0, 43)}=,${btoa(String(Date.now())).slice(0, 43)}=`;
const randomPairCode = () => Array.from({ length: 8 }, () => "ABCDEFGHJKLMNPQRSTVWXYZ23456789"[Math.floor(Math.random() * 31)]).join("");

let flowToken = 0;
let qrTimer: ReturnType<typeof setTimeout> | null = null;

function stopQr() {
  if (qrTimer) clearTimeout(qrTimer);
  qrTimer = null;
}

function showQr(first: boolean, permanent: boolean, token: number) {
  if (token !== flowToken) return;
  const secs = first ? 60 : 20;
  setConn({ state: "waitingForQr", code: randomQr(), expiresInSecs: secs });
  if (permanent) qrTimer = setTimeout(() => showQr(false, true, token), secs * 1000);
}

async function connectAndSync(token: number, stopAt?: string) {
  stopQr();
  setConn({ state: "connecting" });
  await sleep(800);
  if (token !== flowToken) return;
  db.account = ME;
  emit({ type: "account", account: ME });
  if (stopAt === "connecting") {
    if (!db.chats.size) populate(allSeeds());
    emit({ type: "chatsChanged" });
    return;
  }
  setConn({ state: "syncing" });
  if (!db.chats.size) {
    // Chegam em lotes, como num histórico de verdade.
    const seeds = allSeeds();
    const step = Math.ceil(seeds.length / 3);
    for (let i = 0; i < seeds.length; i += step) {
      populate(seeds.slice(i, i + step));
      emit({ type: "chatsChanged" });
      await sleep(350);
      if (token !== flowToken) return;
    }
  } else {
    emit({ type: "chatsChanged" });
  }
  if (stopAt === "syncing") return;
  await sleep(900);
  if (token !== flowToken) return;
  setConn({ state: "online" });
  startLife();
  if (stopAt === "offline") {
    await sleep(400);
    setConn({ state: "offline", reason: "Sem acesso à internet" });
  }
  if (params.get("error") === "1") {
    await sleep(1200);
    emit({ type: "error", context: "download_media", message: "Não foi possível baixar a mídia: o servidor recusou a conexão." });
  }
}

async function boot() {
  const token = ++flowToken;
  const pairing = params.get("pairing");
  const conn = params.get("conn");
  setConn({ state: "starting" });
  await sleep(400);
  if (token !== flowToken) return;
  if (conn) {
    populate(allSeeds());
    void connectAndSync(token, conn === "online" ? undefined : conn);
    return;
  }
  if (pairing === "code") {
    setConn({ state: "pairingCode", code: randomPairCode(), expiresInSecs: 160 });
    return;
  }
  showQr(true, pairing === "1", token);
  if (pairing === "1") return;
  await sleep(2500);
  if (token !== flowToken) return;
  void connectAndSync(token);
}

/* ------------------------------------------------------------------------------------------
   Vida própria: alguém digita, chega mensagem nova de vez em quando.
   ------------------------------------------------------------------------------------------ */

let lifeTimer: ReturnType<typeof setInterval> | null = null;

function startLife() {
  if (lifeTimer) return;
  let tick = 0;
  const typingIn = (jid: Jid, participant: Jid, ms: number) => {
    emit({ type: "activity", chat: jid, participant, activity: "typing" });
    setTimeout(() => emit({ type: "activity", chat: jid, participant, activity: "idle" }), ms);
  };
  const family = SEEDS[1]!.jid;
  typingIn(family, PARTICIPANTS[0]!.jid, 7000);
  lifeTimer = setInterval(() => {
    if (db.conn.state !== "online") return;
    tick++;
    if (tick % 2 === 0) typingIn(family, PARTICIPANTS[tick % 3]!.jid, 6000);
    if (tick % 5 === 0) {
      const directs = [...db.chats.values()].filter((r) => r.chat.kind === "direct" && !r.chat.archived && r.seed.photo);
      if (!directs.length) return;
      const rec = pick(directs);
      typingIn(rec.chat.jid, rec.chat.jid, 2500);
      setTimeout(() => incoming(rec.chat.jid, pick(PHRASES)), 2600);
    }
  }, 9000);
}

function incoming(jid: Jid, text: string, sender?: { jid: Jid; name: string }) {
  const rec = db.chats.get(jid);
  if (!rec) return;
  const msgs = ensureMessages(rec);
  const who = sender ?? (rec.chat.kind === "direct" ? { jid, name: rec.chat.displayName } : PARTICIPANTS[0]!);
  msgs.push(mkMessage(jid, false, who, nowSecs(), { type: "text", text }));
  touchChat(rec);
  if (db.activeChat !== jid || !document.hasFocus()) rec.chat = { ...rec.chat, unread: rec.chat.unread + 1 };
  emit({ type: "activity", chat: jid, participant: who.jid, activity: "idle" });
  emit({ type: "messagesChanged", chat: jid });
  emit({ type: "chatsChanged" });
}

/* ------------------------------------------------------------------------------------------
   Envio
   ------------------------------------------------------------------------------------------ */

function findMessage(key: MessageKey): { rec: ChatRec; msg: Message; index: number } | null {
  const rec = db.chats.get(key.chat);
  if (!rec) return null;
  const msgs = ensureMessages(rec);
  const index = msgs.findIndex((m) => m.key.id === key.id);
  return index < 0 ? null : { rec, msg: msgs[index]!, index };
}

function replaceMessage(key: MessageKey, fn: (m: Message) => Message, touchesList = false) {
  const f = findMessage(key);
  if (!f) throw new Error("Mensagem não encontrada");
  f.rec.messages![f.index] = fn(f.msg);
  if (touchesList || f.index === f.rec.messages!.length - 1) {
    touchChat(f.rec);
    emit({ type: "chatsChanged" });
  }
  emit({ type: "messagesChanged", chat: key.chat });
}

function pushOutgoing(jid: Jid, content: MessageContent, quoted: MessageKey | null): Message {
  const rec = db.chats.get(jid);
  if (!rec) throw new Error("Conversa não encontrada");
  if (db.conn.state !== "online") throw new Error("Sem conexão: a mensagem não foi enviada.");
  const msgs = ensureMessages(rec);
  const msg = mkMessage(jid, true, { jid: ME.jid, name: "Você" }, nowSecs(), content, "pending");
  if (quoted) {
    const q = findMessage(quoted);
    if (q) msg.quoted = { id: q.msg.key.id, sender: q.msg.sender, senderName: q.msg.key.fromMe ? "Você" : q.msg.senderName, preview: previewOf(q.msg, "direct") };
  }
  msgs.push(msg);
  touchChat(rec);
  rec.chat = { ...rec.chat, archived: false };
  emit({ type: "messagesChanged", chat: jid });
  emit({ type: "chatsChanged" });

  const key = msg.key;
  const step = (status: MessageStatus, ms: number) => setTimeout(() => findMessage(key) && replaceMessage(key, (m) => ({ ...m, status })), ms);
  step("sent", 450);
  step("delivered", 1300);
  step("read", 2600);
  if (rec.chat.kind === "direct") {
    setTimeout(() => emit({ type: "activity", chat: jid, participant: jid, activity: "typing" }), 2900);
    setTimeout(() => incoming(jid, pick(REPLIES)), 5200);
  } else if (rec.chat.kind === "group") {
    const p = pick(PARTICIPANTS);
    setTimeout(() => emit({ type: "activity", chat: jid, participant: p.jid, activity: "typing" }), 3000);
    setTimeout(() => incoming(jid, pick(REPLIES), p), 5600);
  }
  return msg;
}

function baseName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

const MIME: Record<string, string> = {
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  png: "image/png",
  gif: "image/gif",
  webp: "image/webp",
  mp4: "video/mp4",
  pdf: "application/pdf",
  mp3: "audio/mpeg",
  ogg: "audio/ogg",
  txt: "text/plain",
  zip: "application/zip",
};

/* ------------------------------------------------------------------------------------------
   Áudio
   ------------------------------------------------------------------------------------------ */

let playTimer: ReturnType<typeof setInterval> | null = null;

function durationOf(path: string): number {
  for (const rec of db.chats.values()) {
    for (const m of rec.messages ?? []) {
      if (m.content.type === "media" && m.content.media.localPath === path) return (m.content.media.durationSecs ?? 12) * 1000;
    }
  }
  return 12_000;
}

function playbackTick() {
  if (playTimer) clearInterval(playTimer);
  playTimer = setInterval(() => {
    const p = db.playback;
    if (!p.playing) return;
    p.positionMs = Math.min(p.durationMs, p.positionMs + 100 * p.speed);
    if (p.positionMs >= p.durationMs) {
      p.playing = false;
      p.positionMs = 0;
      emitAudio({ type: "playback", state: { ...p } });
      if (playTimer) clearInterval(playTimer);
      playTimer = null;
      return;
    }
    emitAudio({ type: "playback", state: { ...p } });
  }, 100);
}

/* ------------------------------------------------------------------------------------------
   Simuladores de outras telas (carregados só se existirem) e helpers das ações da lista
   ------------------------------------------------------------------------------------------ */

type AsyncCommands = Record<string, (args: Record<string, unknown>) => Promise<unknown>>;
type MockFactory = (emit: (ev: BackendEvent) => void) => AsyncCommands;

/** `ui/src/status/mock-status.ts` → `createMockStatus(emit)` etc.; ausentes = `{}`. */
const EXTERNAL_MOCKS = {
  ...import.meta.glob<Record<string, unknown>>("../status/mock-status.ts", { eager: true }),
  ...import.meta.glob<Record<string, unknown>>("../channels/mock-channels.ts", { eager: true }),
  ...import.meta.glob<Record<string, unknown>>("../calls/mock-calls.ts", { eager: true }),
  ...import.meta.glob<Record<string, unknown>>("../chat/picker/mock-picker.ts", { eager: true }),
};
const GALLERY_MOCK = Object.values(import.meta.glob<Record<string, unknown>>("../media/mock-gallery.ts", { eager: true }))[0] as
  | {
      mockGallery?: (q: GalleryQuery, sources: Iterable<{ chatName: string; messages: readonly Message[] }>) => unknown[];
      withoutMessages?: (messages: readonly Message[], keys: readonly MessageKey[]) => Message[];
    }
  | undefined;

let external: AsyncCommands | null = null;
function externalCommands(): AsyncCommands {
  if (external) return external;
  external = {};
  for (const mod of Object.values(EXTERNAL_MOCKS)) {
    for (const [name, value] of Object.entries(mod)) {
      if (!/^createMock[A-Z]/.test(name) || typeof value !== "function") continue;
      try {
        Object.assign(external, (value as MockFactory)(emit));
      } catch (e) {
        console.warn(`mock: ${name} falhou`, e);
      }
    }
  }
  return external;
}

function chatRec(a: Record<string, unknown>): ChatRec {
  const rec = db.chats.get(String(a.chat ?? a.jid ?? ""));
  if (!rec) throw new Error("Conversa não encontrada");
  return rec;
}

function changeChat(rec: ChatRec, patch: Partial<Chat>) {
  rec.chat = { ...rec.chat, ...patch };
  emit({ type: "chatsChanged" });
}

const AUDIO_DEVICES: AudioDevices = {
  inputs: [
    { id: "mic-array", name: "Matriz de microfones (Realtek)", isDefault: true },
    { id: "mic-headset", name: "Headset USB", isDefault: false },
  ],
  outputs: [
    { id: "spk-builtin", name: "Alto-falantes (Realtek)", isDefault: true },
    { id: "spk-headset", name: "Headset USB", isDefault: false },
    { id: "spk-hdmi", name: "Monitor (HDMI)", isDefault: false },
  ],
};

function profile(): Profile {
  db.profile ??= { jid: ME.jid, pushName: ME.pushName, about: "Disponível", avatarUrl: avatarSvg(ME.jid, "direct") };
  return db.profile;
}

/* ------------------------------------------------------------------------------------------
   Comandos
   ------------------------------------------------------------------------------------------ */

type Args = Record<string, unknown>;
type Handler = (a: Args) => unknown;

const str = (a: Args, k: string) => {
  const v = a[k];
  if (typeof v !== "string") throw new Error(`mock: argumento '${k}' ausente`);
  return v;
};

const listChats = () => [...db.chats.values()].map((r) => r.chat).sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.lastTs - a.lastTs);

const COMMANDS: Record<string, Handler> = {
  launch_info: () => ({ version: "0.1.0-dev", demo: true, effect: (params.get("effect") as WindowEffect | null) ?? "none" }),
  get_connection: () => db.conn,
  get_account: () => db.account,

  // Os canais seguidos do simulador de canais entram na lista (e os deixados de seguir saem).
  list_chats: () => {
    // Sem conta conectada (pareamento) não há canal nenhum: a lista vazia leva à tela do QR.
    const merge = db.account ? externalCommands().__merge_chats : undefined;
    return merge ? merge({ chats: listChats() }) : listChats();
  },
  // Canais seguidos no simulador de canais não estão em `db.chats`: procura na lista mesclada.
  get_chat: async (a) => {
    const jid = str(a, "jid");
    const own = db.chats.get(jid)?.chat;
    if (own) return own;
    const merge = externalCommands().__merge_chats;
    const all = merge ? ((await merge({ chats: [] })) as Chat[]) : [];
    return all.find((c) => c.jid === jid) ?? null;
  },
  list_messages: (a) => {
    const rec = db.chats.get(str(a, "chat"));
    if (!rec) return [];
    const msgs = ensureMessages(rec);
    const before = a.before as MessageKey | null;
    const limit = Number(a.limit ?? 50);
    let end = msgs.length;
    if (before) {
      const i = msgs.findIndex((m) => m.key.id === before.id);
      end = i < 0 ? 0 : i;
    }
    return msgs.slice(Math.max(0, end - limit), end).map((m) => structuredClone(m));
  },
  get_message: (a) => {
    const f = findMessage(a.key as MessageKey);
    return f ? structuredClone(f.msg) : null;
  },
  list_contacts: () => {
    const out: Contact[] = [];
    for (const r of db.chats.values()) {
      if (r.chat.kind !== "direct") continue;
      out.push({ jid: r.chat.jid, name: r.chat.displayName.startsWith("+") ? null : r.chat.displayName, pushName: r.chat.displayName.split(" ")[0] ?? null, displayName: r.chat.displayName, avatarUrl: r.chat.avatarUrl });
    }
    for (const p of PARTICIPANTS) out.push({ jid: p.jid, name: p.name, pushName: p.name, displayName: p.name, avatarUrl: null });
    return out;
  },

  send_text: (a) => {
    const text = str(a, "text").trim();
    if (!text) throw new Error("Mensagem vazia");
    pushOutgoing(str(a, "chat"), { type: "text", text }, (a.quoted as MessageKey | null) ?? null);
  },
  send_media: (a) => {
    const path = str(a, "path");
    const kind = a.kind as MediaKind;
    const name = baseName(path);
    const ext = name.split(".").pop()?.toLowerCase() ?? "";
    const local = db.temp.get(path) ?? (kind === "image" || kind === "sticker" ? mediaSvg(path) : null);
    pushOutgoing(
      str(a, "chat"),
      {
        type: "media",
        media: {
          ...media(kind, MIME[ext] ?? "application/octet-stream", path, { fileName: name, size: 120_000 + (hash(path) % 4_000_000), caption: (a.caption as string | null) ?? undefined }),
          localPath: path,
          localUrl: local,
          thumbnail: local,
        },
      },
      null,
    );
  },
  mark_played: (a) => {
    const key = a.key as MessageKey;
    if (key.fromMe || !findMessage(key)) return;
    replaceMessage(key, (m) => ({ ...m, status: "played" }));
    emit({ type: "messagesChanged", chat: key.chat });
  },
  mark_read: (a) => {
    const rec = db.chats.get(str(a, "chat"));
    if (!rec || rec.chat.unread === 0) return;
    rec.chat = { ...rec.chat, unread: 0 };
    emit({ type: "chatsChanged" });
  },
  // Marcar como não lida no WhatsApp põe o "ponto" (contador 1) sem mexer nas mensagens.
  mark_unread: (a) => {
    const rec = chatRec(a);
    if (rec.chat.unread === 0) changeChat(rec, { unread: 1 });
  },
  set_pinned: (a) => {
    const rec = chatRec(a);
    const pinned = !!a.pinned;
    if (pinned && !rec.chat.pinned && [...db.chats.values()].filter((r) => r.chat.pinned && !r.chat.archived).length >= 3)
      throw new Error("Você só pode fixar até 3 conversas.");
    changeChat(rec, { pinned });
  },
  set_archived: (a) => {
    const rec = chatRec(a);
    // Arquivar desafixa, como no WhatsApp.
    changeChat(rec, { archived: !!a.archived, pinned: a.archived ? false : rec.chat.pinned });
  },
  set_muted: (a) => {
    const until = a.untilSecs == null ? null : Number(a.untilSecs);
    changeChat(chatRec(a), { mutedUntil: until });
  },
  clear_chat: (a) => {
    const rec = chatRec(a);
    rec.messages = [];
    rec.chat = { ...rec.chat, lastPreview: null, lastMessage: null, unread: 0 };
    emit({ type: "messagesChanged", chat: rec.chat.jid });
    emit({ type: "chatsChanged" });
  },
  delete_chat: (a) => {
    const rec = chatRec(a);
    db.chats.delete(rec.chat.jid);
    emit({ type: "chatsChanged" });
  },
  set_chat_disappearing: (a) => {
    const secs = a.secs == null ? null : Number(a.secs);
    changeChat(chatRec(a), { disappearingSecs: secs });
  },
  download_media: (a) => {
    const key = a.key as MessageKey;
    const f = findMessage(key);
    if (!f || f.msg.content.type !== "media") throw new Error("Mensagem sem mídia");
    const m = f.msg.content.media;
    setTimeout(() => {
      const fileName = m.fileName ?? `${key.id}.${m.mime.split("/")[1]?.split(";")[0] ?? "bin"}`;
      // Falha de propósito: arquivo "falha…", `?dlfail=1` (sempre) ou ~1 em 10 (para ver o erro).
      const dlfail = params.get("dlfail");
      if (fileName.includes("falha") || dlfail === "1" || (dlfail !== "0" && Math.random() < 0.1)) {
        emit({ type: "mediaFailed", key, message: "O arquivo não está mais disponível no servidor." });
        return;
      }
      const localPath = `C:\\Users\\voce\\Downloads\\emberzap\\${fileName}`;
      const localUrl = m.kind === "image" || m.kind === "sticker" || m.kind === "gif" ? mediaSvg(key.id, m.width ?? 320, m.height ?? 240) : m.thumbnail ?? mediaSvg(key.id);
      replaceMessage(key, (msg) => (msg.content.type === "media" ? { ...msg, content: { type: "media", media: { ...msg.content.media, localPath, localUrl } } } : msg));
      emit({ type: "mediaDownloaded", key, localPath, localUrl });
    }, 1000);
  },
  react: (a) => {
    const emoji = String(a.emoji ?? "");
    replaceMessage(a.key as MessageKey, (m) => {
      const others = m.reactions.filter((r) => r.sender !== ME.jid);
      return { ...m, reactions: emoji ? [...others, { sender: ME.jid, senderName: "Você", emoji, ts: nowSecs() }] : others };
    });
  },
  revoke: (a) => replaceMessage(a.key as MessageKey, (m) => ({ ...m, content: { type: "revoked" }, reactions: [] }), true),
  pin_message: (a) => {
    const key = a.key as MessageKey;
    const list = (mockPins.get(key.chat) ?? []).filter((p) => p.key.id !== key.id);
    if (a.pinned) list.unshift({ key, expiresAt: nowSecs() + Number(a.durationSecs ?? 0) });
    mockPins.set(key.chat, list.slice(0, 3));
    emit({ type: "messagesChanged", chat: key.chat });
  },
  list_pinned: (a) => {
    const chat = str(a, "chat");
    const messages = db.chats.get(chat)?.messages ?? [];
    return (mockPins.get(chat) ?? []).flatMap((p) => {
      const message = messages.find((m) => m.key.id === p.key.id);
      return message ? [{ message, expiresAt: p.expiresAt }] : [];
    });
  },
  message_sticker_favorite: (a) => {
    const key = a.key as MessageKey;
    const message = (db.chats.get(key.chat)?.messages ?? []).find((m) => m.key.id === key.id);
    return message?.content.type === "media" && message.content.media.kind === "sticker" ? { id: `mock-${key.id}`, favorite: false } : null;
  },
  group_participants: (a) => {
    const messages = db.chats.get(str(a, "chat"))?.messages ?? [];
    const seen = new Map<Jid, string>();
    for (const m of messages) if (!m.key.fromMe && m.senderName) seen.set(m.sender, m.senderName);
    return [...seen].map(([jid, name]) => ({ jid, name, pushName: null, saved: true }));
  },
  save_file_as: (a) => console.info("[mock] salvar como", a.path, "→", a.dest),
  share_file: (a) => console.info("[mock] compartilhar", a.path),
  edit_message: (a) => {
    const text = str(a, "text");
    replaceMessage(a.key as MessageKey, (m) => (m.content.type === "text" ? { ...m, content: { type: "text", text }, edited: true } : m), true);
  },
  set_typing: () => undefined,
  subscribe_presence: (a) => {
    const jid = str(a, "jid");
    const online = hash(jid) % 3 === 0;
    setTimeout(() => emit({ type: "presence", jid, online, lastSeen: online ? null : nowSecs() - (hash(jid) % 7200) }), 300);
  },
  fetch_full_avatar: (a) => db.chats.get(str(a, "jid"))?.chat.avatarUrl ?? null,
  fetch_avatar: (a) => {
    const rec = db.chats.get(str(a, "jid"));
    if (!rec || rec.chat.avatarUrl || rec.seed.photo !== "fetch") return;
    setTimeout(() => {
      rec.chat = { ...rec.chat, avatarUrl: rec.photoUrl };
      emit({ type: "contactsChanged" });
    }, 300 + (hash(rec.chat.jid) % 900));
  },

  request_pairing_code: (a) => {
    const digits = str(a, "phone").replace(/\D/g, "");
    if (digits.length < 10 || digits.length > 15) throw new Error("Número de telefone inválido. Use o formato internacional, ex.: +55 11 91234-5678.");
    if (!["waitingForQr", "pairingCode", "loggedOut", "starting"].includes(db.conn.state)) throw new Error("Já existe uma conta conectada.");
    stopQr();
    const token = ++flowToken;
    setConn({ state: "pairingCode", code: randomPairCode(), expiresInSecs: 160 });
    if (params.get("pairing")) return;
    setTimeout(() => token === flowToken && void connectAndSync(token), 8000);
  },
  reconnect: () => {
    const token = ++flowToken;
    setConn({ state: "connecting" });
    setTimeout(() => token === flowToken && setConn({ state: "online" }), 1100);
  },
  logout: () => {
    const token = ++flowToken;
    if (lifeTimer) clearInterval(lifeTimer);
    lifeTimer = null;
    db.chats.clear();
    db.account = null;
    db.activeChat = null;
    setConn({ state: "loggedOut" });
    emit({ type: "chatsChanged" });
    setTimeout(() => {
      if (token !== flowToken) return;
      showQr(true, !!params.get("pairing"), token);
      if (params.get("pairing")) return;
      setTimeout(() => token === flowToken && void connectAndSync(token), 6000);
    }, 1200);
  },

  add_account: () => console.info("[mock] adicionar conta (abre outra janela no app)"),
  remove_account: () => console.info("[mock] remover esta conta"),
  account_mode: () => ({ removable: params.get("conta") === "extra", several: params.has("conta") }),

  open_path: (a) => console.info("[mock] abrir", a.path),
  reveal_path: (a) => console.info("[mock] mostrar no Explorer", a.path),
  open_logs_folder: () => console.info("[mock] abrir pasta de logs"),
  // Armazenamento: números de exemplo parecidos com uma conta de verdade.
  media_storage: () => ({
    path: "C:\Users\voce\AppData\Local\emberzap\media",
    folders: [
      { folder: "stickers", files: 312, bytes: 38_400_000 },
      { folder: "chats", files: 140, bytes: 61_000_000 },
      { folder: "groups", files: 220, bytes: 92_500_000 },
      { folder: "community", files: 18, bytes: 6_200_000 },
      { folder: "status", files: 34, bytes: 51_000_000 },
      { folder: "status-saved", files: 3, bytes: 4_100_000 },
      { folder: "links", files: 25, bytes: 1_300_000 },
      { folder: "other", files: params.has("antigo") ? 1078 : 0, bytes: params.has("antigo") ? 581_600_000 : 0 },
    ],
  }),
  tidy_media: () => ({ moved: params.has("antigo") ? 785 : 0, deduplicated: 158, filesRemoved: 293, bytesRemoved: 441_000_000, statusesRemoved: 257 }),
  open_media_folder: () => console.info("[mock] abrir pasta de mídia"),
  // No navegador não há fonte de verdade para servir: devolve o caminho e nenhuma URL nova
  // (a embutida continua valendo).
  import_emoji_font: (a) => ({ path: String(a.sourcePath), url: "" }),
  open_url: (a) => {
    window.open(String(a.url), "_blank", "noopener");
  },
  save_temp: (a) => {
    const name = str(a, "fileName");
    const path = `C:\\Users\\voce\\AppData\\Local\\Temp\\emberzap\\${Date.now()}-${name}`;
    const ext = name.split(".").pop()?.toLowerCase() ?? "";
    db.temp.set(path, `data:${MIME[ext] ?? "application/octet-stream"};base64,${String(a.bytesBase64 ?? "")}`);
    return path;
  },

  voice_start: () => {
    if (db.recording) return;
    const startedAt = Date.now();
    const timer = setInterval(() => {
      emitAudio({ type: "recording", level: Math.round(15 + Math.random() * 80), elapsedMs: Date.now() - startedAt });
    }, 100);
    db.recording = { startedAt, timer };
  },
  voice_stop: (a): VoiceNote | null => {
    const rec = db.recording;
    if (!rec) return null;
    clearInterval(rec.timer);
    db.recording = null;
    const chat = (a.chat as Jid | null) ?? null;
    if (!chat) return null;
    const durationSecs = Math.max(1, Math.round((Date.now() - rec.startedAt) / 1000));
    const waveform = Array.from({ length: 64 }, () => Math.round(10 + Math.random() * 85));
    const path = `C:\\Users\\voce\\AppData\\Local\\Temp\\emberzap\\voz-${Date.now()}.ogg`;
    pushOutgoing(chat, { type: "media", media: { ...media("voice", "audio/ogg; codecs=opus", path, { size: durationSecs * 2400 }), durationSecs, waveform, localPath: path } }, null);
    return { path, durationSecs, waveform };
  },
  audio_play: (a) => {
    const path = str(a, "path");
    db.playback = { path, positionMs: 0, durationMs: durationOf(path), playing: true, speed: db.playback.speed };
    emitAudio({ type: "playback", state: { ...db.playback } });
    playbackTick();
  },
  audio_toggle: () => {
    if (!db.playback.path) return;
    db.playback.playing = !db.playback.playing;
    emitAudio({ type: "playback", state: { ...db.playback } });
    if (db.playback.playing) playbackTick();
  },
  audio_stop: () => {
    db.playback = { ...db.playback, path: null, positionMs: 0, playing: false };
    emitAudio({ type: "playback", state: { ...db.playback } });
  },
  audio_seek: (a) => {
    db.playback.positionMs = Math.max(0, Math.min(db.playback.durationMs, Number(a.positionMs ?? 0)));
    emitAudio({ type: "playback", state: { ...db.playback } });
  },
  audio_speed: (a) => {
    db.playback.speed = Number(a.speed ?? 1);
    emitAudio({ type: "playback", state: { ...db.playback } });
  },
  audio_state: () => ({ ...db.playback }),

  get_settings: () => structuredClone(withImageUrls(db.settings)),
  set_settings: (a) => {
    const next = withSettingsDefaults(a.settings as Settings);
    if (next.appIcon === "custom" && !next.customIconPath) throw new Error("Escolha uma imagem para o ícone do programa.");
    db.settings = next;
    try {
      // O data URL das imagens fica no mapa de arquivos; aqui só o caminho.
      const strip = (b: ChatBackground): ChatBackground => (b.imagePath ? { ...b, imageUrl: null } : b);
      const slim = {
        ...next,
        chatBackgroundDark: strip(next.chatBackgroundDark),
        chatBackgroundLight: strip(next.chatBackgroundLight),
        chatBackgroundOverrides: Object.fromEntries(Object.entries(next.chatBackgroundOverrides).map(([k, b]) => [k, strip(b)])),
      };
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(slim));
    } catch {
      /* sem storage: fica só em memória */
    }
    console.info("[mock] ícone do programa:", next.appIcon, next.customIconPath ?? "");
  },
  import_background: (a) => importFile(str(a, "sourcePath"), "backgrounds"),
  import_app_icon: (a) => importFile(str(a, "sourcePath"), "icon", "custom.png"),
  get_profile: () => ({ ...profile() }),
  set_push_name: (a) => {
    const name = str(a, "name").trim();
    if (!name) throw new Error("O nome não pode ficar vazio.");
    if (name.length > 25) throw new Error("Use até 25 caracteres.");
    db.profile = { ...profile(), pushName: name };
    db.account = { ...(db.account ?? ME), pushName: name };
    emit({ type: "account", account: db.account });
  },
  set_about: (a) => {
    db.profile = { ...profile(), about: str(a, "text").slice(0, 139) };
  },
  set_profile_picture: (a) => {
    const src = str(a, "sourcePath");
    const url = db.temp.get(src) ?? db.files.get(src);
    if (!url?.startsWith("data:image/")) throw new Error("O arquivo escolhido não é uma imagem.");
    db.profile = { ...profile(), avatarUrl: url };
  },
  remove_profile_picture: () => {
    db.profile = { ...profile(), avatarUrl: null };
  },
  get_privacy: () => ({ ...db.privacy }),
  set_privacy: (a) => {
    const key = str(a, "key") as keyof PrivacySettings;
    if (!(key in db.privacy) || key === "defaultDisappearingSecs") throw new Error(`Configuração desconhecida: ${key}`);
    db.privacy = { ...db.privacy, [key]: String(a.value) };
  },
  set_default_disappearing: (a) => {
    db.privacy = { ...db.privacy, defaultDisappearingSecs: a.secs == null ? null : Number(a.secs) };
  },
  get_blocklist: () => db.blocked.map((c) => ({ ...c })),
  block: (a) => {
    const jid = str(a, "jid");
    if (db.blocked.some((c) => c.jid === jid)) return;
    const rec = db.chats.get(jid);
    db.blocked = [...db.blocked, { jid, name: rec?.chat.displayName ?? null, pushName: null, displayName: rec?.chat.displayName ?? jid, avatarUrl: rec?.chat.avatarUrl ?? null }];
  },
  unblock: (a) => {
    const jid = str(a, "jid");
    db.blocked = db.blocked.filter((c) => c.jid !== jid);
  },
  list_audio_devices: () => structuredClone(AUDIO_DEVICES),
  test_audio_output: () => console.info("[mock] som de teste em", db.settings.outputDevice ?? "padrão do Windows"),

  list_gallery: (a) => {
    const query = a.query as GalleryQuery;
    if (!GALLERY_MOCK?.mockGallery) return [];
    const recs = [...db.chats.values()].filter((r) => !r.seed.synthetic && (!query.chat || r.chat.jid === query.chat));
    // Conversas de enchimento (`?chats=N`) ficam de fora: montar 3000 históricos só para a galeria
    // não ajuda em nada.
    return GALLERY_MOCK.mockGallery(
      query,
      recs.map((r) => ({ chatName: r.chat.displayName, messages: ensureMessages(r) })),
    ).map((i) => structuredClone(i));
  },
  delete_for_me: (a) => {
    const keys = (a.keys as MessageKey[]) ?? [];
    const chats = new Set(keys.map((k) => k.chat));
    for (const jid of chats) {
      const rec = db.chats.get(jid);
      if (!rec?.messages) continue;
      const mine = keys.filter((k) => k.chat === jid);
      rec.messages = GALLERY_MOCK?.withoutMessages
        ? GALLERY_MOCK.withoutMessages(rec.messages, mine)
        : rec.messages.filter((m) => !mine.some((k) => k.id === m.key.id));
      touchChat(rec);
      emit({ type: "messagesChanged", chat: jid });
    }
    emit({ type: "chatsChanged" });
  },

  // Sem os simuladores das telas de status/canais/ligações: respostas vazias plausíveis.
  list_statuses: () => ({ mine: [], recent: [], viewed: [], muted: [] }),
  list_calls: () => [],
  active_call: () => null,
  recommended_channels: () => [],
  search_channels: () => [],

  // Menu ⋮ da conversa e modo de seleção.
  export_chat: (a) => {
    const path = str(a, "path");
    const final = a.includeMedia ? path.replace(/\.[a-z]+$/i, ".zip") : path;
    const rec = chatRec(a);
    console.info("[mock] exportar", rec.chat.displayName, a.format, final, `${ensureMessages(rec).length} mensagens`);
    return final;
  },
  report_chat: (a) => {
    const rec = chatRec(a);
    console.info("[mock] denunciar", rec.chat.jid, a.block ? "+ bloquear" : "");
    if (a.block && !db.blocked.some((c) => c.jid === rec.chat.jid))
      db.blocked = [...db.blocked, { jid: rec.chat.jid, name: null, pushName: rec.chat.displayName, displayName: rec.chat.displayName, avatarUrl: rec.chat.avatarUrl }];
  },
  forward_messages: (a) => {
    const keys = (a.keys as MessageKey[]) ?? [];
    const to = (a.toChats as Jid[]) ?? [];
    if (!to.length) throw new Error("Escolha uma conversa.");
    for (const jid of to)
      for (const k of keys) {
        const f = findMessage(k);
        if (!f) continue;
        const m = pushOutgoing(jid, structuredClone(f.msg.content), null);
        m.forwarded = f.msg.forwarded === "no" ? "once" : "many";
      }
  },
  star_messages: (a) => {
    const keys = (a.keys as MessageKey[]) ?? [];
    for (const k of keys) if (findMessage(k)) replaceMessage(k, (m) => ({ ...m, starred: !!a.starred }));
  },
  get_message_info: (a) => {
    const key = a.key as MessageKey;
    const f = findMessage(key);
    const rec = db.chats.get(key.chat);
    const group = rec?.chat.kind === "group";
    const ts = f?.msg.timestamp ?? Math.floor(Date.now() / 1000);
    const status = f?.msg.status ?? "sent";
    const reached = status === "delivered" || status === "read" || status === "played";
    const read = status === "read" || status === "played";
    const people = group ? PARTICIPANTS.map((p, i) => ({ jid: p.jid, name: p.name, saved: i % 3 !== 2 })) : rec ? [{ jid: rec.chat.jid, name: rec.chat.displayName, saved: true }] : [];
    const recipients = reached
      ? people.map((p, i) => ({
          ...p,
          avatarUrl: null,
          deliveredAt: ts + 5 + i,
          readAt: read && (!group || i % 2 === 0) ? ts + 60 + i * 40 : null,
          playedAt: null,
        }))
      : [];
    return { group, recipients, expected: group ? PARTICIPANTS.length + 2 : 1 };
  },
  list_group_members: () =>
    [...db.chats.values()].filter((r) => r.chat.kind === "group").map((r) => ({ chat: r.chat.jid, names: PARTICIPANTS.map((p) => p.name) })),
  list_starred: (a) => {
    const jid = (a.chat as Jid | null) ?? null;
    const recs = jid ? [db.chats.get(jid)].filter(Boolean) : [...db.chats.values()].filter((r) => r.messages);
    return recs.flatMap((r) => ensureMessages(r!).filter((m) => m.starred)).map((m) => structuredClone(m));
  },

  // Listas de conversas ("Adicionar à lista", filtro ▾).
  list_chat_lists: () =>
    db.chatLists.map((l) => ({ ...l, chatCount: [...db.chats.values()].filter((r) => r.chat.lists.includes(l.id)).length })),
  create_chat_list: (a) => {
    const name = str(a, "name").trim();
    if (!name) throw new Error("Dê um nome para a lista.");
    if (db.chatLists.some((l) => l.name.toLowerCase() === name.toLowerCase())) throw new Error("Já existe uma lista com esse nome.");
    const list = { id: `lista-${Date.now().toString(36)}`, name, color: (a.color as string | null) ?? null };
    db.chatLists = [...db.chatLists, list];
    return { ...list, chatCount: 0 };
  },
  rename_chat_list: (a) => {
    const id = str(a, "id");
    const name = str(a, "name").trim();
    if (!name) throw new Error("Dê um nome para a lista.");
    db.chatLists = db.chatLists.map((l) => (l.id === id ? { ...l, name } : l));
  },
  delete_chat_list: (a) => {
    const id = str(a, "id");
    db.chatLists = db.chatLists.filter((l) => l.id !== id);
    for (const r of db.chats.values()) if (r.chat.lists.includes(id)) r.chat = { ...r.chat, lists: r.chat.lists.filter((x) => x !== id) };
    emit({ type: "chatsChanged" });
  },
  set_chat_in_list: (a) => {
    const rec = chatRec(a);
    const id = str(a, "listId");
    if (!db.chatLists.some((l) => l.id === id)) throw new Error("Lista não encontrada.");
    const has = rec.chat.lists.includes(id);
    if (!!a.inList === has) return;
    changeChat(rec, { lists: a.inList ? [...rec.chat.lists, id] : rec.chat.lists.filter((x) => x !== id) });
  },

  set_unread_badge: (a) => {
    db.badge = Number(a.count ?? 0);
  },
  set_active_chat: (a) => {
    db.activeChat = (a.jid as Jid | null) ?? null;
  },
};

let booted = false;
function ensureBoot() {
  if (booted) return;
  booted = true;
  void boot();
}

export const mockInvoke: Invoker = async <T>(cmd: string, args?: Record<string, unknown>): Promise<T> => {
  ensureBoot();
  // Os simuladores das outras telas vencem nos comandos delas; lista e contatos são daqui.
  const ext = cmd.startsWith("__") || cmd === "list_chats" || cmd === "list_contacts" ? undefined : externalCommands()[cmd];
  if (ext) return (await ext(args ?? {})) as T;
  const handler = COMMANDS[cmd];
  await sleep(15 + Math.random() * 45);
  if (!handler) throw new Error(`mock: comando ${cmd} não simulado`);
  return handler(args ?? {}) as T;
};

export const mockListen: Listener = async <T>(event: string, handler: (payload: T) => void) => {
  ensureBoot();
  let set = handlers.get(event);
  if (!set) handlers.set(event, (set = new Set()));
  // Um embrulho por registro, como o id do Tauri: registrar a mesma função duas vezes (StrictMode)
  // e cancelar uma não pode derrubar a outra.
  const h = (p: unknown) => handler(p as T);
  set.add(h);
  return () => {
    set.delete(h);
  };
};

if (typeof window !== "undefined") {
  (window as unknown as Record<string, unknown>).__fzMock = {
    emit,
    openChat: (jid: Jid) => emitRaw("app://open-chat", { jid }),
    incoming: (jid: Jid, text: string) => incoming(jid, text),
    listeners: () => Object.fromEntries([...handlers].map(([k, v]) => [k, v.size])),
    sampleBackground,
    db,
  };
}
