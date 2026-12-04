/**
 * Ações de conversa do menu de contexto da lista (e de quem mais quiser):
 *
 *   chatActions.archive(chat, true)      chatActions.mute(chat, "8h" | "week" | "always" | null)
 *   chatActions.pin(chat, true)          chatActions.markRead(chat) / markUnread(chat)
 *   chatActions.toggleFavorite(jid)      chatActions.clear(jid) / remove(jid)   // já confirmadas
 *
 * O backend sincroniza com o celular e emite `chatsChanged`; a lista se atualiza por ele.
 * Erros viram toast (`reportError`).
 */
import { toast } from "sonner";
import { api } from "@/lib/ipc";
import type { Chat, Jid } from "@/lib/types";
import { MAX_PINNED, pinnedCount, useChats } from "./chats";
import { reportError } from "./notify";
import { useSettings } from "./settings";
import { useUi } from "./ui";

export type MuteChoice = "8h" | "week" | "always";

export function muteUntil(choice: MuteChoice, nowSecs: number): number {
  if (choice === "always") return Number.MAX_SAFE_INTEGER;
  return Math.floor(nowSecs) + (choice === "8h" ? 8 * 3600 : 7 * 86400);
}

const run = (context: string, p: Promise<unknown>) => void p.catch((e) => reportError(context, e));

export const chatActions = {
  archive(chat: Chat, archived: boolean) {
    run("set_archived", api.setArchived(chat.jid, archived));
    // Arquivar a conversa aberta não a fecha (como no WhatsApp); só avisa.
    toast(archived ? "Conversa arquivada" : "Conversa desarquivada", {
      action: { label: "Desfazer", onClick: () => run("set_archived", api.setArchived(chat.jid, !archived)) },
    });
  },
  mute(chat: Chat, choice: MuteChoice | null) {
    run("set_muted", api.setMuted(chat.jid, choice ? muteUntil(choice, Date.now() / 1000) : null));
  },
  pin(chat: Chat, pinned: boolean) {
    if (pinned && pinnedCount(useChats.getState().chats) >= MAX_PINNED) {
      toast.warning(`Você só pode fixar até ${MAX_PINNED} conversas`, { description: "Desafixe uma para fixar esta." });
      return;
    }
    run("set_pinned", api.setPinned(chat.jid, pinned));
  },
  markRead(chat: Chat) {
    run("mark_read", api.markRead(chat.jid));
  },
  markUnread(chat: Chat) {
    run("mark_unread", api.markUnread(chat.jid));
    // Marcar como não lida a conversa aberta tira o foco dela, senão a abertura já marcaria lida.
    if (useUi.getState().activeJid === chat.jid) useUi.getState().closeChat();
  },
  isFavorite(jid: Jid): boolean {
    return useSettings.getState().settings.favoriteChats.includes(jid);
  },
  toggleFavorite(jid: Jid) {
    const list = useSettings.getState().settings.favoriteChats;
    const next = list.includes(jid) ? list.filter((j) => j !== jid) : [...list, jid];
    void useSettings.getState().update({ favoriteChats: next });
  },
  toggleInList(chat: Chat, listId: string, inList: boolean) {
    void api
      .setChatInList(chat.jid, listId, inList)
      .then(() => useChats.getState().reloadLists())
      .catch((e) => reportError("chat_lists", e));
  },
  clear(jid: Jid) {
    return api.clearChat(jid).catch((e) => reportError("clear_chat", e));
  },
  remove(jid: Jid) {
    if (useUi.getState().activeJid === jid) useUi.getState().closeChat();
    if (chatActions.isFavorite(jid)) chatActions.toggleFavorite(jid);
    return api.deleteChat(jid).catch((e) => reportError("delete_chat", e));
  },
};
