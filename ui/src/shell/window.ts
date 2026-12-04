/**
 * Controle da janela sem moldura. Fora do Tauri tudo é inerte (os botões aparecem, não fazem nada).
 *
 * Exige no `src-tauri/capabilities`: core:window:allow-minimize, allow-toggle-maximize,
 * allow-close, allow-is-maximized, allow-start-dragging, allow-set-title.
 */
import { isTauri } from "@/lib/ipc";

async function win() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  return getCurrentWindow();
}

const safe = async (fn: () => Promise<unknown>) => {
  if (!isTauri) return;
  try {
    await fn();
  } catch (e) {
    console.warn("janela:", e);
  }
};

export const windowApi = {
  minimize: () => safe(async () => (await win()).minimize()),
  toggleMaximize: () => safe(async () => (await win()).toggleMaximize()),
  close: () => safe(async () => (await win()).close()),
  setTitle: (title: string) => safe(async () => (await win()).setTitle(title)),
  isMaximized: async (): Promise<boolean> => {
    if (!isTauri) return false;
    try {
      return await (await win()).isMaximized();
    } catch {
      return false;
    }
  },
  onResized: async (cb: () => void): Promise<() => void> => {
    if (!isTauri) return () => undefined;
    return (await win()).onResized(() => cb());
  },
};
