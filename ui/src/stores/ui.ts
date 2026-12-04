/**
 * Estado de navegação da casca: seção do trilho, conversa ativa, busca, filtros, diálogos.
 *
 *   const jid = useUi((s) => s.activeJid);
 *   useUi.getState().openChat(jid);    // avisa o backend (setActiveChat) e marca como lida
 *   useUi.getState().closeChat();
 *   useUi.getState().setSection("channels");          // trilho (Ctrl+1..5)
 *   useUi.getState().openSettings("conversas");       // painel esquerdo nas configurações
 *   useUi.getState().openMedia(jid);                  // galeria "Mídia" da conversa (sem jid: todas)
 *
 * A seção decide o que o painel da esquerda mostra; a área da direita sempre mostra a conversa
 * aberta (ou a tela vazia da seção).
 */
import { create } from "zustand";
import { api } from "@/lib/ipc";
import type { Jid, MessageKey } from "@/lib/types";
import type { ChatFilter } from "./chats";
import { reportError } from "./notify";

export type RailSection = "chats" | "calls" | "status" | "channels" | "communities" | "archived" | "settings" | "profile";

/** Ordem dos atalhos Ctrl+1..5. */
export const SECTION_SHORTCUTS: RailSection[] = ["chats", "calls", "status", "channels", "communities"];

/** Páginas das configurações (painel esquerdo). `null` = a lista de seções. */
export type SettingsPage =
  | "geral"
  | "perfil"
  | "conta"
  | "privacidade"
  | "conversas"
  | "video-voz"
  | "notificacoes"
  | "armazenamento"
  | "atalhos"
  | "ajuda";

export const SETTINGS_PAGES: SettingsPage[] = ["geral", "perfil", "conta", "privacidade", "conversas", "video-voz", "notificacoes", "armazenamento", "atalhos", "ajuda"];

/** Ação de conversa que pede confirmação (menu de contexto da lista). */
export type ChatConfirm = { kind: "clear" | "delete"; jid: Jid } | null;

interface UiStore {
  activeJid: Jid | null;
  section: RailSection;
  /** Busca da lista de conversas (texto cru do campo; a lista filtra com `useDeferredValue`). */
  query: string;
  filter: ChatFilter;
  /** Busca no modo "nova conversa" (botão verde): lista contatos e aceita um número. */
  newChat: boolean;
  /** "document": escolher a conversa e depois o arquivo (botão "Enviar documento" da tela vazia). */
  newChatFor: "chat" | "document";
  settingsPage: SettingsPage | null;
  logoutOpen: boolean;
  /** Menu ⋮ do cabeçalho da lista. */
  mainMenuOpen: boolean;
  /** Galeria "Mídia" por cima da lista e da conversa. */
  mediaOpen: boolean;
  /** Galeria de uma conversa só (`openMedia(jid)`); `null` = todas. */
  mediaChat: Jid | null;
  /** Conversa cujo papel de parede está sendo editado (diálogo por conversa). */
  wallpaperJid: Jid | null;
  /** Diálogo do fundo padrão (Configurações › Conversas). */
  wallpaperDefaultOpen: boolean;
  confirm: ChatConfirm;
  /** Diálogo "Listas" (criar, renomear, apagar); `addChat` entra na lista criada. */
  listsDialog: { open: boolean; create: boolean; addChat: Jid | null };
  /** Pedido de rolar até uma mensagem depois de abrir a conversa (galeria). */
  jumpTo: MessageKey | null;
  openChat: (jid: Jid) => void;
  closeChat: () => void;
  setSection: (s: RailSection) => void;
  setQuery: (q: string) => void;
  setFilter: (f: ChatFilter) => void;
  setNewChat: (v: boolean, forWhat?: "chat" | "document") => void;
  openSettings: (page?: string | null) => void;
  setSettingsPage: (p: SettingsPage | null) => void;
  /** Compatibilidade: `true` abre as configurações no painel; `false` volta para as conversas. */
  setSettingsOpen: (v: boolean) => void;
  setLogoutOpen: (v: boolean) => void;
  setMainMenuOpen: (v: boolean) => void;
  setMediaOpen: (v: boolean) => void;
  /** Abre a galeria "Mídia" (de uma conversa, ou de todas sem `jid`). */
  openMedia: (jid?: Jid | null) => void;
  setWallpaperJid: (jid: Jid | null) => void;
  setWallpaperDefaultOpen: (v: boolean) => void;
  setConfirm: (c: ChatConfirm) => void;
  openListsDialog: (opts?: { create?: boolean; addChat?: Jid | null }) => void;
  closeListsDialog: () => void;
  setJumpTo: (k: MessageKey | null) => void;
}

const PAGE_ALIASES: Record<string, SettingsPage> = { personalizacao: "conversas", aparencia: "conversas", sobre: "ajuda", midia: "armazenamento", dados: "armazenamento" };

export function toSettingsPage(v: string | null | undefined): SettingsPage | null {
  if (!v) return null;
  if ((SETTINGS_PAGES as string[]).includes(v)) return v as SettingsPage;
  return PAGE_ALIASES[v] ?? null;
}

export const useUi = create<UiStore>((set, get) => ({
  activeJid: null,
  section: "chats",
  query: "",
  filter: "all",
  newChat: false,
  newChatFor: "chat",
  settingsPage: null,
  logoutOpen: false,
  mainMenuOpen: false,
  mediaOpen: false,
  mediaChat: null,
  wallpaperJid: null,
  wallpaperDefaultOpen: false,
  confirm: null,
  listsDialog: { open: false, create: false, addChat: null },
  jumpTo: null,

  openChat: (jid) => {
    const same = get().activeJid === jid;
    set({ activeJid: jid, mediaOpen: false });
    if (!same) void api.setActiveChat(jid).catch(() => undefined);
    void api.markRead(jid).catch((e) => reportError("mark_read", e));
  },
  closeChat: () => {
    if (get().activeJid === null) return;
    set({ activeJid: null });
    void api.setActiveChat(null).catch(() => undefined);
  },
  setSection: (section) => {
    if (get().section === section && !get().mediaOpen) return;
    set({ section, mediaOpen: false, newChat: false, mainMenuOpen: false, ...(section === "settings" ? {} : { settingsPage: null }) });
  },
  setQuery: (query) => set({ query }),
  setFilter: (filter) => set({ filter }),
  setNewChat: (newChat, newChatFor = "chat") =>
    set(newChat ? { newChat, newChatFor, section: "chats", query: "", mediaOpen: false, settingsPage: null } : { newChat, newChatFor: "chat", query: "" }),
  openSettings: (page) => set({ section: "settings", settingsPage: toSettingsPage(page ?? null), mediaOpen: false, newChat: false }),
  setSettingsPage: (settingsPage) => set({ settingsPage }),
  setSettingsOpen: (v) => (v ? get().openSettings() : get().setSection("chats")),
  setLogoutOpen: (logoutOpen) => set({ logoutOpen }),
  setMainMenuOpen: (mainMenuOpen) => set({ mainMenuOpen }),
  setMediaOpen: (mediaOpen) => set(mediaOpen ? { mediaOpen, mediaChat: null } : { mediaOpen }),
  openMedia: (jid) => set({ mediaOpen: true, mediaChat: jid ?? null }),
  setWallpaperJid: (wallpaperJid) => set({ wallpaperJid }),
  setWallpaperDefaultOpen: (wallpaperDefaultOpen) => set({ wallpaperDefaultOpen }),
  setConfirm: (confirm) => set({ confirm }),
  openListsDialog: (opts) => set({ listsDialog: { open: true, create: !!opts?.create, addChat: opts?.addChat ?? null } }),
  closeListsDialog: () => set((s) => ({ listsDialog: { ...s.listsDialog, open: false } })),
  setJumpTo: (jumpTo) => set({ jumpTo }),
}));
