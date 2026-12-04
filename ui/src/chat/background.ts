/**
 * Fundo da área de mensagens: resolução, validação e presets. Puro (sem DOM, sem store) — o
 * desenho fica em `ChatBackdrop.tsx`, o editor em `settings/BackgroundEditor.tsx`.
 *
 *   resolveChatBackground(settings, jid, "dark")   → override da conversa › padrão do tema
 *   normalizeBackground(bg)                        → cores `#rrggbb`, limites de dim/blur/ângulo
 *   backgroundFill(bg)                             → `background` CSS da camada de cor
 *   BACKGROUND_PRESETS.dark / .light               → ~12 opções, o padrão primeiro
 */
import { DEFAULT_CHAT_BACKGROUND, type ChatBackground, type Jid, type Settings } from "@/lib/types";

export type BackgroundTheme = "dark" | "light";

export const DIM_MAX = 80;
export const BLUR_MAX = 20;

const HEX6 = /^#[0-9a-f]{6}$/i;
const HEX3 = /^#[0-9a-f]{3}$/i;

/** `#abc`/`#AABBCC`/`aabbcc` → `#aabbcc`; qualquer outra coisa → `null`. */
export function normalizeHex(v: unknown): string | null {
  if (typeof v !== "string") return null;
  let s = v.trim();
  if (!s.startsWith("#")) s = `#${s}`;
  if (HEX3.test(s)) s = `#${s[1]}${s[1]}${s[2]}${s[2]}${s[3]}${s[3]}`;
  return HEX6.test(s) ? s.toLowerCase() : null;
}

export const isHexColor = (v: unknown): v is string => typeof v === "string" && HEX6.test(v);

const clamp = (v: unknown, min: number, max: number, fallback: number) => {
  const n = typeof v === "number" && Number.isFinite(v) ? v : fallback;
  return Math.round(Math.min(max, Math.max(min, n)));
};

/** Ângulo em 0–359. */
export function normalizeAngle(v: unknown): number {
  const n = typeof v === "number" && Number.isFinite(v) ? Math.round(v) : DEFAULT_CHAT_BACKGROUND.angle;
  return ((n % 360) + 360) % 360;
}

/**
 * Deixa o fundo sempre desenhável: cores válidas, números nos limites e o tipo coerente com o
 * que tem (degradê sem 2ª cor vira sólido; imagem sem caminho nem URL e sólido sem cor viram
 * "default"). Aceita lixo de configuração antiga sem quebrar.
 */
export function normalizeBackground(bg: Partial<ChatBackground> | null | undefined): ChatBackground {
  const b = bg ?? {};
  const color = normalizeHex(b.color);
  const color2 = normalizeHex(b.color2);
  const imagePath = typeof b.imagePath === "string" && b.imagePath ? b.imagePath : null;
  const imageUrl = typeof b.imageUrl === "string" && b.imageUrl ? b.imageUrl : null;
  let kind: ChatBackground["kind"] = b.kind === "solid" || b.kind === "gradient" || b.kind === "image" ? b.kind : "default";
  if (kind === "gradient" && color && !color2) kind = "solid";
  if ((kind === "solid" || kind === "gradient") && !color) kind = "default";
  if (kind === "image" && !imagePath && !imageUrl) kind = "default";
  return {
    kind,
    color,
    color2,
    angle: normalizeAngle(b.angle),
    imagePath,
    imageUrl,
    doodles: typeof b.doodles === "boolean" ? b.doodles : DEFAULT_CHAT_BACKGROUND.doodles,
    dim: clamp(b.dim, 0, DIM_MAX, 0),
    blur: clamp(b.blur, 0, BLUR_MAX, 0),
  };
}

/** Fundo efetivo de uma conversa: o dela (vale nos dois temas) ou o padrão do tema atual. */
export function resolveChatBackground(
  settings: Pick<Settings, "chatBackgroundDark" | "chatBackgroundLight" | "chatBackgroundOverrides">,
  jid: Jid | null,
  theme: BackgroundTheme,
): ChatBackground {
  const own = jid ? settings.chatBackgroundOverrides?.[jid] : undefined;
  if (own) return normalizeBackground(own);
  return normalizeBackground(theme === "dark" ? settings.chatBackgroundDark : settings.chatBackgroundLight);
}

/** `background` da camada de cor; `null` = cor do tema (`--chat-bg`). */
export function backgroundFill(bg: ChatBackground): string | null {
  if (bg.kind === "solid" && bg.color) return bg.color;
  if (bg.kind === "gradient" && bg.color && bg.color2) return `linear-gradient(${bg.angle}deg, ${bg.color}, ${bg.color2})`;
  return null;
}

/** Mesma aparência (para marcar o preset escolhido). */
export function sameLook(a: ChatBackground, b: ChatBackground): boolean {
  if (a.kind !== b.kind) return false;
  switch (a.kind) {
    case "default":
      return true;
    case "solid":
      return a.color === b.color;
    case "gradient":
      return a.color === b.color && a.color2 === b.color2 && a.angle === b.angle;
    case "image":
      return (a.imagePath ?? a.imageUrl) === (b.imagePath ?? b.imageUrl);
  }
}

/** Identidade estável para trocar de camada só quando o desenho muda de fato. */
export function backgroundKey(bg: ChatBackground): string {
  return [bg.kind, backgroundFill(bg) ?? "", bg.kind === "image" ? (bg.imageUrl ?? bg.imagePath ?? "") : ""].join("|");
}

export interface BackgroundPreset {
  id: string;
  label: string;
  background: ChatBackground;
}

const solid = (id: string, label: string, color: string): BackgroundPreset => ({
  id,
  label,
  background: { ...DEFAULT_CHAT_BACKGROUND, kind: "solid", color },
});

const gradient = (id: string, label: string, color: string, color2: string, angle = 160): BackgroundPreset => ({
  id,
  label,
  background: { ...DEFAULT_CHAT_BACKGROUND, kind: "gradient", color, color2, angle },
});

const DEFAULT_PRESET: BackgroundPreset = { id: "default", label: "Padrão", background: DEFAULT_CHAT_BACKGROUND };

/**
 * Escolhidos para as bolhas de cada tema continuarem legíveis: no escuro, tons fundos (bolha
 * recebida #202c33 e enviada #005c4b se destacam); no claro, tons médios-claros que não se
 * confundem com a bolha branca nem com a verde-clara (#d9fdd3).
 */
export const BACKGROUND_PRESETS: Record<BackgroundTheme, BackgroundPreset[]> = {
  dark: [
    DEFAULT_PRESET,
    solid("noite", "Noite", "#0f1729"),
    solid("floresta", "Floresta", "#0c1d16"),
    solid("vinho", "Vinho", "#1e0f17"),
    solid("ameixa", "Ameixa", "#191429"),
    solid("carvao", "Carvão", "#141414"),
    gradient("aurora", "Aurora", "#0f3a3a", "#0a141c"),
    gradient("oceano", "Oceano", "#0d2b47", "#060f17"),
    gradient("crepusculo", "Crepúsculo", "#341a43", "#0c1424"),
    gradient("brasa", "Brasa", "#3a1a12", "#110b10"),
    gradient("musgo", "Musgo", "#1f3220", "#09120d"),
    gradient("indigo", "Índigo", "#1d2457", "#0a0d1f"),
  ],
  light: [
    DEFAULT_PRESET,
    solid("areia", "Areia", "#e6dccb"),
    solid("ceu", "Céu", "#d3e4f1"),
    solid("lavanda", "Lavanda", "#e1d9ef"),
    solid("pessego", "Pêssego", "#f4dccd"),
    solid("nevoa", "Névoa", "#d9e0e5"),
    gradient("amanhecer", "Amanhecer", "#fbdcc0", "#f0c4d6"),
    gradient("brisa", "Brisa", "#c9e3f3", "#e3d8f3"),
    gradient("pomar", "Pomar", "#e4ecc0", "#f3dcb8"),
    gradient("lilas", "Lilás", "#e2d2f2", "#f6d5e2"),
    gradient("praia", "Praia", "#cde8ec", "#f1e2c4"),
    gradient("ardosia", "Ardósia", "#c9d3da", "#e8ebee"),
  ],
};

/** Cor inicial do seletor livre quando o fundo atual não tem cor própria. */
export const CUSTOM_START: Record<BackgroundTheme, [string, string]> = {
  dark: ["#16323a", "#0b141a"],
  light: ["#dbe8d9", "#efeae2"],
};
