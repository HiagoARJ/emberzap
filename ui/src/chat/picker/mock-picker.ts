// Simulação do backend do painel de expressões, para o navegador (`pnpm dev`) e o laboratório.
// Figurinhas e GIFs são desenhos FICTÍCIOS gerados aqui (SVG em data URL): bichinhos redondos com
// carinha e uma palavra; os "animados" balançam com SMIL, os GIFs são cartões com formas que se
// movem. Nada de imagem real.
//
// Uso em `lib/mock.ts` (EXTERNAL_MOCKS):
//   ...import.meta.glob<Record<string, unknown>>("../chat/picker/mock-picker.ts", { eager: true }),
import type { BackendEvent, Media, PickerMediaItem, PickerSource, StickerPack } from "@/lib/types";

type Emit = (ev: BackendEvent) => void;
// eslint-disable-next-line @typescript-eslint/no-explicit-any -- assinatura pedida pelo `mock.ts`
type Commands = Record<string, (args: any) => Promise<unknown>>;

export interface MockPickerOptions {
  /** Quantidade de figurinhas recentes e de GIFs (o laboratório usa `?n=`). */
  count?: number;
  /** Sem espera artificial (testes). */
  instant?: boolean;
  /** Atraso do "download" das figurinhas que chegam só com a miniatura (ms). */
  downloadMs?: number;
}

function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const PALETTE = ["#ffb703", "#fb8500", "#8ecae6", "#219ebc", "#90be6d", "#f28482", "#cdb4db", "#ffafcc", "#a3e635", "#fcd34d", "#7dd3fc", "#f9a8d4"];
const MOODS: { word: string; emojis: string[] }[] = [
  { word: "oi!", emojis: ["👋", "😀"] },
  { word: "kkkk", emojis: ["😂", "🤣"] },
  { word: "amei", emojis: ["❤️", "😍"] },
  { word: "valeu", emojis: ["🙏", "👍"] },
  { word: "sério?", emojis: ["😮", "🤔"] },
  { word: "tmj", emojis: ["🤝", "💪"] },
  { word: "bom dia", emojis: ["☀️", "😊"] },
  { word: "boa noite", emojis: ["🌙", "😴"] },
  { word: "parabéns", emojis: ["🎉", "🥳"] },
  { word: "aff", emojis: ["🙄", "😒"] },
  { word: "chorei", emojis: ["😢", "😭"] },
  { word: "bravo", emojis: ["😡", "😠"] },
  { word: "partiu", emojis: ["🚀", "😎"] },
  { word: "socorro", emojis: ["😱", "🆘"] },
];

const svgUrl = (svg: string) => `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;

/** Figurinha 512×512 transparente: corpo redondo com contorno branco, carinha e uma palavra. */
export function stickerSvg(seed: number, animated: boolean, blurred = false): string {
  const r = rng(seed * 7919 + 13);
  const fill = PALETTE[Math.floor(r() * PALETTE.length)]!;
  const mood = MOODS[seed % MOODS.length]!;
  const shape = Math.floor(r() * 3);
  const body =
    shape === 0
      ? `<circle cx="256" cy="236" r="170"/>`
      : shape === 1
        ? `<rect x="96" y="80" width="320" height="310" rx="120"/>`
        : `<path d="M256 60c110 0 180 80 180 180s-70 160-180 160S76 340 76 240 146 60 256 60z"/>`;
  const mouth = ["M206 270q50 50 100 0", "M216 280h80", "M206 290q50-40 100 0", "M226 262q30 60 60 0z"][Math.floor(r() * 4)]!;
  const anim = animated
    ? `<animateTransform attributeName="transform" type="rotate" values="-9 256 300;9 256 300;-9 256 300" dur="1.1s" repeatCount="indefinite"/>`
    : "";
  const blur = blurred ? `<filter id="b"><feGaussianBlur stdDeviation="14"/></filter>` : "";
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">${blur}<g${blurred ? ' filter="url(#b)"' : ""}><g>${anim}` +
      `<g fill="${fill}" stroke="#fff" stroke-width="18" stroke-linejoin="round">${body}</g>` +
      `<ellipse cx="206" cy="210" rx="16" ry="24" fill="#222"/><ellipse cx="306" cy="210" rx="16" ry="24" fill="#222"/>` +
      `<path d="${mouth}" fill="none" stroke="#222" stroke-width="12" stroke-linecap="round"/></g>` +
      `<g transform="rotate(-6 256 440)"><rect x="96" y="396" width="320" height="84" rx="42" fill="#fff"/>` +
      `<text x="256" y="452" font-family="Segoe UI, sans-serif" font-size="48" font-weight="800" text-anchor="middle" fill="#222">${mood.word}</text></g></g></svg>`,
  );
}

/** "GIF" fictício: cartão w×h com degradê, bolhas que se movem e uma palavra grande. */
export function gifSvg(seed: number, w: number, h: number, animated: boolean): string {
  const r = rng(seed * 104729 + 7);
  const a = PALETTE[Math.floor(r() * PALETTE.length)]!;
  const b = PALETTE[Math.floor(r() * PALETTE.length)]!;
  const word = MOODS[seed % MOODS.length]!.word.toUpperCase();
  let dots = "";
  for (let i = 0; i < 4; i++) {
    const cx = Math.round(r() * w);
    const cy = Math.round(r() * h);
    const rad = Math.round(12 + r() * Math.min(w, h) * 0.18);
    const dx = Math.round((r() - 0.5) * w * 0.6);
    const move = animated
      ? `<animateTransform attributeName="transform" type="translate" values="0 0;${dx} ${Math.round(-dx / 2)};0 0" dur="${(1.4 + r()).toFixed(1)}s" repeatCount="indefinite"/>`
      : "";
    dots += `<circle cx="${cx}" cy="${cy}" r="${rad}" fill="#fff" opacity=".28">${move}</circle>`;
  }
  const size = Math.round(Math.min(w / (word.length * 0.62), h * 0.34));
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">` +
      `<stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs>` +
      `<rect width="${w}" height="${h}" fill="url(#g)"/>${dots}` +
      `<text x="${w / 2}" y="${h / 2 + size / 3}" font-family="Segoe UI, sans-serif" font-size="${size}" font-weight="900" text-anchor="middle" fill="#fff" stroke="#0006" stroke-width="2">${word}</text></svg>`,
  );
}

function media(kind: "sticker" | "gif", w: number, h: number, local: string | null, thumb: string | null, id: string): Media {
  return {
    kind,
    mime: kind === "sticker" ? "image/webp" : "image/gif",
    fileName: null,
    size: kind === "sticker" ? 18_000 : 240_000,
    caption: null,
    durationSecs: kind === "gif" ? 3 : null,
    width: w,
    height: h,
    thumbnail: thumb,
    localPath: local ? `C:\\mock\\picker\\${id}.${kind === "sticker" ? "webp" : "mp4"}` : null,
    localUrl: local,
    waveform: null,
    // Algumas figurinhas com som, para o selo do painel.
    hasAudio: kind === "sticker" && id.length % 3 === 0,
  };
}

interface Db {
  items: Map<string, PickerMediaItem>;
  recentStickers: string[];
  recentGifs: string[];
  packs: (StickerPack & { ids: string[] })[];
  /** Itens que chegam só com a miniatura; o arquivo "baixa" depois de listados. */
  pending: Map<string, string>;
}

export function buildMockPickerDb(count = 23): Db {
  const db: Db = { items: new Map(), recentStickers: [], recentGifs: [], packs: [], pending: new Map() };
  const now = Math.floor(Date.now() / 1000);
  const sticker = (id: string, seed: number, opts: { animated?: boolean; favorite?: boolean; pending?: boolean; lastUsed?: number | null }) => {
    const full = stickerSvg(seed, !!opts.animated);
    const thumb = opts.animated || opts.pending ? stickerSvg(seed, false, !!opts.pending) : null;
    const it: PickerMediaItem = {
      id,
      kind: "sticker",
      media: media("sticker", 512, 512, opts.pending ? null : full, thumb, id),
      favorite: !!opts.favorite,
      lastUsed: opts.lastUsed ?? null,
      emojis: MOODS[seed % MOODS.length]!.emojis,
    };
    if (opts.pending) db.pending.set(id, full);
    db.items.set(id, it);
    return id;
  };
  for (let i = 0; i < count; i++) {
    db.recentStickers.push(
      sticker(`st-r${i}`, i, { animated: i % 4 === 1, favorite: i % 5 === 0, pending: i % 7 === 3, lastUsed: i % 3 === 2 ? null : now - i * 1800 }),
    );
  }
  for (let i = 0; i < 6; i++) sticker(`st-f${i}`, 40 + i, { animated: i % 2 === 0, favorite: true, lastUsed: null });
  const packNames = ["Bichinhos redondos", "Reações do dia", "Frases rápidas"];
  packNames.forEach((name, p) => {
    const ids: string[] = [];
    const n = 14 + p * 6;
    for (let i = 0; i < n; i++) ids.push(sticker(`pk${p}-${i}`, 100 + p * 50 + i, { animated: p === 1 && i % 2 === 0, pending: i % 6 === 5 }));
    db.packs.push({ id: `pack-${p}`, name, tray: stickerSvg(100 + p * 50, false), itemCount: ids.length, ids });
  });
  const shapes: [number, number][] = [
    [480, 270],
    [400, 400],
    [360, 480],
    [480, 360],
    [300, 400],
    [480, 240],
  ];
  for (let i = 0; i < Math.max(count, 6) + 5; i++) {
    const [w, h] = shapes[i % shapes.length]!;
    const id = `gif-${i}`;
    db.items.set(id, {
      id,
      kind: "gif",
      media: media("gif", w, h, gifSvg(i, w, h, true), gifSvg(i, w, h, false), id),
      favorite: false,
      lastUsed: now - i * 3600,
      emojis: MOODS[i % MOODS.length]!.emojis,
    });
    db.recentGifs.push(id);
  }
  return db;
}

const clone = <T>(x: T): T => structuredClone(x);

function matches(it: PickerMediaItem, search: string) {
  const q = search.trim().toLowerCase();
  if (!q) return true;
  const word = MOODS.find((m) => m.emojis.some((e) => it.emojis.includes(e)))?.word ?? "";
  return word.includes(q) || it.emojis.some((e) => q.includes(e));
}

export function createMockPicker(emit: Emit, options: MockPickerOptions = {}): Commands {
  const db = buildMockPickerDb(options.count ?? 23);
  const wait = () => (options.instant ? Promise.resolve() : new Promise((r) => setTimeout(r, 20 + Math.random() * 40)));
  const downloadMs = options.downloadMs ?? 1400;

  const scheduleDownloads = (ids: string[]) => {
    let i = 0;
    ids.forEach((id) => {
      const url = db.pending.get(id);
      if (!url) return;
      db.pending.delete(id);
      const delay = downloadMs + i++ * 120;
      setTimeout(() => {
        const it = db.items.get(id);
        if (!it) return;
        it.media = { ...it.media, localUrl: url, localPath: `C:\\mock\\picker\\${id}.webp` };
        emit({ type: "mediaDownloaded", key: { chat: "picker", id, fromMe: false }, localPath: it.media.localPath!, localUrl: url });
      }, delay);
    });
  };

  const idsOf = (source: PickerSource): string[] => {
    if (source === "recentStickers") return db.recentStickers;
    if (source === "recentGifs") return db.recentGifs;
    if (source === "favoriteStickers") return [...db.items.values()].filter((it) => it.kind === "sticker" && it.favorite).map((it) => it.id);
    if (typeof source === "object" && source && "pack" in source) return db.packs.find((p) => p.id === source.pack)?.ids ?? [];
    throw new Error("Origem desconhecida");
  };

  return {
    list_picker_media: async ({ source, search }: { source: PickerSource; search: string | null }) => {
      await wait();
      const items = idsOf(source)
        .map((id) => db.items.get(id)!)
        .filter((it) => it && matches(it, search ?? ""));
      scheduleDownloads(items.map((it) => it.id));
      return clone(items);
    },
    list_sticker_packs: async () => {
      await wait();
      return clone(db.packs.map(({ ids: _ids, ...p }) => p));
    },
    send_picker_media: async ({ id }: { chat: string; id: string; quoted: unknown }) => {
      await wait();
      const it = db.items.get(id);
      if (!it) throw new Error("Figurinha não encontrada");
      it.lastUsed = Math.floor(Date.now() / 1000);
      const list = it.kind === "gif" ? db.recentGifs : db.recentStickers;
      const at = list.indexOf(id);
      if (at >= 0) list.splice(at, 1);
      list.unshift(id);
      return null;
    },
    set_sticker_favorite: async ({ id, favorite }: { id: string; favorite: boolean }) => {
      await wait();
      const it = db.items.get(id);
      if (!it) throw new Error("Figurinha não encontrada");
      it.favorite = !!favorite;
      return null;
    },
    create_sticker: async ({ sourcePath }: { sourcePath: string }) => {
      await wait();
      if (!sourcePath) throw new Error("Escolha uma imagem");
      return `${String(sourcePath).replace(/\.[^.\\/]+$/, "")}-figurinha.webp`;
    },
    create_video_sticker: async ({ sourcePath }: { sourcePath: string }) => {
      await wait();
      if (!sourcePath) throw new Error("Escolha um vídeo");
      return `${String(sourcePath).replace(/\.[^.\\/]+$/, "")}-animada.webp`;
    },
  };
}
