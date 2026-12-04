/**
 * Configurações do usuário (persistidas pelo backend).
 *
 *   const s = useSettings((x) => x.settings);
 *   useSettings.getState().update({ enterToSend: false });          // otimista; desfaz se falhar
 *   useSettings.getState().update({ ... }, { defer: true });        // controle deslizante: grava
 *                                                                   // ~350 ms depois do último passo
 *   useSettings.getState().setChatBackground("dark" | "light" | jid, bg | null)
 *
 * Se a gravação falhar, volta para a última versão que o backend confirmou e mostra o erro.
 */
import { convertFileSrc } from "@tauri-apps/api/core";
import { create } from "zustand";
import { normalizeBackground } from "@/chat/background";
import { chooseEmojiFont } from "@/lib/emojiFont";
import { api, isTauri } from "@/lib/ipc";
import { DEFAULT_SETTINGS, type ChatBackground, type Jid, type LaunchInfo, type Settings, type WindowEffect } from "@/lib/types";
import { useConnection } from "./connection";
import { reportError } from "./notify";
import { useTheme } from "./theme";

/**
 * Material que a tela deve assumir. Desligar o efeito vale na hora (fundo sólido cobre tudo);
 * ligar depende do que o backend conseguiu aplicar na janela, informado no launchInfo.
 */
export function effectiveBackdrop(settings: Settings, launch: LaunchInfo | null): WindowEffect {
  if (settings.effect === "none" || !launch) return "none";
  return launch.effect;
}

function applyAppearance(s: Settings) {
  useTheme.getState().setMode(s.theme);
  useTheme.getState().setPalette(s.palette ?? null);
  useTheme.getState().setBackdrop(effectiveBackdrop(s, useConnection.getState().launch));
}

/** Completa campos que faltam (backend/arquivo antigo) e saneia os fundos. */
export function withDefaults(raw: Partial<Settings> | null | undefined): Settings {
  const s = { ...DEFAULT_SETTINGS, ...(raw ?? {}) };
  const overrides: Record<Jid, ChatBackground> = {};
  for (const [jid, bg] of Object.entries(s.chatBackgroundOverrides ?? {})) overrides[jid] = normalizeBackground(bg);
  return {
    ...s,
    chatBackgroundDark: normalizeBackground(s.chatBackgroundDark),
    chatBackgroundLight: normalizeBackground(s.chatBackgroundLight),
    chatBackgroundOverrides: overrides,
  };
}

/** Alvo do editor de fundo: o padrão de um tema ou uma conversa. */
export type BackgroundTarget = "dark" | "light" | { jid: Jid };

export interface UpdateOptions {
  /** Agrupa mudanças seguidas (arrastar um controle) numa só gravação. */
  defer?: boolean;
}

interface SettingsStore {
  settings: Settings;
  loaded: boolean;
  /** URL carregável de arquivos importados nesta sessão (ícone próprio no navegador). */
  fileUrls: Record<string, string>;
  load: () => Promise<void>;
  update: (patch: Partial<Settings>, opts?: UpdateOptions) => Promise<void>;
  /** `null` = volta ao padrão (no tema) ou remove o fundo próprio (na conversa). */
  setChatBackground: (target: BackgroundTarget, bg: ChatBackground | null, opts?: UpdateOptions) => Promise<void>;
  rememberFile: (path: string, url: string) => void;
  /** Reaplica tema/material (chamado quando o launchInfo chega). */
  reapply: () => void;
}

/** Última versão confirmada pelo backend: para onde a store volta se uma gravação falhar. */
let saved: Settings = DEFAULT_SETTINGS;
let timer: ReturnType<typeof setTimeout> | null = null;
let waiting: (() => void)[] = [];

export const useSettings = create<SettingsStore>((set, get) => {
  const flush = async () => {
    if (timer) clearTimeout(timer);
    timer = null;
    const done = waiting;
    waiting = [];
    const sending = get().settings;
    try {
      await api.setSettings(sending);
      saved = sending;
    } catch (e) {
      // Só desfaz se ninguém mexeu de novo enquanto esta gravação estava no ar.
      if (get().settings === sending) {
        set({ settings: saved });
        applyAppearance(saved);
      }
      reportError("settings", e);
    } finally {
      done.forEach((r) => r());
    }
  };

  return {
    settings: DEFAULT_SETTINGS,
    loaded: false,
    fileUrls: {},

    load: async () => {
      try {
        const s = withDefaults(await api.getSettings());
        saved = s;
        set({ settings: s, loaded: true });
        applyAppearance(s);
        // A fonte de emoji da sessão sai daqui (trocar depois pede reiniciar a janela).
        chooseEmojiFont(s.customEmojiFontUrl);
      } catch (e) {
        chooseEmojiFont(null);
        reportError("settings", e);
      }
    },

    update: (patch, opts) => {
      const next = { ...get().settings, ...patch };
      set({ settings: next });
      applyAppearance(next);
      if (opts?.defer) {
        if (timer) clearTimeout(timer);
        timer = setTimeout(() => void flush(), 350);
        return new Promise<void>((r) => waiting.push(r));
      }
      return flush();
    },

    setChatBackground: (target, bg, opts) => {
      const s = get().settings;
      if (target === "dark") return get().update({ chatBackgroundDark: normalizeBackground(bg) }, opts);
      if (target === "light") return get().update({ chatBackgroundLight: normalizeBackground(bg) }, opts);
      const overrides = { ...s.chatBackgroundOverrides };
      if (bg) overrides[target.jid] = normalizeBackground(bg);
      else delete overrides[target.jid];
      return get().update({ chatBackgroundOverrides: overrides }, opts);
    },

    rememberFile: (path, url) => set({ fileUrls: { ...get().fileUrls, [path]: url } }),

    reapply: () => applyAppearance(get().settings),
  };
});

/**
 * URL carregável de um arquivo importado (ícone próprio). No app, o protocolo de arquivos do
 * Tauri; no navegador, o data URL que o import devolveu nesta sessão.
 */
export function useFileUrl(path: string | null): string | null {
  const remembered = useSettings((s) => (path ? s.fileUrls[path] : undefined));
  if (!path) return null;
  if (remembered) return remembered;
  return isTauri ? convertFileSrc(path) : null;
}
