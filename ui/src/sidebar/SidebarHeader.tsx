// Cabeçalho da lista: "Conversas", o menu ⋮ e o botão verde de nova conversa.
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { IconButton } from "@/components/Button";
import { Menu, type MenuEntry } from "@/components/Menu";
import { Tooltip } from "@/components/Tooltip";
import { IconAddContact, IconDelete, IconLogout, IconMarkRead, IconMenu, IconNewChat, IconRefresh, IconSettings, IconThemeDark, IconThemeLight, IconThemeSystem } from "@/icons";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc";
import type { ConnectionState, ThemeMode } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useConnection } from "@/stores/connection";
import { reportError } from "@/stores/notify";
import { useSettings } from "@/stores/settings";
import { useUi } from "@/stores/ui";
import { reconnect } from "./ConnectionBanner";
import { PanelHeader } from "./PanelHeader";

export function connectionLabel(s: ConnectionState): { text: string; tone: "ok" | "busy" | "bad" } {
  switch (s.state) {
    case "online":
      return { text: "Conectado", tone: "ok" };
    case "syncing":
      return { text: "Sincronizando mensagens…", tone: "busy" };
    case "connecting":
    case "starting":
      return { text: "Conectando…", tone: "busy" };
    case "waitingForQr":
    case "pairingCode":
      return { text: "Aguardando pareamento", tone: "busy" };
    case "offline":
      return { text: `Sem conexão${s.reason ? ` — ${s.reason}` : ""}`, tone: "bad" };
    case "loggedOut":
      return { text: "Desconectado", tone: "bad" };
  }
}

const THEMES: { value: ThemeMode; label: string }[] = [
  { value: "system", label: "Seguir o sistema" },
  { value: "dark", label: "Escuro" },
  { value: "light", label: "Claro" },
];

/** Outra conta abre na própria janela (com o QR); esta continua como está. */
function addAccount() {
  api.addAccount().then(
    () => toast("Abrindo uma janela para a nova conta", { description: "Leia o QR com o celular da outra conta." }),
    (e) => reportError("add_account", e),
  );
}

function markAllRead() {
  for (const c of useChats.getState().chats) if (c.unread > 0 && !c.archived) void api.markRead(c.jid).catch((e) => reportError("mark_read", e));
}

/** Ponto discreto ao lado do título só quando a conexão não está boa (online não mostra nada). */
function ConnectionDot() {
  const state = useConnection((s) => s.state);
  const conn = connectionLabel(state);
  if (conn.tone === "ok") return null;
  return (
    <Tooltip content={conn.text} side="bottom">
      <span
        tabIndex={0}
        role="img"
        aria-label={`Estado da conexão: ${conn.text}`}
        className={cn("mt-1 ml-2 inline-block h-2.5 w-2.5 rounded-full", conn.tone === "busy" ? "fz-pulse bg-warn" : "bg-danger")}
      />
    </Tooltip>
  );
}

export function SidebarHeader() {
  const offline = useConnection((s) => s.state.state === "offline");
  const theme = useSettings((s) => s.settings.theme);
  const open = useUi((s) => s.mainMenuOpen);
  const setOpen = useUi((s) => s.setMainMenuOpen);
  const btn = useRef<HTMLButtonElement>(null);
  const [removable, setRemovable] = useState(false);
  useEffect(() => {
    let alive = true;
    void api.accountMode().then(
      (m) => alive && setRemovable(m.removable),
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, []);

  const items = useMemo<MenuEntry[]>(() => {
    const list: MenuEntry[] = [
      { label: "Nova conversa", icon: IconNewChat, hint: "Ctrl+N", onSelect: () => useUi.getState().setNewChat(true) },
      { label: "Marcar todas como lidas", icon: IconMarkRead, onSelect: markAllRead },
      { label: "Configurações", icon: IconSettings, hint: "Ctrl+,", onSelect: () => useUi.getState().openSettings() },
      "sep",
      { section: "Tema" },
      ...THEMES.map((t) => ({
        label: t.label,
        icon: t.value === "light" ? IconThemeLight : t.value === "dark" ? IconThemeDark : IconThemeSystem,
        checked: theme === t.value,
        onSelect: () => void useSettings.getState().update({ theme: t.value }),
      })),
      "sep",
    ];
    if (offline) list.push({ label: "Reconectar", icon: IconRefresh, onSelect: reconnect });
    list.push({ label: "Adicionar conta", icon: IconAddContact, onSelect: addAccount });
    if (removable) list.push({ label: "Remover esta conta", icon: IconDelete, danger: true, onSelect: () => void api.removeAccount().catch((e) => reportError("remove_account", e)) });
    list.push({ label: "Sair", icon: IconLogout, danger: true, onSelect: () => useUi.getState().setLogoutOpen(true) });
    return list;
  }, [offline, theme, removable]);

  return (
    <PanelHeader
      title={
        <>
          Conversas
          <ConnectionDot />
        </>
      }
      actions={
        <>
          <IconButton
            ref={btn}
            icon={IconMenu}
            label="Mais opções"
            size={40}
            iconSize={24}
            active={open}
            aria-haspopup="menu"
            aria-expanded={open}
            onClick={() => setOpen(!open)}
            className="text-fg"
          />
          <Menu open={open} onClose={() => setOpen(false)} anchor={btn.current} items={items} label="Mais opções" width={250} />
          <Tooltip content="Nova conversa  ·  Ctrl+N" side="bottom">
            <button
              type="button"
              aria-label="Nova conversa"
              onClick={() => useUi.getState().setNewChat(true)}
              className="flex h-10 w-10 items-center justify-center rounded-full bg-fab text-on-fab transition-[filter] hover:brightness-110 active:brightness-95"
            >
              <IconNewChat size={21} strokeWidth={2.1} />
            </button>
          </Tooltip>
        </>
      }
    />
  );
}
