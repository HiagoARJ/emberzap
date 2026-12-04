// Contrato JSON entre a interface e o backend Tauri (`src-tauri`). Os campos são
// camelCase; o lado Rust espelha estes tipos com `#[serde(rename_all = "camelCase")]`.
// Mudança aqui exige mudança em `src-tauri/src/dto.rs` e em `lib/mock.ts`.

export type Jid = string;

export interface MessageKey {
  chat: Jid;
  id: string;
  fromMe: boolean;
}

export type ChatKind = "direct" | "group" | "newsletter" | "broadcast";

export interface Chat {
  jid: Jid;
  kind: ChatKind;
  /** Melhor nome para exibir, já resolvido pelo backend (agenda › perfil › número). */
  displayName: string;
  /** Unix em segundos da última mensagem; 0 sem mensagens. */
  lastTs: number;
  lastPreview: string | null;
  unread: number;
  archived: boolean;
  pinned: boolean;
  /** Unix em segundos; `Number.MAX_SAFE_INTEGER` = silenciado para sempre. */
  mutedUntil: number | null;
  /** URL carregável pelo WebView (`convertFileSrc`), ou `null` sem foto. */
  avatarUrl: string | null;
  /** Resumo estruturado da última mensagem, para a prévia da lista ("Você: ✓✓ 📷 Foto"). */
  lastMessage: LastMessage | null;
  /** Prazo das mensagens temporárias (segundos); `null` = desligado. Mostra o relógio no avatar. */
  disappearingSecs: number | null;
  /** Listas (`ChatList.id`) em que a conversa está. */
  lists: string[];
}

/** Lista de conversas do usuário ("Adicionar à lista"), sincronizada com o celular quando possível. */
export interface ChatList {
  id: string;
  name: string;
  /** Cor de destaque (`#rrggbb`) ou `null`. */
  color: string | null;
  chatCount: number;
}

export type ExportFormat = "txt" | "html" | "json";

/** Última mensagem de uma conversa, no formato que a lista precisa. */
export interface LastMessage {
  fromMe: boolean;
  /** Nome curto de quem enviou (primeiro nome em grupos); "Você" quando `fromMe`. */
  senderName: string;
  /** `false` quando o nome vem do perfil e não da agenda: a lista mostra "~Nome", como o WhatsApp. */
  senderSaved: boolean;
  /** Só significa algo quando `fromMe`. */
  status: MessageStatus;
  /** "text" ou o tipo de mídia; "revoked", "system", "location", "contactCard", "unsupported" para os demais. */
  kind: "text" | MediaKind | "revoked" | "system" | "location" | "contactCard" | "unsupported";
  /** Texto, legenda ou nome do arquivo, numa linha; `null` sem texto (ex.: foto sem legenda). */
  text: string | null;
  /** Duração de áudio/voz/vídeo. */
  durationSecs: number | null;
}

export interface Contact {
  jid: Jid;
  name: string | null;
  pushName: string | null;
  displayName: string;
  avatarUrl: string | null;
}

/** Cartão do link de uma mensagem de texto. `large`: imagem grande em cima (`imageUrl` chega
 *  quando o download termina; até lá a `thumbnail` ocupa o lugar); senão, miniatura à esquerda. */
export interface LinkPreview {
  url: string;
  title: string | null;
  description: string | null;
  domain: string;
  /** Miniatura embutida (data URL). */
  thumbnail: string | null;
  imageUrl: string | null;
  large: boolean;
}

/** Destinatário de uma mensagem nossa em "Dados da mensagem"; horários em Unix segundos. */
export interface Recipient {
  jid: Jid;
  name: string;
  /** `false` = nome de perfil: o WhatsApp mostra "~Nome" e o número ao lado. */
  saved: boolean;
  avatarUrl: string | null;
  deliveredAt: number | null;
  readAt: number | null;
  playedAt: number | null;
}

export interface MessageInfo {
  group: boolean;
  /** Quem já mandou recibo, do mais recente para o mais antigo. */
  recipients: Recipient[];
  /** Quantos deveriam receber (membros sem a conta; 1 na direta), para os "N restantes";
   *  `null` quando o grupo não pôde ser consultado. */
  expected: number | null;
}

/** Nomes dos participantes de um grupo: salvos, depois "~perfil", depois números. */
export interface GroupMembers {
  chat: Jid;
  names: string[];
}

export type MessageStatus = "failed" | "pending" | "sent" | "delivered" | "read" | "played";

export type MediaKind = "image" | "video" | "gif" | "audio" | "voice" | "document" | "sticker";

export interface Media {
  kind: MediaKind;
  mime: string;
  fileName: string | null;
  size: number | null;
  caption: string | null;
  durationSecs: number | null;
  width: number | null;
  height: number | null;
  /** Miniatura embutida como `data:image/jpeg;base64,...`. */
  thumbnail: string | null;
  /** Arquivo já baixado: caminho no disco e URL carregável pelo WebView. */
  localPath: string | null;
  localUrl: string | null;
  /** 64 amplitudes 0–100 de mensagens de voz, quando conhecidas. */
  waveform: number[] | null;
  /** Figurinha com som (o arquivo vem por `stickerAudio`). Opcional para as simulações. */
  hasAudio?: boolean;
}

export type MessageContent =
  | { type: "text"; text: string }
  | { type: "media"; media: Media }
  | { type: "location"; latitude: number; longitude: number; name: string | null }
  | { type: "contactCard"; displayName: string; vcard: string }
  | { type: "revoked" }
  | { type: "system"; text: string }
  | { type: "unsupported"; what: string };

export interface Quoted {
  id: string;
  sender: Jid;
  senderName: string;
  preview: string;
  /** Conversa da citada quando ela é de outra (resposta em particular a um grupo, a status). */
  chat?: Jid;
  /** Nome dessa conversa: a citação mostra "Nome · Grupo". */
  chatName?: string;
}

/** Participante de grupo para a lista de menções ("@tiag"). */
export interface Participant {
  jid: Jid;
  /** Nome dos contatos (se salvo), senão o de perfil, senão o número. */
  name: string;
  /** Nome de perfil quando difere de `name`. */
  pushName?: string | null;
  saved: boolean;
}

/** Mensagem fixada no topo da conversa e até quando vale (Unix em segundos). */
export interface PinnedMessage {
  message: Message;
  expiresAt: number;
}

export interface Reaction {
  sender: Jid;
  senderName: string;
  emoji: string;
  ts: number;
}

export interface Message {
  key: MessageKey;
  sender: Jid;
  senderName: string;
  /** Unix em segundos. */
  timestamp: number;
  content: MessageContent;
  status: MessageStatus;
  quoted: Quoted | null;
  reactions: Reaction[];
  edited: boolean;
  /** Mensagem favoritada (estrela), sincronizada com o celular. */
  starred: boolean;
  /** Mensagem encaminhada (e se foi encaminhada muitas vezes). */
  forwarded: "no" | "once" | "many";
  /** Cartão do link (texto com prévia). Opcional para as simulações antigas. */
  linkPreview?: LinkPreview | null;
  /** Menções do texto (`@⁨nome⁩`), na ordem; ausente quando não há. */
  mentions?: Mention[];
}

/** Menção: clicar no `@nome` abre a conversa com `jid`. */
export interface Mention {
  name: string;
  jid: Jid;
}

export type ConnectionState =
  | { state: "starting" }
  | { state: "waitingForQr"; code: string; expiresInSecs: number }
  | { state: "pairingCode"; code: string; expiresInSecs: number }
  | { state: "connecting" }
  | { state: "syncing" }
  | { state: "online" }
  | { state: "offline"; reason: string }
  | { state: "loggedOut" };

export type ChatActivity = "idle" | "typing" | "recording";

export interface Account {
  jid: Jid;
  pushName: string | null;
}

/** Payload do evento Tauri `wa://event`. */
export type BackendEvent =
  | { type: "connection"; state: ConnectionState }
  | { type: "chatsChanged" }
  | { type: "messagesChanged"; chat: Jid }
  | { type: "contactsChanged" }
  | { type: "activity"; chat: Jid; participant: Jid; activity: ChatActivity }
  | { type: "presence"; jid: Jid; online: boolean; lastSeen: number | null }
  | { type: "mediaDownloaded"; key: MessageKey; localPath: string; localUrl: string }
  | { type: "mediaFailed"; key: MessageKey; message: string }
  | { type: "account"; account: Account }
  /** Status novos, vistos ou expirados: releia `api.listStatuses`. */
  | { type: "statusChanged" }
  /** Histórico de ligações mudou: releia `api.listCalls`. */
  | { type: "callsChanged" }
  /** Ligação recebida ou em andamento mudou de estado. */
  | { type: "call"; call: ActiveCall }
  | { type: "error"; context: string; message: string };

export interface PlaybackState {
  path: string | null;
  positionMs: number;
  durationMs: number;
  playing: boolean;
  speed: number;
  /** Tocou até o fim sozinho (a posição volta a zero); puxa o próximo áudio da sequência. */
  ended?: boolean;
}

/** Payload do evento Tauri `audio://state`, emitido ~10x/s enquanto toca ou grava. */
export type AudioEvent =
  | { type: "playback"; state: PlaybackState }
  | { type: "recording"; level: number; elapsedMs: number };

export interface VoiceNote {
  path: string;
  durationSecs: number;
  waveform: number[];
}

export type ThemeMode = "system" | "dark" | "light";
export type WindowEffect = "mica" | "acrylic" | "none";

/** Fundo da área de mensagens. */
export interface ChatBackground {
  /** "default" = cor do tema; "solid" = `color`; "gradient" = `color` → `color2`; "image" = `imagePath`. */
  kind: "default" | "solid" | "gradient" | "image";
  /** Cor CSS hexadecimal (`#rrggbb`). */
  color: string | null;
  color2: string | null;
  /** Ângulo do degradê em graus. */
  angle: number;
  /** Imagem já copiada para a pasta de dados por `api.importBackground`. */
  imagePath: string | null;
  /** URL carregável pelo WebView, preenchida pelo backend a partir de `imagePath`. */
  imageUrl: string | null;
  /** Desenhos discretos (padrão de ícones) por cima do fundo. */
  doodles: boolean;
  /** 0–80: escurece o fundo para manter as bolhas legíveis. */
  dim: number;
  /** 0–20 px de desfoque da imagem. */
  blur: number;
}

export const DEFAULT_CHAT_BACKGROUND: ChatBackground = {
  kind: "default",
  color: null,
  color2: null,
  angle: 160,
  imagePath: null,
  imageUrl: null,
  doodles: true,
  dim: 0,
  blur: 0,
};

/** Variantes embutidas do ícone do programa; "custom" usa `customIconPath`. */
export type AppIconId = "default" | "classic" | "graphite" | "light" | "ocean" | "sunset" | "mono" | "custom";

export const APP_ICON_IDS: Exclude<AppIconId, "custom">[] = [
  "default",
  "classic",
  "graphite",
  "light",
  "ocean",
  "sunset",
  "mono",
];

export interface Settings {
  theme: ThemeMode;
  /** Tema de cores (`stores/palettes.ts`); `null` = "Padrão", que segue `theme`. */
  palette: string | null;
  effect: WindowEffect;
  notifications: boolean;
  /** Mostrar o texto da mensagem na notificação. */
  notificationPreview: boolean;
  closeToTray: boolean;
  startMinimized: boolean;
  enterToSend: boolean;
  /** Fundo padrão de todas as conversas, um para cada tema. */
  chatBackgroundDark: ChatBackground;
  chatBackgroundLight: ChatBackground;
  /** Fundo próprio de uma conversa; vale nos dois temas e vence o padrão. */
  chatBackgroundOverrides: Record<Jid, ChatBackground>;
  /** Ícone da janela, da barra de tarefas e da bandeja (aplicado na hora pelo backend). */
  appIcon: AppIconId;
  /** PNG/ICO/JPG copiado para a pasta de dados por `api.importAppIcon`. */
  customIconPath: string | null;
  /** Conversas do filtro "Favoritas", na ordem em que foram marcadas (só neste computador). */
  favoriteChats: Jid[];
  /** Geral › Iniciar o emberzap ao entrar no Windows. */
  launchAtStartup: boolean;
  /** Notificações › sons e grupos. */
  messageSound: boolean;
  groupNotifications: boolean;
  groupSound: boolean;
  /** Notificar reações às suas mensagens. */
  reactionNotifications: boolean;
  /** Conta › mostrar aviso na conversa quando o código de segurança de um contato mudar. */
  securityNotifications: boolean;
  /** Vídeo e voz › dispositivos de áudio (`AudioDevice.id`); `null` = padrão do Windows. */
  inputDevice: string | null;
  outputDevice: string | null;
  /** Ligações › Favoritos. */
  favoriteCallContacts: Jid[];
  /** Armazenamento › baixar mídia automaticamente (chave geral). */
  autoDownloadEnabled: boolean;
  /** Regras padrão por tipo de mídia. */
  autoDownload: AutoDownloadRules;
  /** Regras de uma conversa; vencem as padrão (inclusive com a chave geral desligada). */
  autoDownloadOverrides: Record<Jid, AutoDownloadRules>;
  /** Armazenamento › minutos que a mídia de canais e comunidades fica no disco; 0 = sem prazo. */
  communityMediaTtlMinutes: number;
  /** Fonte de emoji escolhida pelo usuário (`api.importEmojiFont`); `null` = a embutida. */
  customEmojiFontPath: string | null;
  /** URL carregável da fonte acima, preenchida pelo backend. */
  customEmojiFontUrl: string | null;
}

/** Quais tipos baixar sozinhos, e até que tamanho. */
export interface AutoDownloadRules {
  image: boolean;
  audio: boolean;
  /** Mensagens de voz. */
  voice: boolean;
  video: boolean;
  gif: boolean;
  document: boolean;
  sticker: boolean;
  /** Limite por arquivo em MB; 0 = sem limite. */
  maxSizeMb: number;
}

export const DEFAULT_AUTO_DOWNLOAD: AutoDownloadRules = {
  image: true,
  audio: true,
  voice: true,
  video: false,
  gif: true,
  document: false,
  sticker: true,
  maxSizeMb: 16,
};

export type PrivacyValue = "all" | "contacts" | "contactBlacklist" | "none" | "matchLastSeen";

/** Privacidade da conta, guardada no servidor do WhatsApp (vale em todos os aparelhos). */
export interface PrivacySettings {
  lastSeen: PrivacyValue;
  /** "all" | "matchLastSeen". */
  online: PrivacyValue;
  profilePhoto: PrivacyValue;
  about: PrivacyValue;
  groups: PrivacyValue;
  /** Confirmação de leitura: "all" (ligada) | "none" (desligada). */
  readReceipts: PrivacyValue;
  /** Prazo padrão de mensagens temporárias em conversas novas (segundos); `null` = desligado. */
  defaultDisappearingSecs: number | null;
}

export interface Profile {
  jid: Jid;
  pushName: string | null;
  about: string | null;
  avatarUrl: string | null;
}

export interface AudioDevice {
  id: string;
  name: string;
  isDefault: boolean;
}

/** Uma atualização de status (expira em 24 h). */
export interface StatusItem {
  key: MessageKey;
  sender: Jid;
  timestamp: number;
  content:
    | { type: "text"; text: string; backgroundColor: string | null; font: number | null }
    | { type: "media"; media: Media };
  viewed: boolean;
  /** Salvo pelo usuário: fica depois das 24 h (aba "Salvos"). */
  saved: boolean;
}

/** Status de um contato, para a lista "Recente"/"Vistos". */
export interface StatusContact {
  jid: Jid;
  displayName: string;
  avatarUrl: string | null;
  /** Em ordem cronológica; o anel do avatar tem um segmento por item. */
  items: StatusItem[];
  allViewed: boolean;
  muted: boolean;
}

export interface StatusFeed {
  mine: StatusItem[];
  recent: StatusContact[];
  viewed: StatusContact[];
  muted: StatusContact[];
}

export type ChannelRole = "owner" | "admin" | "subscriber" | "guest";

export interface ChannelInfo {
  jid: Jid;
  name: string;
  description: string | null;
  avatarUrl: string | null;
  subscribers: number | null;
  verified: boolean;
  role: ChannelRole;
  /** Código do link de convite (`whatsapp.com/channel/<code>`). */
  inviteCode: string | null;
}

export type CallDirection = "incoming" | "outgoing";
export type CallOutcome = "answered" | "missed" | "declined" | "unanswered" | "elsewhere";

/** Linha do histórico de ligações; ligações seguidas do mesmo contato e tipo viram uma com `count`. */
export interface CallLogEntry {
  id: string;
  peer: Jid;
  peerName: string;
  avatarUrl: string | null;
  video: boolean;
  direction: CallDirection;
  outcome: CallOutcome;
  timestamp: number;
  durationSecs: number | null;
  count: number;
}

export type ActiveCallState = "ringing" | "calling" | "connecting" | "active" | "ended";

/** Ligação em andamento (só voz 1:1 é suportada, e de forma experimental). */
export interface ActiveCall {
  id: string;
  peer: Jid;
  peerName: string;
  avatarUrl: string | null;
  direction: CallDirection;
  video: boolean;
  state: ActiveCallState;
  /** Unix em segundos de quando ficou `active`. */
  startedAt: number | null;
  muted: boolean;
  /** Motivo quando `ended` (ex.: "Recusada", "Sem resposta", "Atendida em outro aparelho"). */
  endReason: string | null;
}

/** Figurinha ou GIF do painel de expressões (recentes, favoritas, pacotes). */
export interface PickerMediaItem {
  /** Identificador estável (hash do arquivo ou id do item no pacote). */
  id: string;
  kind: "sticker" | "gif";
  media: Media;
  favorite: boolean;
  /** Unix em segundos do último uso por você; `null` se só recebida. */
  lastUsed: number | null;
  /** Emojis associados (busca local). */
  emojis: string[];
}

export type PickerSource = "recentStickers" | "favoriteStickers" | "recentGifs" | { pack: string };

export interface StickerPack {
  id: string;
  name: string;
  /** Miniatura da aba. */
  tray: string | null;
  itemCount: number;
}

/** Abas da galeria "Mídia" (todas as conversas ou uma só). */
export type MediaTab = "media" | "documents" | "links";

/** Item da galeria: uma mensagem com mídia, documento ou link. */
export interface GalleryItem {
  key: MessageKey;
  chatName: string;
  senderName: string;
  timestamp: number;
  /** Abas "media" (imagem, vídeo, GIF, figurinha) e "documents". */
  media: Media | null;
  /** Aba "links": primeira URL da mensagem e o texto em volta. */
  url: string | null;
  text: string | null;
}

export interface GalleryQuery {
  tab: MediaTab;
  /** `null` = todas as conversas. */
  chat: Jid | null;
  /** Filtra por legenda, nome de arquivo, URL ou remetente. */
  search: string | null;
  /** "newest" (padrão) ou "oldest"; documentos também por "largest". */
  sort: "newest" | "oldest" | "largest";
  /** Paginação: itens anteriores (ou posteriores, se `sort = "oldest"`) a este. */
  cursor: MessageKey | null;
  limit: number;
}

export interface AudioDevices {
  inputs: AudioDevice[];
  outputs: AudioDevice[];
}

export const DEFAULT_SETTINGS: Settings = {
  theme: "system",
  effect: "mica",
  notifications: true,
  notificationPreview: true,
  palette: null,
  closeToTray: true,
  startMinimized: false,
  enterToSend: true,
  chatBackgroundDark: DEFAULT_CHAT_BACKGROUND,
  chatBackgroundLight: DEFAULT_CHAT_BACKGROUND,
  chatBackgroundOverrides: {},
  appIcon: "default",
  customIconPath: null,
  favoriteChats: [],
  launchAtStartup: false,
  messageSound: true,
  groupNotifications: true,
  groupSound: true,
  reactionNotifications: true,
  securityNotifications: false,
  inputDevice: null,
  outputDevice: null,
  favoriteCallContacts: [],
  autoDownloadEnabled: true,
  autoDownload: DEFAULT_AUTO_DOWNLOAD,
  autoDownloadOverrides: {},
  communityMediaTtlMinutes: 360,
  customEmojiFontPath: null,
  customEmojiFontUrl: null,
};

/** Pasta de `media\` (Configurações › Armazenamento); `status-saved` = `status\salvos`, `other` = arquivos soltos de uma versão antiga. */
export type MediaFolder = "stickers" | "chats" | "groups" | "community" | "status" | "status-saved" | "links" | "other";

export interface MediaStorage {
  path: string;
  folders: { folder: MediaFolder; files: number; bytes: number }[];
}

/** Resultado de "Organizar e limpar agora". */
export interface TidyResult {
  moved: number;
  deduplicated: number;
  filesRemoved: number;
  bytesRemoved: number;
  statusesRemoved: number;
}

/** Arquivo importado para a pasta de dados do app. */
export interface ImportedFile {
  path: string;
  url: string;
}

export interface LaunchInfo {
  version: string;
  /** Rodando com o backend de demonstração (`--demo`). */
  demo: boolean;
  /** Material de vidro realmente aplicado na janela (pode ser "none" mesmo pedindo "mica"). */
  effect: WindowEffect;
}
