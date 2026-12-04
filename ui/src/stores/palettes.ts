/**
 * Temas de cor (botão de paleta na barra de título). "Padrão" é o visual do WhatsApp de sempre e
 * segue o modo claro/escuro/sistema; os outros fixam a base (claro ou escuro) e trocam as cores.
 *
 * Cada tema guarda só as cores-base; `paletteVars` deriva o resto dos tokens do `styles.css`
 * (hover, divisórias, chips, trilho…) com `color-mix`, para todos ficarem coerentes.
 * Cores tiradas da prancha de temas do projeto, ajustadas para leitura de conversa.
 */
import type { ResolvedTheme } from "./theme";

export interface Palette {
  id: string;
  name: string;
  base: ResolvedTheme;
  /** Fundo da lista e dos painéis. */
  bg: string;
  /** Fundo da conversa. */
  chat: string;
  /** Campos, chips, itens selecionados. */
  surface: string;
  /** Barra de título e trilho. */
  chrome: string;
  bubbleIn: string;
  bubbleOut: string;
  text: string;
  accent: string;
  onAccent: string;
  link: string;
}

export const PALETTES: readonly Palette[] = [
  // Escuros
  { id: "ferrugem", name: "Ferrugem", base: "dark", bg: "#1a0b06", chat: "#1f0d07", surface: "#2e150c", chrome: "#140804", bubbleIn: "#2a130b", bubbleOut: "#5a2410", text: "#fff1e6", accent: "#ff8a2b", onAccent: "#1a0b06", link: "#ffc06a" },
  { id: "aurora", name: "Aurora", base: "dark", bg: "#070b1a", chat: "#0a0f22", surface: "#161c38", chrome: "#050816", bubbleIn: "#131a33", bubbleOut: "#2a2466", text: "#eef1ff", accent: "#67e8f9", onAccent: "#070b1a", link: "#a78bfa" },
  { id: "abissal", name: "Abissal", base: "dark", bg: "#031b2e", chat: "#021624", surface: "#0a2e45", chrome: "#02121f", bubbleIn: "#08263a", bubbleOut: "#0b4a50", text: "#e3fbff", accent: "#2cf6d0", onAccent: "#02131c", link: "#b58cff" },
  { id: "cosmos", name: "Cosmos", base: "dark", bg: "#120a30", chat: "#0e0826", surface: "#24185a", chrome: "#0a0620", bubbleIn: "#1e1448", bubbleOut: "#3a2a86", text: "#f3eeff", accent: "#f5c95b", onAccent: "#1a1030", link: "#9b7bff" },
  { id: "synthwave", name: "Synthwave", base: "dark", bg: "#14042b", chat: "#1a0636", surface: "#2d0e52", chrome: "#0f0322", bubbleIn: "#250a45", bubbleOut: "#5c1168", text: "#fdebff", accent: "#ff5c95", onAccent: "#14042b", link: "#3df5ff" },
  { id: "noir", name: "Noir", base: "dark", bg: "#000000", chat: "#000000", surface: "#161616", chrome: "#0a0a0a", bubbleIn: "#141414", bubbleOut: "#2a2a2a", text: "#fafafa", accent: "#ff453a", onAccent: "#000000", link: "#ff8a80" },
  { id: "terminal", name: "Terminal", base: "dark", bg: "#070b08", chat: "#050805", surface: "#102014", chrome: "#0c140e", bubbleIn: "#0f1a11", bubbleOut: "#0f3a1e", text: "#d7ffd9", accent: "#39ff88", onAccent: "#04130a", link: "#ffd23f" },
  // Claros
  { id: "bento", name: "Bento", base: "light", bg: "#fafaf7", chat: "#f1f1ec", surface: "#edede7", chrome: "#f1f1ec", bubbleIn: "#ffffff", bubbleOut: "#dce6ff", text: "#17171a", accent: "#2f6bff", onAccent: "#ffffff", link: "#1f56e0" },
  { id: "papel", name: "Papel & Tinta", base: "light", bg: "#fbf7ee", chat: "#f1e9d8", surface: "#efe6d3", chrome: "#f1e9d8", bubbleIn: "#fffdf8", bubbleOut: "#f3d9cf", text: "#1d1a16", accent: "#b02a18", onAccent: "#ffffff", link: "#8c2213" },
  { id: "sakura", name: "Sakura", base: "light", bg: "#fff8f9", chat: "#fce6ec", surface: "#fbe9ee", chrome: "#fff1f4", bubbleIn: "#ffffff", bubbleOut: "#f9d3df", text: "#3a2a30", accent: "#b5305f", onAccent: "#ffffff", link: "#b5305f" },
  { id: "musgo", name: "Musgo", base: "light", bg: "#f8f9f0", chat: "#e6ecd8", surface: "#ecefe0", chrome: "#e6ecd8", bubbleIn: "#ffffff", bubbleOut: "#d3e4c8", text: "#1f2a1a", accent: "#2f5d3a", onAccent: "#ffffff", link: "#b4532a" },
  { id: "gelo", name: "Gelo", base: "light", bg: "#f2faff", chat: "#ddeefb", surface: "#e3f1fc", chrome: "#e8f4fd", bubbleIn: "#ffffff", bubbleOut: "#cde7fa", text: "#0b2a45", accent: "#0b5cb0", onAccent: "#ffffff", link: "#0b5cb0" },
];

export function findPalette(id: string | null | undefined): Palette | null {
  return (id && PALETTES.find((p) => p.id === id)) || null;
}

/** Tokens do `styles.css`/`chat.css` que um tema troca. */
export function paletteVars(p: Palette): Record<string, string> {
  const mix = (a: string, pct: number, b: string) => `color-mix(in srgb, ${a} ${pct}%, ${b})`;
  const muted = mix(p.text, 62, p.bg);
  return {
    "--app-bg": p.bg,
    "--panel": p.bg,
    "--chat-bg": p.chat,
    "--surface": p.surface,
    "--surface-hover": mix(p.text, 6, p.bg),
    "--surface-selected": p.surface,
    "--divider": mix(p.text, 10, p.bg),
    "--bubble-in": p.bubbleIn,
    "--bubble-out": p.bubbleOut,
    "--chat-in": p.bubbleIn,
    "--chat-out": p.bubbleOut,
    "--chat-pill": p.bubbleIn,
    "--system-pill": p.bubbleIn,
    "--text": p.text,
    "--text-muted": muted,
    "--placeholder": muted,
    "--accent": p.accent,
    "--on-accent": p.onAccent,
    "--link": p.link,
    "--unread-badge": p.accent,
    "--fab": p.accent,
    "--on-fab": p.onAccent,
    "--chrome-solid": p.chrome,
    "--shell-border": mix(p.text, 14, p.bg),
    "--popover": p.base === "dark" ? mix(p.surface, 70, p.bg) : "#ffffff",
    "--rail-on": mix(p.text, 12, p.chrome),
    "--rail-icon": muted,
    "--chip-border": mix(p.text, 14, p.bg),
    "--chip-on-bg": mix(p.accent, 22, p.bg),
    "--chip-on-text": p.text,
    "--row-hover": mix(p.text, 6, p.bg),
    "--row-selected": mix(p.text, 11, p.bg),
    "--highlight": mix(p.accent, 22, "transparent"),
    "--wave-done": p.accent,
  };
}
