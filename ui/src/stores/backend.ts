/**
 * Ligação da casca com o backend: carga inicial, eventos `wa://event` e `app://open-chat`, e o
 * total de não lidas (selo da barra de tarefas + título da janela).
 *
 * `startBackend()` é chamado uma vez pelo `App` e devolve a função de desligar (o StrictMode monta
 * duas vezes em desenvolvimento; sem o cleanup cada evento chegaria em dobro).
 */
import { toast } from "sonner";
import { windowIsActive } from "@/lib/focus";
import { api, onBackendEvent, onOpenChat } from "@/lib/ipc";
import type { BackendEvent } from "@/lib/types";
import { windowApi } from "@/shell/window";
import { countUnread, useChats } from "./chats";
import { useConnection } from "./connection";
import { useProfile } from "./profile";
import { contextLabel, reportError } from "./notify";
import { useSettings } from "./settings";
import { useUi } from "./ui";

const APP_NAME = "EmberZap";

function handleEvent(ev: BackendEvent) {
  const chats = useChats.getState();
  switch (ev.type) {
    case "connection": {
      const prev = useConnection.getState().state.state;
      useConnection.getState().setState(ev.state);
      if (ev.state.state === "loggedOut" && prev !== "loggedOut") {
        useUi.getState().closeChat();
        chats.scheduleReload();
      }
      if (ev.state.state === "online" && prev !== "online") {
        void api.account().then((a) => useConnection.getState().setAccount(a)).catch(() => undefined);
        void useProfile.getState().load();
        void useProfile.getState().refreshStatuses();
      }
      break;
    }
    case "chatsChanged":
      chats.scheduleReload();
      break;
    case "contactsChanged":
      chats.scheduleReload();
      void chats.reloadContacts();
      break;
    case "activity":
      chats.onActivity(ev);
      break;
    case "account":
      useConnection.getState().setAccount(ev.account);
      void useProfile.getState().load();
      break;
    case "statusChanged":
      void useProfile.getState().refreshStatuses();
      break;
    case "messagesChanged":
      // Recibos mudam só o status da mensagem; sem recarregar, a lista ficava com o relógio.
      chats.scheduleReload();
      break;
    case "error":
      toast.error(ev.message, { description: contextLabel(ev.context) });
      break;
    default:
      // presence, mídia, ligações e canais são das telas de cada um.
      break;
  }
}

function syncUnread() {
  let last = -1;
  const apply = () => {
    const n = countUnread(useChats.getState().chats, Date.now() / 1000);
    if (n === last) return;
    last = n;
    const title = n > 0 ? `(${n}) ${APP_NAME}` : APP_NAME;
    document.title = title;
    void windowApi.setTitle(title);
    void api.setUnreadBadge(n).catch(() => undefined);
  };
  apply();
  return useChats.subscribe((s, p) => {
    if (s.chats !== p.chats) apply();
  });
}

/** Conversa aberta com a janela em foco: o que chega já está sendo lido. Minimizada ou atrás de
 *  outra janela, as mensagens ficam não lidas (e o backend notifica); ao voltar para a janela,
 *  a conversa aberta é marcada como lida. */
function autoMarkRead() {
  const readActive = () => {
    const jid = useUi.getState().activeJid;
    if (!jid || !windowIsActive()) return;
    if ((useChats.getState().byJid.get(jid)?.unread ?? 0) > 0) void api.markRead(jid).catch(() => undefined);
  };
  const off = useChats.subscribe((s, p) => {
    if (s.chats === p.chats) return;
    const jid = useUi.getState().activeJid;
    if (jid && s.byJid.get(jid)?.unread !== p.byJid.get(jid)?.unread) readActive();
  });
  window.addEventListener("focus", readActive);
  document.addEventListener("visibilitychange", readActive);
  return () => {
    off();
    window.removeEventListener("focus", readActive);
    document.removeEventListener("visibilitychange", readActive);
  };
}

export function startBackend(): () => void {
  let disposed = false;
  const subs: Promise<() => void>[] = [];
  const offs = [syncUnread(), autoMarkRead()];

  void (async () => {
    // Assina antes de ler o estado: nenhum evento cai no intervalo entre as duas coisas.
    const evSub = onBackendEvent((e) => handleEvent(e));
    subs.push(evSub, onOpenChat((jid) => useUi.getState().openChat(jid)));
    try {
      await evSub;
    } catch (e) {
      reportError("connection", e);
      return;
    }
    if (disposed) return;

    const conn = useConnection.getState();
    await Promise.all([
      api
        .launchInfo()
        .then((l) => {
          conn.setLaunch(l);
          useSettings.getState().reapply();
        })
        .catch(() => undefined),
      api
        .connection()
        .then((s) => conn.setState(s))
        .catch((e) => {
          conn.setState({ state: "offline", reason: "backend indisponível" });
          reportError("connection", e);
        }),
      api
        .account()
        .then((a) => conn.setAccount(a))
        .catch(() => undefined),
      useSettings.getState().load(),
      useChats.getState().reload(),
      useChats.getState().reloadLists(),
      useProfile.getState().load(),
      useChats.getState().reloadContacts(),
    ]);
  })();

  return () => {
    disposed = true;
    offs.forEach((off) => off());
    subs.forEach((p) => void p.then((un) => un()).catch(() => undefined));
  };
}
