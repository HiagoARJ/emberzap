/**
 * Tema e material da janela. Único lugar que escreve no `<html>`:
 *   data-theme="dark|light"         (lido pelos tokens do styles.css)
 *   data-palette="default|<id>"     (tema de cores; os tokens dele vão no `style` do <html>)
 *   data-backdrop="mica|acrylic|none" (vidro realmente aplicado → fundo translúcido ou sólido)
 *   data-maximized="true|false"
 *
 * `mode` é a escolha (`system|dark|light`); `resolved` é o que está na tela. Em `system`, segue o
 * `prefers-color-scheme` ao vivo. A escolha também vai para o localStorage só para acertar o
 * primeiro quadro antes do IPC responder; a fonte da verdade são as configurações do backend.
 *
 * Importado pelo `main.tsx` antes do `App`.
 */
import { create } from "zustand";
import type { ThemeMode, WindowEffect } from "@/lib/types";
import { findPalette, paletteVars } from "./palettes";

export type ResolvedTheme = "dark" | "light";

export function resolveTheme(mode: ThemeMode, systemDark: boolean): ResolvedTheme {
  if (mode === "system") return systemDark ? "dark" : "light";
  return mode;
}

export function isThemeMode(v: unknown): v is ThemeMode {
  return v === "system" || v === "dark" || v === "light";
}

const CACHE_KEY = "emberzap.theme";

function readCache(): ThemeMode {
  try {
    const v = localStorage.getItem(CACHE_KEY);
    return isThemeMode(v) ? v : "system";
  } catch {
    return "system";
  }
}

function writeCache(mode: ThemeMode) {
  try {
    localStorage.setItem(CACHE_KEY, mode);
  } catch {
    /* storage bloqueado: as configurações do backend ainda guardam a escolha. */
  }
}

/** `?theme=light|dark` na URL força o tema (para capturas no navegador); não é gravado. */
function queryOverride(): ThemeMode | null {
  try {
    const v = new URLSearchParams(window.location.search).get("theme");
    return isThemeMode(v) ? v : null;
  } catch {
    return null;
  }
}

const hasDom = typeof window !== "undefined" && typeof document !== "undefined";
const mqDark = hasDom && typeof window.matchMedia === "function" ? window.matchMedia("(prefers-color-scheme: dark)") : null;
const forced = hasDom ? queryOverride() : null;

interface ThemeState {
  mode: ThemeMode;
  /** Tema de cores (`palettes.ts`); `null` = o "Padrão", que segue `mode`. */
  palette: string | null;
  resolved: ResolvedTheme;
  systemDark: boolean;
  backdrop: WindowEffect;
  maximized: boolean;
  setMode: (m: ThemeMode) => void;
  setPalette: (id: string | null) => void;
  setBackdrop: (e: WindowEffect) => void;
  setMaximized: (v: boolean) => void;
}

/** Tema de cores fixa a base dele; o "Padrão" segue o modo escolhido. */
function resolveWith(mode: ThemeMode, palette: string | null, systemDark: boolean): ResolvedTheme {
  return findPalette(palette)?.base ?? resolveTheme(mode, systemDark);
}

/** Tokens do tema aplicados por último (para tirar ao trocar). */
let paintedVars: string[] = [];

function paint(s: Pick<ThemeState, "resolved" | "backdrop" | "maximized" | "palette">) {
  if (!hasDom) return;
  const r = document.documentElement;
  r.setAttribute("data-theme", s.resolved);
  r.setAttribute("data-backdrop", s.backdrop);
  r.setAttribute("data-maximized", String(s.maximized));
  const palette = findPalette(s.palette);
  r.setAttribute("data-palette", palette?.id ?? "default");
  for (const name of paintedVars) r.style.removeProperty(name);
  paintedVars = [];
  if (!palette) return;
  // No `style` do <html>: vence os `:root[data-theme]` das folhas sem mexer nelas.
  for (const [name, value] of Object.entries(paletteVars(palette))) {
    r.style.setProperty(name, value);
    paintedVars.push(name);
  }
}

const PALETTE_KEY = "emberzap.palette";

function readPaletteCache(): string | null {
  try {
    return findPalette(localStorage.getItem(PALETTE_KEY))?.id ?? null;
  } catch {
    return null;
  }
}

function writePaletteCache(id: string | null) {
  try {
    if (id) localStorage.setItem(PALETTE_KEY, id);
    else localStorage.removeItem(PALETTE_KEY);
  } catch {
    /* storage bloqueado: as configurações do backend ainda guardam a escolha. */
  }
}

/** `?palette=<id>` na URL força o tema de cores (capturas no navegador); não é gravado. */
function paletteOverride(): string | null {
  try {
    return findPalette(new URLSearchParams(window.location.search).get("palette"))?.id ?? null;
  } catch {
    return null;
  }
}

const initialMode = forced ?? (hasDom ? readCache() : "system");
const forcedPalette = hasDom ? paletteOverride() : null;
const initialPalette = forcedPalette ?? (hasDom ? readPaletteCache() : null);
const systemDark0 = mqDark?.matches ?? true;

export const useTheme = create<ThemeState>((set, get) => ({
  mode: initialMode,
  palette: initialPalette,
  resolved: resolveWith(initialMode, initialPalette, systemDark0),
  systemDark: systemDark0,
  // Começa sólido: o fundo só fica translúcido quando o launchInfo confirma o material.
  backdrop: "none",
  maximized: false,

  setMode: (m) => {
    if (!isThemeMode(m)) return;
    const mode = forced ?? m;
    set({ mode, resolved: resolveWith(mode, get().palette, get().systemDark) });
    if (!forced) writeCache(m);
    paint(get());
  },
  setPalette: (id) => {
    const palette = forcedPalette ?? findPalette(id)?.id ?? null;
    if (palette === get().palette) return;
    set({ palette, resolved: resolveWith(get().mode, palette, get().systemDark) });
    if (!forcedPalette) writePaletteCache(palette);
    paint(get());
  },
  setBackdrop: (e) => {
    if (get().backdrop === e) return;
    set({ backdrop: e });
    paint(get());
  },
  setMaximized: (v) => {
    if (get().maximized === v) return;
    set({ maximized: v });
    paint(get());
  },
}));

if (hasDom) {
  paint(useTheme.getState());
  mqDark?.addEventListener("change", (e) => {
    const s = useTheme.getState();
    useTheme.setState({ systemDark: e.matches, resolved: resolveWith(s.mode, s.palette, e.matches) });
    paint(useTheme.getState());
  });
}
