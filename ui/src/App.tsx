/**
 * Casca do app: moldura (barra de título) + abertura | pareamento | trilho, painel da esquerda e
 * conversa à direita (`Shell`). Liga o backend uma vez (`startBackend`) e trata os atalhos globais:
 *   Ctrl+1..5  seções do trilho      Ctrl+,  configurações      Ctrl+N  nova conversa
 *   Ctrl+F     busca (no painel)
 */
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import { useEffect, useState } from "react";
import { Toaster } from "sonner";
import { viewSwap } from "@/components/motion";
import { PairingScreen } from "@/pairing/PairingScreen";
import { ChatWallpaperDialog } from "@/settings/ChatWallpaperDialog";
import { DefaultWallpaperDialog } from "@/settings/pages";
import { LogoutDialog } from "@/shell/LogoutDialog";
import { CallOverlay, Optional, StatusOverlays } from "@/shell/optional";
import { Shell } from "@/shell/Shell";
import { Splash } from "@/shell/Splash";
import { WindowFrame } from "@/shell/WindowFrame";
import { ChatConfirmDialog } from "@/sidebar/ChatConfirmDialog";
import { ListsDialog } from "@/sidebar/ListsDialog";
import { startBackend } from "@/stores/backend";
import { useChats } from "@/stores/chats";
import { PAIRING_STATES, useConnection } from "@/stores/connection";
import { useSettings } from "@/stores/settings";
import { useTheme } from "@/stores/theme";
import { SECTION_SHORTCUTS, useUi, type RailSection } from "@/stores/ui";

type Screen = "splash" | "pairing" | "main";

// Só em desenvolvimento: as stores ficam acessíveis no console (e para as capturas automáticas).
if (import.meta.env.DEV && typeof window !== "undefined") {
  (window as unknown as Record<string, unknown>).__fz = { ui: useUi, chats: useChats, connection: useConnection, theme: useTheme, settings: useSettings };
}

/**
 * Só em desenvolvimento, para capturas sem simular clique: `?open=<jid|índice>` abre a conversa,
 * `?section=channels|archived|…`, `?settings=1|<página>`, `?filter=unread|favorites|…`,
 * `?menu=<índice>` abre o menu de contexto da linha, `?newchat=1`, `?media=1`, `?wallpaper=1`.
 */
function useDevQuery(screen: Screen) {
  useEffect(() => {
    if (!import.meta.env.DEV || screen !== "main") return;
    const q = new URLSearchParams(window.location.search);
    const ui = useUi.getState();
    const section = q.get("section");
    if (section) ui.setSection(section as RailSection);
    const filter = q.get("filter");
    if (filter) ui.setFilter(filter as never);
    const open = q.get("open");
    if (open) ui.openChat(open.includes("@") ? open : (useChats.getState().chats.filter((c) => !c.archived)[Number(open) || 0]?.jid ?? open));
    const settings = q.get("settings");
    if (settings) ui.openSettings(settings === "1" ? undefined : settings);
    if (q.get("newchat")) ui.setNewChat(true);
    if (q.get("media")) ui.setMediaOpen(true);
    if (q.get("wallpaper")) setTimeout(() => useUi.getState().activeJid && ui.setWallpaperJid(useUi.getState().activeJid), 400);
    // `?measure=<seletor>`: grava medidas no <pre id="fz-measure"> (lido por `--dump-dom`).
    const measure = q.get("measure");
    if (measure) {
      let firstRowsAt: number | null = null;
      const poll = setInterval(() => {
        if (document.querySelector("[role=listbox] [role=option]")) firstRowsAt ??= Math.round(performance.now());
      }, 16);
      setTimeout(() => {
        clearInterval(poll);
        const pre = document.createElement("pre");
        pre.id = "fz-measure";
        pre.style.cssText = "position:fixed;inset:0;z-index:99999;margin:0;padding:16px;background:#fff;color:#000;font:14px/1.35 Consolas,monospace;white-space:pre-wrap;user-select:text";
        pre.textContent = JSON.stringify(
          {
            sinceStart: Math.round(performance.now()),
            firstRowsAt,
            chats: useChats.getState().chats.length,
            rowsInDom: document.querySelectorAll("[role=listbox] [role=option]").length,
            nodes: document.getElementsByTagName("*").length,
            rects: [...document.querySelectorAll(measure)].slice(0, 12).map((el) => {
              const r = el.getBoundingClientRect();
              return [el.className.toString().slice(0, 40), Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)];
            }),
          },
          null,
          1,
        );
        document.body.appendChild(pre);
      }, Number(q.get("measureAt") ?? 2500));
    }
    const menu = q.get("menu");
    if (menu)
      setTimeout(() => {
        const rows = document.querySelectorAll<HTMLElement>("[role=listbox] [role=option]");
        const row = rows[Number(menu) || 0];
        const r = row?.getBoundingClientRect();
        if (row && r) row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: r.left + 180, clientY: r.top + 40 }));
      }, 700);
  }, [screen]);
}

function useScreen(): Screen {
  const known = useConnection((s) => s.known);
  const state = useConnection((s) => s.state.state);
  const loaded = useChats((s) => s.loaded);
  const hasChats = useChats((s) => s.chats.length > 0);
  if (!known || !loaded) return "splash";
  return PAIRING_STATES.has(state) && !hasChats ? "pairing" : "main";
}

/** Monta depois que o navegador fica ocioso: o que não aparece no 1º quadro não atrasa a abertura. */
function useIdle(): boolean {
  const [idle, setIdle] = useState(false);
  useEffect(() => {
    const w = window as Window & { requestIdleCallback?: (cb: () => void, o?: { timeout: number }) => number; cancelIdleCallback?: (id: number) => void };
    if (w.requestIdleCallback) {
      const id = w.requestIdleCallback(() => setIdle(true), { timeout: 1500 });
      return () => w.cancelIdleCallback?.(id);
    }
    const t = setTimeout(() => setIdle(true), 300);
    return () => clearTimeout(t);
  }, []);
  return idle;
}

const openChatFromOverlay = (jid: string) => {
  const ui = useUi.getState();
  if (ui.section !== "chats" && ui.section !== "archived") ui.setSection("chats");
  ui.openChat(jid);
};

function onGlobalKey(e: KeyboardEvent) {
  if (!e.ctrlKey || e.altKey || e.metaKey || e.defaultPrevented) return;
  if (document.querySelector('[aria-modal="true"]')) return;
  const ui = useUi.getState();
  if (e.key === ",") {
    e.preventDefault();
    ui.openSettings();
    return;
  }
  if (e.shiftKey) return;
  if (e.key.toLowerCase() === "n") {
    e.preventDefault();
    ui.setNewChat(true);
    return;
  }
  const n = Number(e.key);
  if (n >= 1 && n <= SECTION_SHORTCUTS.length) {
    e.preventDefault();
    ui.setSection(SECTION_SHORTCUTS[n - 1]!);
  }
}

export default function App() {
  const screen = useScreen();
  const resolved = useTheme((s) => s.resolved);
  const idle = useIdle();
  useDevQuery(screen);

  useEffect(() => startBackend(), []);

  useEffect(() => {
    window.addEventListener("keydown", onGlobalKey);
    return () => window.removeEventListener("keydown", onGlobalKey);
  }, []);

  return (
    <MotionConfig reducedMotion="user">
      <WindowFrame>
        <AnimatePresence mode="wait" initial={false}>
          <motion.div
            key={screen}
            className="flex min-h-0 min-w-0 flex-1"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={viewSwap}
          >
            {screen === "splash" ? <Splash /> : screen === "pairing" ? <PairingScreen /> : <Shell />}
          </motion.div>
        </AnimatePresence>
      </WindowFrame>
      <ChatWallpaperDialog />
      <DefaultWallpaperDialog />
      <ChatConfirmDialog />
      <ListsDialog />
      <LogoutDialog />
      {idle && (
        <Optional fallback={null}>
          <StatusOverlays onOpenChat={openChatFromOverlay} />
          <CallOverlay />
        </Optional>
      )}
      <Toaster
        position="top-center"
        offset={{ top: 48 }}
        theme={resolved}
        closeButton
        toastOptions={{
          style: {
            background: "var(--popover)",
            color: "var(--text)",
            border: "1px solid var(--shell-border)",
            borderRadius: "12px",
            fontFamily: "var(--font-sans)",
            fontSize: "14px",
            boxShadow: "0 12px 32px -8px rgb(0 0 0 / 0.45)",
          },
          classNames: { description: "!text-muted", error: "[&_[data-icon]]:text-danger", success: "[&_[data-icon]]:text-accent" },
        }}
      />
    </MotionConfig>
  );
}
