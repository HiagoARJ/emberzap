// Única porta de entrada para o backend. No app roda `invoke`/`listen` do Tauri; no
// navegador (`pnpm dev`) usa a simulação de `mock.ts`, que nunca entra no build de produção.
import type {
  Account,
  ActiveCall,
  CallLogEntry,
  AudioDevices,
  AudioEvent,
  BackendEvent,
  ChannelInfo,
  Chat,
  ChatList,
  ExportFormat,
  ConnectionState,
  Contact,
  GalleryItem,
  GalleryQuery,
  GroupMembers,
  ImportedFile,
  Jid,
  LaunchInfo,
  MediaKind,
  MediaStorage,
  Message,
  MessageInfo,
  MessageKey,
  Participant,
  PickerMediaItem,
  PickerSource,
  PinnedMessage,
  PlaybackState,
  PrivacySettings,
  PrivacyValue,
  Profile,
  Settings,
  StatusContact,
  StatusFeed,
  StickerPack,
  TidyResult,
  VoiceNote,
} from "./types";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export type Invoker = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
export type Listener = <T>(event: string, handler: (payload: T) => void) => Promise<() => void>;

interface Bridge {
  invoke: Invoker;
  listen: Listener;
}

let bridge: Promise<Bridge> | null = null;

function getBridge(): Promise<Bridge> {
  bridge ??= (async (): Promise<Bridge> => {
    if (isTauri) {
      const core = await import("@tauri-apps/api/core");
      const ev = await import("@tauri-apps/api/event");
      return {
        invoke: (cmd, args) => core.invoke(cmd, args),
        listen: async (event, handler) => ev.listen(event, (e) => handler(e.payload as never)),
      };
    }
    if (import.meta.env.DEV || import.meta.env.MODE === "demo") {
      const mock = await import("./mock");
      return { invoke: mock.mockInvoke, listen: mock.mockListen };
    }
    const fail = () => Promise.reject(new Error("O EmberZap precisa ser aberto pelo aplicativo."));
    return { invoke: fail, listen: fail };
  })();
  return bridge;
}

/** Teto de arrastar/colar no app (o mesmo `MAX_TEMP_RAW_BYTES` do backend): o arquivo inteiro passa pela memória do WebView. */
export const MAX_TEMP_RAW_BYTES = 1024 * 1024 * 1024;

/**
 * Só no app: grava em temporário um arquivo que existe apenas no WebView (arrastar, colar) e
 * devolve o caminho. Vai em bytes crus no corpo do `invoke`, sem base64, com o nome no
 * cabeçalho. No navegador cada backend simulado tem o seu `saveTemp`.
 */
export async function saveTempRaw(fileName: string, file: Blob): Promise<string> {
  if (file.size > MAX_TEMP_RAW_BYTES) {
    const mb = (n: number) => Math.ceil(n / (1024 * 1024));
    throw new Error(`"${fileName}" tem ${mb(file.size)} MB; arrastar ou colar aceita até ${mb(MAX_TEMP_RAW_BYTES)} MB. Use o botão de anexar para arquivos maiores.`);
  }
  const core = await import("@tauri-apps/api/core");
  const bytes = new Uint8Array(await file.arrayBuffer());
  return core.invoke<string>("save_temp_raw", bytes, { headers: { "x-file-name": encodeURIComponent(fileName) } });
}

export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const b = await getBridge();
  try {
    return await b.invoke<T>(cmd, args);
  } catch (e) {
    throw new Error(errorMessage(e));
  }
}

export async function onBackendEvent(handler: (e: BackendEvent) => void): Promise<() => void> {
  return (await getBridge()).listen<BackendEvent>("wa://event", handler);
}

export async function onAudioEvent(handler: (e: AudioEvent) => void): Promise<() => void> {
  return (await getBridge()).listen<AudioEvent>("audio://state", handler);
}

/** Pedido de abrir uma conversa vindo de fora (clique numa notificação, bandeja, `whatsapp://`). */
export async function onOpenChat(handler: (jid: Jid) => void): Promise<() => void> {
  return (await getBridge()).listen<{ jid: Jid }>("app://open-chat", (p) => handler(p.jid));
}

export const api = {
  launchInfo: () => call<LaunchInfo>("launch_info"),
  connection: () => call<ConnectionState>("get_connection"),
  account: () => call<Account | null>("get_account"),

  listChats: () => call<Chat[]>("list_chats"),
  getChat: (jid: Jid) => call<Chat | null>("get_chat", { jid }),
  listMessages: (chat: Jid, before: MessageKey | null, limit: number) =>
    call<Message[]>("list_messages", { chat, before, limit }),
  getMessage: (key: MessageKey) => call<Message | null>("get_message", { key }),
  listContacts: () => call<Contact[]>("list_contacts"),
  /** Status (24 h). */
  listStatuses: () => call<StatusFeed>("list_statuses"),
  /** Todos os status guardados (também os de mais de 24 h), agrupados por pessoa. */
  listSavedStatuses: () => call<StatusContact[]>("list_saved_statuses"),
  /** Envia o recibo de visualização (respeita a confirmação de leitura da privacidade). */
  markStatusViewed: (key: MessageKey) => call<void>("mark_status_viewed", { key }),
  postTextStatus: (text: string, backgroundColor: string, font: number) =>
    call<void>("post_text_status", { text, backgroundColor, font }),
  postMediaStatus: (path: string, caption: string | null) => call<void>("post_media_status", { path, caption }),
  deleteStatus: (key: MessageKey) => call<void>("delete_status", { key }),
  muteStatus: (jid: Jid, muted: boolean) => call<void>("mute_status", { jid, muted }),
  /** Salvo, o status fica depois das 24 h, em `media\status\salvos`. */
  saveStatus: (key: MessageKey, saved: boolean) => call<void>("save_status", { key, saved }),

  /** Responde a um status (vai como mensagem citando o status na conversa da pessoa). */
  replyStatus: (key: MessageKey, text: string) => call<void>("reply_status", { key, text }),
  /** Reação ao status com o emoji passado (o coração do visualizador envia "❤️"). */
  reactStatus: (key: MessageKey, emoji: string) => call<void>("react_status", { key, emoji }),

  /** Ligações. */
  listCalls: () => call<CallLogEntry[]>("list_calls"),
  activeCall: () => call<ActiveCall | null>("active_call"),
  /** Só voz 1:1, experimental; rejeita com mensagem clara se não houver suporte. */
  startCall: (jid: Jid) => call<void>("start_call", { jid }),
  acceptCall: (id: string) => call<void>("accept_call", { id }),
  rejectCall: (id: string) => call<void>("reject_call", { id }),
  endCall: (id: string) => call<void>("end_call", { id }),
  setCallMuted: (id: string, muted: boolean) => call<void>("set_call_muted", { id, muted }),
  clearCallLog: () => call<void>("clear_call_log"),

  /** Canais. Os seguidos já vêm em `listChats` com `kind: "newsletter"`. */
  channelInfo: (jid: Jid) => call<ChannelInfo>("channel_info", { jid }),
  /** Diretório de canais; rejeita com mensagem clara se o servidor não permitir a busca. */
  searchChannels: (query: string) => call<ChannelInfo[]>("search_channels", { query }),
  recommendedChannels: () => call<ChannelInfo[]>("recommended_channels"),
  followChannel: (jid: Jid) => call<void>("follow_channel", { jid }),
  unfollowChannel: (jid: Jid) => call<void>("unfollow_channel", { jid }),
  /** Aceita o link inteiro ou só o código. */
  channelFromLink: (link: string) => call<ChannelInfo>("channel_from_link", { link }),
  createChannel: (name: string, description: string | null, picturePath: string | null) =>
    call<ChannelInfo>("create_channel", { name, description, picturePath }),

  /** Painel de expressões: figurinhas/GIFs que você enviou ou recebeu, favoritas e pacotes. */
  listPickerMedia: (source: PickerSource, search: string | null) =>
    call<PickerMediaItem[]>("list_picker_media", { source, search }),
  listStickerPacks: () => call<StickerPack[]>("list_sticker_packs"),
  /** Reenvia uma figurinha/GIF já conhecido (sem novo upload quando possível). */
  sendPickerMedia: (chat: Jid, id: string, quoted: MessageKey | null) =>
    call<void>("send_picker_media", { chat, id, quoted }),
  /** Sincroniza com as favoritas do celular. */
  setStickerFavorite: (id: string, favorite: boolean) => call<void>("set_sticker_favorite", { id, favorite }),
  /** Converte uma imagem em figurinha WebP 512×512 e devolve o caminho para `sendMedia(..., "sticker", ...)`. */
  createSticker: (sourcePath: string) => call<string>("create_sticker", { sourcePath }),
  /** Figurinha animada a partir de um vídeo (os primeiros 10 s, até 500 KB). O som vai à parte, por `prepareStickerSound`. */
  createVideoSticker: (sourcePath: string) => call<string>("create_video_sticker", { sourcePath }),
  /** Som de figurinha nova a partir de um áudio ou do som de um vídeo (Ogg/Opus, até 10 s). */
  prepareStickerSound: (sourcePath: string) => call<VoiceNote>("prepare_sticker_sound", { sourcePath }),
  /** Envia a figurinha com som (`stickerPath` de `createSticker`, `soundPath` de `prepareStickerSound`). */
  sendSoundSticker: (chat: Jid, stickerPath: string, soundPath: string) =>
    call<void>("send_sound_sticker", { chat, stickerPath, soundPath }),
  /** Som de um item do painel de figurinhas (ouvir antes de enviar). */
  pickerStickerAudio: (id: string) => call<string>("picker_sticker_audio", { id }),

  /** Galeria "Mídia": de todas as conversas ou de uma (`query.chat`). */
  listGallery: (query: GalleryQuery) => call<GalleryItem[]>("list_gallery", { query }),
  /** Apaga para mim várias mensagens (seleção da galeria). */
  deleteForMe: (keys: MessageKey[]) => call<void>("delete_for_me", { keys }),

  sendText: (chat: Jid, text: string, quoted: MessageKey | null) =>
    call<void>("send_text", { chat, text, quoted }),
  sendMedia: (chat: Jid, path: string, kind: MediaKind, caption: string | null) =>
    call<void>("send_media", { chat, path, kind, caption }),
  markRead: (chat: Jid) => call<void>("mark_read", { chat }),
  /** Áudio de voz recebido foi ouvido: grava "reproduzida" e manda o recibo a quem enviou. */
  markPlayed: (key: MessageKey) => call<void>("mark_played", { key }),
  /** Arquivo do som da figurinha (baixado na primeira vez), para tocar com `audioPlay`. */
  stickerAudio: (key: MessageKey) => call<string>("sticker_audio", { key }),
  /** Ações sincronizadas com o celular (app state do WhatsApp). */
  markUnread: (chat: Jid) => call<void>("mark_unread", { chat }),
  setPinned: (chat: Jid, pinned: boolean) => call<void>("set_pinned", { chat, pinned }),
  setArchived: (chat: Jid, archived: boolean) => call<void>("set_archived", { chat, archived }),
  /** `untilSecs` Unix em segundos; `null` tira o silêncio; `Number.MAX_SAFE_INTEGER` = sempre. */
  setMuted: (chat: Jid, untilSecs: number | null) => call<void>("set_muted", { chat, untilSecs }),
  /** Apaga a conversa só neste aparelho e nos vinculados (não apaga para os outros). */
  deleteChat: (chat: Jid) => call<void>("delete_chat", { chat }),
  /** Limpa as mensagens mantendo a conversa na lista. */
  clearChat: (chat: Jid) => call<void>("clear_chat", { chat }),
  /** Exporta a conversa para `path` (txt no formato do WhatsApp, html ou json); com mídia, gera um .zip. Devolve o caminho final. */
  exportChat: (chat: Jid, format: ExportFormat, path: string, includeMedia: boolean) =>
    call<string>("export_chat", { chat, format, path, includeMedia }),
  /** Denuncia a conversa (as últimas mensagens vão para análise do WhatsApp); `block` também bloqueia. */
  reportChat: (chat: Jid, block: boolean) => call<void>("report_chat", { chat, block }),
  forwardMessages: (keys: MessageKey[], toChats: Jid[]) => call<void>("forward_messages", { keys, toChats }),
  starMessages: (keys: MessageKey[], starred: boolean) => call<void>("star_messages", { keys, starred }),
  /** Mensagens favoritadas (de uma conversa ou de todas). */
  listStarred: (chat: Jid | null) => call<Message[]>("list_starred", { chat }),
  /** "Dados da mensagem": recibos por destinatário e quantos deveriam receber. */
  getMessageInfo: (key: MessageKey) => call<MessageInfo>("get_message_info", { key }),
  /** Nomes dos participantes de cada grupo (legenda do "Encaminhar mensagem para"). */
  listGroupMembers: () => call<GroupMembers[]>("list_group_members"),
  /** Participantes de um grupo, para a lista de menções ao digitar "@". */
  groupParticipants: (chat: Jid) => call<Participant[]>("group_participants", { chat }),
  /** Listas de conversas. */
  listChatLists: () => call<ChatList[]>("list_chat_lists"),
  createChatList: (name: string, color: string | null) => call<ChatList>("create_chat_list", { name, color }),
  renameChatList: (id: string, name: string) => call<void>("rename_chat_list", { id, name }),
  deleteChatList: (id: string) => call<void>("delete_chat_list", { id }),
  setChatInList: (chat: Jid, listId: string, inList: boolean) =>
    call<void>("set_chat_in_list", { chat, listId, inList }),
  downloadMedia: (key: MessageKey) => call<void>("download_media", { key }),
  react: (key: MessageKey, emoji: string) => call<void>("react", { key, emoji }),
  revoke: (key: MessageKey) => call<void>("revoke", { key }),
  /** Fixa no topo da conversa por `durationSecs` (24 h, 7 ou 30 dias) ou desafixa. */
  pinMessage: (key: MessageKey, pinned: boolean, durationSecs: number) =>
    call<void>("pin_message", { key, pinned, durationSecs }),
  /** Fixadas da conversa que ainda valem, da mais recente para a mais antiga. */
  listPinned: (chat: Jid) => call<PinnedMessage[]>("list_pinned", { chat }),
  /** Figurinha de uma mensagem: id no painel e se já é favorita (`null` = não é figurinha). */
  messageStickerFavorite: (key: MessageKey) =>
    call<{ id: string; favorite: boolean } | null>("message_sticker_favorite", { key }),
  edit: (key: MessageKey, text: string) => call<void>("edit_message", { key, text }),
  setTyping: (chat: Jid, typing: boolean) => call<void>("set_typing", { chat, typing }),
  subscribePresence: (jid: Jid) => call<void>("subscribe_presence", { jid }),
  /** `group`: um grupo em comum, para a foto de quem não está na agenda. */
  fetchAvatar: (jid: Jid, group: Jid | null = null) => call<void>("fetch_avatar", { jid, group }),
  /** Foto em tamanho cheio (URL carregável), para ver ampliada; `null` = sem foto. */
  fetchFullAvatar: (jid: Jid, group: Jid | null = null) => call<string | null>("fetch_full_avatar", { jid, group }),

  requestPairingCode: (phone: string) => call<void>("request_pairing_code", { phone }),
  reconnect: () => call<void>("reconnect"),
  logout: () => call<void>("logout"),
  /** Outra conta de WhatsApp: abre uma janela nova (processo próprio) que mostra o QR. */
  addAccount: () => call<void>("add_account"),
  /** Só nas contas extras: pede confirmação, desconecta, apaga os dados daqui e fecha. */
  removeAccount: () => call<void>("remove_account"),
  /** `removable`: conta extra; `several`: há mais de uma conta (o título mostra qual é). */
  accountMode: () => call<{ removable: boolean; several: boolean }>("account_mode"),

  /** Abre com o aplicativo padrão do sistema. */
  openPath: (path: string) => call<void>("open_path", { path }),
  /** Abre um link (`http(s)`/`mailto`) no navegador padrão. */
  openUrl: (url: string) => call<void>("open_url", { url }),
  /** Abre `%LOCALAPPDATA%\emberzap\logs` no Explorer (para mandar o log ao relatar um problema). */
  openLogsFolder: () => call<void>("open_logs_folder"),
  /** Mostra o arquivo selecionado no Explorer. */
  revealPath: (path: string) => call<void>("reveal_path", { path }),
  /** "Salvar como…": copia a mídia da conversa para `dest` (escolhido no diálogo). */
  saveFileAs: (path: string, dest: string) => call<void>("save_file_as", { path, dest }),
  /** Uso de cada pasta de mídia (Configurações › Armazenamento). */
  mediaStorage: () => call<MediaStorage>("media_storage"),
  /** Organiza o que estiver solto (dados de versões antigas) e limpa o que sobrou. */
  tidyMedia: () => call<TidyResult>("tidy_media"),
  openMediaFolder: () => call<void>("open_media_folder"),
  /** Abre a janela "Compartilhar" do Windows com o arquivo. */
  shareFile: (path: string) => call<void>("share_file", { path }),
  /** Grava um arquivo temporário (ex.: imagem colada) e devolve o caminho. */
  saveTemp: (fileName: string, bytesBase64: string) =>
    call<string>("save_temp", { fileName, bytesBase64 }),

  voiceStart: () => call<void>("voice_start"),
  /** Para a gravação; com `chat` envia como mensagem de voz, sem ele descarta. */
  voiceStop: (chat: Jid | null) => call<VoiceNote | null>("voice_stop", { chat }),
  /** Para a gravação e só guarda o arquivo (som de figurinha). */
  voiceStopKeep: () => call<VoiceNote | null>("voice_stop_keep"),
  audioPlay: (path: string) => call<void>("audio_play", { path }),
  audioToggle: () => call<void>("audio_toggle"),
  audioStop: () => call<void>("audio_stop"),
  audioSeek: (positionMs: number) => call<void>("audio_seek", { positionMs }),
  audioSpeed: (speed: number) => call<void>("audio_speed", { speed }),
  audioState: () => call<PlaybackState>("audio_state"),

  /** Perfil › nome, recado e foto (sincronizados com o WhatsApp). */
  getProfile: () => call<Profile>("get_profile"),
  setPushName: (name: string) => call<void>("set_push_name", { name }),
  setAbout: (text: string) => call<void>("set_about", { text }),
  setProfilePicture: (sourcePath: string) => call<void>("set_profile_picture", { sourcePath }),
  removeProfilePicture: () => call<void>("remove_profile_picture"),

  /** Privacidade (servidor do WhatsApp). */
  getPrivacy: () => call<PrivacySettings>("get_privacy"),
  setPrivacy: (key: Exclude<keyof PrivacySettings, "defaultDisappearingSecs">, value: PrivacyValue) =>
    call<void>("set_privacy", { key, value }),
  setDefaultDisappearing: (secs: number | null) => call<void>("set_default_disappearing", { secs }),
  /** Mensagens temporárias de uma conversa; `null` desliga. */
  setChatDisappearing: (chat: Jid, secs: number | null) => call<void>("set_chat_disappearing", { chat, secs }),
  getBlocklist: () => call<Contact[]>("get_blocklist"),
  block: (jid: Jid) => call<void>("block", { jid }),
  unblock: (jid: Jid) => call<void>("unblock", { jid }),

  /** Vídeo e voz › dispositivos para gravar e tocar mensagens de voz. */
  listAudioDevices: () => call<AudioDevices>("list_audio_devices"),
  /** Toca um som curto no dispositivo de saída escolhido. */
  testAudioOutput: () => call<void>("test_audio_output"),

  getSettings: () => call<Settings>("get_settings"),
  /** Grava e aplica na hora (tema, efeito, ícone do programa). */
  setSettings: (settings: Settings) => call<void>("set_settings", { settings }),
  /** Copia uma imagem para `data_dir/backgrounds` (redimensionada para no máx. 2560 px). */
  importBackground: (sourcePath: string) => call<ImportedFile>("import_background", { sourcePath }),
  /** Copia uma fonte de emoji (.ttf/.otf/.woff2) para `data_dir/fonts`. */
  importEmojiFont: (sourcePath: string) => call<ImportedFile>("import_emoji_font", { sourcePath }),
  /** Copia e converte uma imagem para `data_dir/icon/custom.png` (256×256, quadrada). */
  importAppIcon: (sourcePath: string) => call<ImportedFile>("import_app_icon", { sourcePath }),
  /** Contador de não lidas no ícone da barra de tarefas e da bandeja. */
  setUnreadBadge: (count: number) => call<void>("set_unread_badge", { count }),
  /** Conversa visível agora; o backend não notifica mensagens dela com a janela em foco. */
  setActiveChat: (jid: Jid | null) => call<void>("set_active_chat", { jid }),
};

export type Api = typeof api;
