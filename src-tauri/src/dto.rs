//! Espelho em Rust de `ui/src/lib/types.ts`: o JSON que vai e volta pelo IPC.
//!
//! Os campos são camelCase e os enums com dados usam a mesma tag do TypeScript (`type` ou
//! `state`). Mudar aqui exige mudar lá (e o teste no fim deste arquivo, que confere os nomes).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub type Jid = String;

/// `Number.MAX_SAFE_INTEGER`: o "silenciado para sempre" do lado JS.
pub const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageKey {
    pub chat: Jid,
    pub id: String,
    pub from_me: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChatKind {
    Direct,
    Group,
    Newsletter,
    Broadcast,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub jid: Jid,
    pub kind: ChatKind,
    pub display_name: String,
    pub last_ts: i64,
    pub last_preview: Option<String>,
    pub unread: u32,
    pub archived: bool,
    pub pinned: bool,
    pub muted_until: Option<i64>,
    pub avatar_url: Option<String>,
    pub last_message: Option<LastMessage>,
    /// Prazo das mensagens temporárias em segundos; `None` = desligadas.
    pub disappearing_secs: Option<u32>,
    /// Listas (`ChatList.id`) em que a conversa está.
    pub lists: Vec<String>,
}

/// Lista de conversas ("Adicionar à lista").
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatList {
    pub id: String,
    pub name: String,
    /// `#rrggbb`.
    pub color: Option<String>,
    pub chat_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    Txt,
    Html,
    Json,
}

/// Mensagem encaminhada: `"no"`, `"once"` ou `"many"` (encaminhada com frequência).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Forwarded {
    #[default]
    No,
    Once,
    Many,
}

/// Tipo da última mensagem para a prévia da lista: `"text"`, um `MediaKind` ou os demais.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LastMessageKind {
    Text,
    Image,
    Video,
    Gif,
    Audio,
    Voice,
    Document,
    Sticker,
    Revoked,
    System,
    Location,
    ContactCard,
    Unsupported,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastMessage {
    pub from_me: bool,
    /// "Você" ou o primeiro nome de quem enviou.
    pub sender_name: String,
    /// `false` quando o nome veio do perfil (push name), não da agenda.
    pub sender_saved: bool,
    pub status: MessageStatus,
    pub kind: LastMessageKind,
    /// Uma linha, sem emoji de mídia na frente; `None` sem texto.
    pub text: Option<String>,
    pub duration_secs: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    pub jid: Jid,
    pub name: Option<String>,
    pub push_name: Option<String>,
    pub display_name: String,
    pub avatar_url: Option<String>,
}

/// Destinatário de uma mensagem nossa em "Dados da mensagem", com os horários (Unix
/// segundos) de cada etapa que já chegou.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipient {
    pub jid: Jid,
    pub name: String,
    /// `false` = nome de perfil (o WhatsApp mostra "~Nome" e o número ao lado).
    pub saved: bool,
    pub avatar_url: Option<String>,
    pub delivered_at: Option<i64>,
    pub read_at: Option<i64>,
    pub played_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageInfo {
    pub group: bool,
    /// Quem já mandou recibo, do mais recente para o mais antigo.
    pub recipients: Vec<Recipient>,
    /// Quantos deveriam receber (membros do grupo sem a conta; 1 na conversa direta), para
    /// os "N restantes"; `None` quando o grupo não pôde ser consultado.
    pub expected: Option<u32>,
}

/// Grupo e os nomes dos participantes (agenda › perfil › número), para a legenda da lista de
/// "Encaminhar mensagem para".
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupMembers {
    pub chat: Jid,
    pub names: Vec<String>,
}

/// Participante de grupo para a lista de menções.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Participant {
    pub jid: Jid,
    /// Nome dos contatos (se salvo), senão o de perfil, senão o número.
    pub name: String,
    /// Nome de perfil, quando difere de `name` (a busca também casa com ele).
    pub push_name: Option<String>,
    /// `name` veio dos contatos salvos.
    pub saved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MessageStatus {
    Failed,
    Pending,
    Sent,
    Delivered,
    Read,
    Played,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaKind {
    Image,
    Video,
    Gif,
    Audio,
    Voice,
    Document,
    Sticker,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub kind: MediaKind,
    pub mime: String,
    pub file_name: Option<String>,
    pub size: Option<u64>,
    pub caption: Option<String>,
    pub duration_secs: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// `data:image/jpeg;base64,...`.
    pub thumbnail: Option<String>,
    pub local_path: Option<String>,
    pub local_url: Option<String>,
    pub waveform: Option<Vec<u8>>,
    /// Figurinha com som (o arquivo vem por `sticker_audio`).
    pub has_audio: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MessageContent {
    Text {
        text: String,
    },
    Media {
        media: Media,
    },
    Location {
        latitude: f64,
        longitude: f64,
        name: Option<String>,
    },
    ContactCard {
        display_name: String,
        vcard: String,
    },
    Revoked,
    System {
        text: String,
    },
    Unsupported {
        what: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quoted {
    pub id: String,
    pub sender: Jid,
    pub sender_name: String,
    pub preview: String,
    /// Conversa de origem quando a citada é de outra (resposta em particular a uma mensagem
    /// de grupo, resposta a status); ausente quando é da própria conversa.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat: Option<Jid>,
    /// Nome dessa conversa ("Família", "Status"), para "Nome · Família" na citação.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reaction {
    pub sender: Jid,
    pub sender_name: String,
    pub emoji: String,
    pub ts: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub key: MessageKey,
    pub sender: Jid,
    pub sender_name: String,
    pub timestamp: i64,
    pub content: MessageContent,
    pub status: MessageStatus,
    pub quoted: Option<Quoted>,
    pub reactions: Vec<Reaction>,
    pub edited: bool,
    /// Favoritada (estrela).
    pub starred: bool,
    pub forwarded: Forwarded,
    /// Cartão do link (texto com prévia), como o WhatsApp mostra.
    pub link_preview: Option<LinkPreview>,
    /// Menções do texto (`@nome` entre U+2068/U+2069), na ordem: clicar abre a conversa com `jid`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<Mention>,
}

/// Mensagem fixada no topo da conversa e até quando (segundos Unix).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinnedMessage {
    pub message: Message,
    pub expires_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mention {
    pub name: String,
    pub jid: Jid,
}

/// Prévia de link: `large` = imagem grande em cima (a `image_url` chega quando o download
/// termina; até lá a `thumbnail` embutida ocupa o lugar); senão, miniatura à esquerda.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkPreview {
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    /// Domínio do rodapé ("go.promozone.ai").
    pub domain: String,
    /// Miniatura embutida, como data URL.
    pub thumbnail: Option<String>,
    pub image_url: Option<String>,
    pub large: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ConnectionState {
    Starting,
    WaitingForQr { code: String, expires_in_secs: u64 },
    PairingCode { code: String, expires_in_secs: u64 },
    Connecting,
    Syncing,
    Online,
    Offline { reason: String },
    LoggedOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChatActivity {
    Idle,
    Typing,
    Recording,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub jid: Jid,
    pub push_name: Option<String>,
}

/// Payload do evento `wa://event`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BackendEvent {
    Connection {
        state: ConnectionState,
    },
    ChatsChanged,
    MessagesChanged {
        chat: Jid,
    },
    ContactsChanged,
    Activity {
        chat: Jid,
        participant: Jid,
        activity: ChatActivity,
    },
    Presence {
        jid: Jid,
        online: bool,
        last_seen: Option<i64>,
    },
    MediaDownloaded {
        key: MessageKey,
        local_path: String,
        local_url: String,
    },
    MediaFailed {
        key: MessageKey,
        message: String,
    },
    Account {
        account: Account,
    },
    /// Histórico de ligações mudou: a interface relê `list_calls`.
    CallsChanged,
    /// Status novos, vistos, apagados ou expirados: a interface relê `list_statuses`.
    StatusChanged,
    /// Ligação recebida ou em andamento mudou de estado.
    Call {
        call: crate::calls::ActiveCall,
    },
    Error {
        context: String,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackState {
    pub path: Option<String>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub playing: bool,
    pub speed: f32,
    /// Tocou até o fim sozinho (a posição volta a zero): a interface puxa o próximo áudio.
    pub ended: bool,
}

/// Payload do evento `audio://state`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AudioEvent {
    Playback { state: PlaybackState },
    Recording { level: f32, elapsed_ms: u64 },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceNote {
    pub path: String,
    pub duration_secs: u32,
    pub waveform: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowEffect {
    #[default]
    Mica,
    Acrylic,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChatBackgroundKind {
    #[default]
    Default,
    Solid,
    Gradient,
    Image,
}

/// Fundo da área de mensagens (`DEFAULT_CHAT_BACKGROUND` do `types.ts` no `Default`).
///
/// Os números são `f64` porque chegam de controles deslizantes do JS (podem vir fracionados);
/// os limites são conferidos em `settings::validate`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatBackground {
    pub kind: ChatBackgroundKind,
    /// `#rrggbb`.
    pub color: Option<String>,
    pub color2: Option<String>,
    /// Graus, 0–360.
    pub angle: f64,
    /// Arquivo em `data_dir/backgrounds` (importado por `import_background`).
    pub image_path: Option<String>,
    /// Preenchida só na leitura (`get_settings`); nunca é gravada no `settings.json`.
    pub image_url: Option<String>,
    pub doodles: bool,
    /// 0–80.
    pub dim: f64,
    /// 0–20 px.
    pub blur: f64,
}

impl Default for ChatBackground {
    fn default() -> Self {
        Self {
            kind: ChatBackgroundKind::Default,
            color: None,
            color2: None,
            angle: 160.0,
            image_path: None,
            image_url: None,
            doodles: true,
            dim: 0.0,
            blur: 0.0,
        }
    }
}

/// Ícone do programa: variantes embutidas ou `custom` (`Settings::custom_icon_path`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppIconId {
    /// O Emblema Z do EmberZap. Aceita "emblem", o id de quando ele era uma variante à parte.
    #[default]
    #[serde(alias = "emblem")]
    Default,
    /// O balão verde com raio, que era o padrão antes do EmberZap.
    Classic,
    Graphite,
    Light,
    Ocean,
    Sunset,
    Mono,
    Custom,
}

impl AppIconId {
    /// O mesmo texto do JSON; também é o nome do arquivo em `icons/variants/<id>.png`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Classic => "classic",
            Self::Graphite => "graphite",
            Self::Light => "light",
            Self::Ocean => "ocean",
            Self::Sunset => "sunset",
            Self::Mono => "mono",
            Self::Custom => "custom",
        }
    }
}

/// Configurações em `data_dir/settings.json`. Campos ausentes no arquivo (versão antiga)
/// ficam com o padrão, que é o `DEFAULT_SETTINGS` do `types.ts`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: ThemeMode,
    /// Tema de cores da interface (`ui/src/stores/palettes.ts`); `None` = "Padrão". O backend
    /// só guarda: id desconhecido vira o padrão na interface.
    pub palette: Option<String>,
    pub effect: WindowEffect,
    pub notifications: bool,
    pub notification_preview: bool,
    pub close_to_tray: bool,
    pub start_minimized: bool,
    pub enter_to_send: bool,
    pub chat_background_dark: ChatBackground,
    pub chat_background_light: ChatBackground,
    /// Por conversa; `BTreeMap` para o `settings.json` sair sempre na mesma ordem.
    pub chat_background_overrides: BTreeMap<Jid, ChatBackground>,
    pub app_icon: AppIconId,
    /// `data_dir/icon/custom.png` (gerado por `import_app_icon`).
    pub custom_icon_path: Option<String>,
    /// Conversas do filtro "Favoritas", na ordem em que foram marcadas.
    pub favorite_chats: Vec<Jid>,
    /// Ligações › Favoritos (a interface grava; o backend só guarda).
    pub favorite_call_contacts: Vec<Jid>,
    /// Entrada em `HKCU\...\Run` (aplicada por `set_settings`).
    pub launch_at_startup: bool,
    pub message_sound: bool,
    pub group_notifications: bool,
    pub group_sound: bool,
    pub reaction_notifications: bool,
    /// Aviso na conversa quando o código de segurança de um contato muda.
    pub security_notifications: bool,
    /// `AudioDevice.id`; `None` = padrão do Windows.
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    /// Armazenamento › baixar mídia automaticamente (chave geral).
    pub auto_download_enabled: bool,
    /// Regras padrão por tipo de mídia.
    pub auto_download: AutoDownloadRules,
    /// Regras de uma conversa; vencem as padrão (inclusive com a chave geral desligada).
    pub auto_download_overrides: BTreeMap<Jid, AutoDownloadRules>,
    /// Armazenamento › por quanto tempo a mídia de canais e comunidades fica no disco depois
    /// de baixada, em minutos; 0 = sem prazo.
    pub community_media_ttl_minutes: u32,
    /// Fonte de emoji escolhida pelo usuário, copiada para `data_dir/fonts` por
    /// `import_emoji_font`; `None` = a embutida (Noto Color Emoji).
    pub custom_emoji_font_path: Option<String>,
    /// URL do protocolo de assets para `custom_emoji_font_path`; refeita em `get_settings`,
    /// nunca gravada.
    pub custom_emoji_font_url: Option<String>,
}

/// Seis horas: dá tempo de ver no mesmo dia.
pub const DEFAULT_COMMUNITY_MEDIA_TTL_MINUTES: u32 = 6 * 60;
/// Uma semana.
pub const MAX_COMMUNITY_MEDIA_TTL_MINUTES: u32 = 7 * 24 * 60;

/// Uso de uma pasta de `media\` (Configurações › Armazenamento).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFolderUsage {
    /// `stickers`, `chats`, `groups`, `community`, `status`, `status-saved`, `links`, `other`.
    pub folder: String,
    pub files: usize,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStorage {
    pub path: String,
    pub folders: Vec<MediaFolderUsage>,
}

/// Resultado de "Organizar e limpar agora".
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TidyResult {
    pub moved: usize,
    pub deduplicated: usize,
    pub files_removed: usize,
    pub bytes_removed: u64,
    pub statuses_removed: usize,
}

/// Quais tipos baixar sozinhos, e até que tamanho (`DEFAULT_AUTO_DOWNLOAD` no `Default`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoDownloadRules {
    pub image: bool,
    pub audio: bool,
    pub voice: bool,
    pub video: bool,
    pub gif: bool,
    pub document: bool,
    pub sticker: bool,
    /// Limite por arquivo em MB; 0 = sem limite (0–2048, conferido em `settings::validate`).
    pub max_size_mb: u32,
}

impl Default for AutoDownloadRules {
    fn default() -> Self {
        Self {
            image: true,
            audio: true,
            voice: true,
            video: false,
            gif: true,
            document: false,
            sticker: true,
            max_size_mb: 16,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            palette: None,
            effect: WindowEffect::Mica,
            notifications: true,
            notification_preview: true,
            close_to_tray: true,
            start_minimized: false,
            enter_to_send: true,
            chat_background_dark: ChatBackground::default(),
            chat_background_light: ChatBackground::default(),
            chat_background_overrides: BTreeMap::new(),
            app_icon: AppIconId::Default,
            custom_icon_path: None,
            favorite_chats: Vec::new(),
            favorite_call_contacts: Vec::new(),
            launch_at_startup: false,
            message_sound: true,
            group_notifications: true,
            group_sound: true,
            reaction_notifications: true,
            security_notifications: false,
            input_device: None,
            output_device: None,
            auto_download_enabled: true,
            auto_download: AutoDownloadRules::default(),
            auto_download_overrides: BTreeMap::new(),
            community_media_ttl_minutes: DEFAULT_COMMUNITY_MEDIA_TTL_MINUTES,
            custom_emoji_font_path: None,
            custom_emoji_font_url: None,
        }
    }
}

impl Settings {
    /// Todos os fundos: os dois padrões e os de cada conversa.
    pub fn backgrounds(&self) -> impl Iterator<Item = &ChatBackground> {
        [&self.chat_background_dark, &self.chat_background_light]
            .into_iter()
            .chain(self.chat_background_overrides.values())
    }

    pub fn backgrounds_mut(&mut self) -> impl Iterator<Item = &mut ChatBackground> {
        [
            &mut self.chat_background_dark,
            &mut self.chat_background_light,
        ]
        .into_iter()
        .chain(self.chat_background_overrides.values_mut())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrivacyValue {
    All,
    Contacts,
    ContactBlacklist,
    None,
    MatchLastSeen,
}

/// Chave de `set_privacy` (os campos de `PrivacySettings` menos o prazo padrão).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrivacyKey {
    LastSeen,
    Online,
    ProfilePhoto,
    About,
    Groups,
    ReadReceipts,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacySettings {
    pub last_seen: PrivacyValue,
    pub online: PrivacyValue,
    pub profile_photo: PrivacyValue,
    pub about: PrivacyValue,
    pub groups: PrivacyValue,
    pub read_receipts: PrivacyValue,
    pub default_disappearing_secs: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub jid: Jid,
    pub push_name: Option<String>,
    pub about: Option<String>,
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevices {
    pub inputs: Vec<AudioDevice>,
    pub outputs: Vec<AudioDevice>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaTab {
    Media,
    Documents,
    Links,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GallerySort {
    #[default]
    Newest,
    Oldest,
    Largest,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryQuery {
    pub tab: MediaTab,
    pub chat: Option<Jid>,
    pub search: Option<String>,
    #[serde(default)]
    pub sort: GallerySort,
    pub cursor: Option<MessageKey>,
    pub limit: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryItem {
    pub key: MessageKey,
    pub chat_name: String,
    pub sender_name: String,
    pub timestamp: i64,
    pub media: Option<Media>,
    /// Aba "links": primeira URL da mensagem.
    pub url: Option<String>,
    /// Texto da mensagem (links) ou legenda (mídia).
    pub text: Option<String>,
}

/// Resposta de `import_background` / `import_app_icon`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedFile {
    pub path: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchInfo {
    pub version: String,
    pub demo: bool,
    pub effect: WindowEffect,
}

/// Payload de `app://open-chat`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenChat {
    pub jid: Jid,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn key() -> MessageKey {
        MessageKey {
            chat: "5511@s.whatsapp.net".into(),
            id: "ID1".into(),
            from_me: true,
        }
    }

    fn media() -> Media {
        Media {
            kind: MediaKind::Voice,
            mime: "audio/ogg; codecs=opus".into(),
            file_name: None,
            size: Some(10),
            caption: None,
            duration_secs: Some(3),
            width: None,
            height: None,
            thumbnail: None,
            local_path: Some("C:\\a.ogg".into()),
            local_url: Some("http://asset.localhost/C%3A%5Ca.ogg".into()),
            waveform: Some(vec![1, 2]),
            has_audio: false,
        }
    }

    fn check(value: impl Serialize, expected: Value) {
        assert_eq!(serde_json::to_value(value).expect("serializa"), expected);
    }

    /// Snapshot escrito à mão a partir do `ui/src/lib/types.ts`: confere nomes de campos,
    /// tags e valores dos enums.
    #[test]
    fn dtos_match_types_ts() {
        check(
            key(),
            json!({ "chat": "5511@s.whatsapp.net", "id": "ID1", "fromMe": true }),
        );
        check(
            Chat {
                jid: "g@g.us".into(),
                kind: ChatKind::Group,
                display_name: "Grupo".into(),
                last_ts: 5,
                last_preview: None,
                unread: 2,
                archived: false,
                pinned: true,
                muted_until: Some(MAX_SAFE_INTEGER),
                avatar_url: None,
                last_message: Some(LastMessage {
                    from_me: false,
                    sender_name: "Ana".into(),
                    sender_saved: false,
                    status: MessageStatus::Delivered,
                    kind: LastMessageKind::Voice,
                    text: None,
                    duration_secs: Some(12),
                }),
                disappearing_secs: Some(86_400),
                lists: vec!["2".into()],
            },
            json!({
                "jid": "g@g.us", "kind": "group", "displayName": "Grupo", "lastTs": 5,
                "lastPreview": null, "unread": 2, "archived": false, "pinned": true,
                "mutedUntil": 9_007_199_254_740_991_i64, "avatarUrl": null,
                "lastMessage": {
                    "fromMe": false, "senderName": "Ana", "senderSaved": false,
                    "status": "delivered", "kind": "voice", "text": null, "durationSecs": 12
                },
                "disappearingSecs": 86_400, "lists": ["2"]
            }),
        );
        check(
            ChatList {
                id: "2".into(),
                name: "Trabalho".into(),
                color: Some("#64c4ff".into()),
                chat_count: 3,
            },
            json!({ "id": "2", "name": "Trabalho", "color": "#64c4ff", "chatCount": 3 }),
        );
        for (format, text) in [
            (ExportFormat::Txt, "txt"),
            (ExportFormat::Html, "html"),
            (ExportFormat::Json, "json"),
        ] {
            let parsed: ExportFormat = serde_json::from_value(json!(text)).expect("lê");
            assert_eq!(parsed, format);
        }
        for (forwarded, text) in [
            (Forwarded::No, "no"),
            (Forwarded::Once, "once"),
            (Forwarded::Many, "many"),
        ] {
            check(forwarded, json!(text));
        }
        for (kind, text) in [
            (LastMessageKind::Text, "text"),
            (LastMessageKind::Image, "image"),
            (LastMessageKind::Gif, "gif"),
            (LastMessageKind::Document, "document"),
            (LastMessageKind::Sticker, "sticker"),
            (LastMessageKind::Revoked, "revoked"),
            (LastMessageKind::System, "system"),
            (LastMessageKind::Location, "location"),
            (LastMessageKind::ContactCard, "contactCard"),
            (LastMessageKind::Unsupported, "unsupported"),
        ] {
            check(kind, json!(text));
        }
        for (value, text) in [
            (PrivacyValue::All, "all"),
            (PrivacyValue::Contacts, "contacts"),
            (PrivacyValue::ContactBlacklist, "contactBlacklist"),
            (PrivacyValue::None, "none"),
            (PrivacyValue::MatchLastSeen, "matchLastSeen"),
        ] {
            check(value, json!(text));
        }
        for (key, text) in [
            (PrivacyKey::LastSeen, "lastSeen"),
            (PrivacyKey::Online, "online"),
            (PrivacyKey::ProfilePhoto, "profilePhoto"),
            (PrivacyKey::About, "about"),
            (PrivacyKey::Groups, "groups"),
            (PrivacyKey::ReadReceipts, "readReceipts"),
        ] {
            let parsed: PrivacyKey = serde_json::from_value(json!(text)).expect("lê");
            assert_eq!(parsed, key);
        }
        check(
            PrivacySettings {
                last_seen: PrivacyValue::Contacts,
                online: PrivacyValue::MatchLastSeen,
                profile_photo: PrivacyValue::All,
                about: PrivacyValue::None,
                groups: PrivacyValue::ContactBlacklist,
                read_receipts: PrivacyValue::All,
                default_disappearing_secs: None,
            },
            json!({
                "lastSeen": "contacts", "online": "matchLastSeen", "profilePhoto": "all",
                "about": "none", "groups": "contactBlacklist", "readReceipts": "all",
                "defaultDisappearingSecs": null
            }),
        );
        check(
            Profile {
                jid: "me".into(),
                push_name: Some("Eu".into()),
                about: None,
                avatar_url: None,
            },
            json!({ "jid": "me", "pushName": "Eu", "about": null, "avatarUrl": null }),
        );
        check(
            AudioDevices {
                inputs: vec![AudioDevice {
                    id: "wasapi:x".into(),
                    name: "Microfone".into(),
                    is_default: true,
                }],
                outputs: Vec::new(),
            },
            json!({
                "inputs": [{ "id": "wasapi:x", "name": "Microfone", "isDefault": true }],
                "outputs": []
            }),
        );
        let query: GalleryQuery = serde_json::from_value(json!({
            "tab": "documents", "chat": null, "search": "pdf", "sort": "largest",
            "cursor": { "chat": "c", "id": "i", "fromMe": true }, "limit": 30
        }))
        .expect("lê");
        assert_eq!(query.tab, MediaTab::Documents);
        assert_eq!(query.sort, GallerySort::Largest);
        assert_eq!(query.cursor.map(|k| k.id), Some("i".to_owned()));
        let links: GalleryQuery = serde_json::from_value(json!({
            "tab": "links", "chat": "c", "search": null, "sort": "oldest", "cursor": null,
            "limit": 1
        }))
        .expect("lê");
        assert_eq!(
            (links.tab, links.sort),
            (MediaTab::Links, GallerySort::Oldest)
        );
        assert_eq!(
            serde_json::from_value::<MediaTab>(json!("media")).expect("lê"),
            MediaTab::Media
        );
        check(
            GalleryItem {
                key: key(),
                chat_name: "Ana".into(),
                sender_name: "Você".into(),
                timestamp: 3,
                media: None,
                url: Some("https://x.com".into()),
                text: Some("veja https://x.com".into()),
            },
            json!({
                "key": serde_json::to_value(key()).unwrap(), "chatName": "Ana",
                "senderName": "Você", "timestamp": 3, "media": null,
                "url": "https://x.com", "text": "veja https://x.com"
            }),
        );
        check(
            Contact {
                jid: "c".into(),
                name: Some("N".into()),
                push_name: None,
                display_name: "N".into(),
                avatar_url: Some("u".into()),
            },
            json!({ "jid": "c", "name": "N", "pushName": null, "displayName": "N", "avatarUrl": "u" }),
        );
        for (kind, text) in [
            (ChatKind::Direct, "direct"),
            (ChatKind::Newsletter, "newsletter"),
            (ChatKind::Broadcast, "broadcast"),
        ] {
            check(kind, json!(text));
        }
        for (status, text) in [
            (MessageStatus::Failed, "failed"),
            (MessageStatus::Pending, "pending"),
            (MessageStatus::Sent, "sent"),
            (MessageStatus::Delivered, "delivered"),
            (MessageStatus::Read, "read"),
            (MessageStatus::Played, "played"),
        ] {
            check(status, json!(text));
        }
        for (kind, text) in [
            (MediaKind::Image, "image"),
            (MediaKind::Video, "video"),
            (MediaKind::Gif, "gif"),
            (MediaKind::Audio, "audio"),
            (MediaKind::Voice, "voice"),
            (MediaKind::Document, "document"),
            (MediaKind::Sticker, "sticker"),
        ] {
            check(kind, json!(text));
        }
        check(
            media(),
            json!({
                "kind": "voice", "mime": "audio/ogg; codecs=opus", "fileName": null, "size": 10,
                "caption": null, "durationSecs": 3, "width": null, "height": null,
                "thumbnail": null, "localPath": "C:\\a.ogg",
                "localUrl": "http://asset.localhost/C%3A%5Ca.ogg", "waveform": [1, 2], "hasAudio": false
            }),
        );

        check(
            MessageContent::Text { text: "oi".into() },
            json!({ "type": "text", "text": "oi" }),
        );
        check(
            MessageContent::Media { media: media() },
            json!({ "type": "media", "media": serde_json::to_value(media()).unwrap() }),
        );
        check(
            MessageContent::Location {
                latitude: 1.5,
                longitude: -2.0,
                name: None,
            },
            json!({ "type": "location", "latitude": 1.5, "longitude": -2.0, "name": null }),
        );
        check(
            MessageContent::ContactCard {
                display_name: "Paulo".into(),
                vcard: "V".into(),
            },
            json!({ "type": "contactCard", "displayName": "Paulo", "vcard": "V" }),
        );
        check(MessageContent::Revoked, json!({ "type": "revoked" }));
        check(
            MessageContent::System { text: "s".into() },
            json!({ "type": "system", "text": "s" }),
        );
        check(
            MessageContent::Unsupported { what: "w".into() },
            json!({ "type": "unsupported", "what": "w" }),
        );

        check(
            Message {
                key: key(),
                sender: "me".into(),
                sender_name: "Você".into(),
                timestamp: 7,
                content: MessageContent::Revoked,
                status: MessageStatus::Read,
                quoted: Some(Quoted {
                    id: "Q".into(),
                    sender: "s".into(),
                    sender_name: "S".into(),
                    preview: "p".into(),
                    chat: None,
                    chat_name: None,
                }),
                reactions: vec![Reaction {
                    sender: "r".into(),
                    sender_name: "R".into(),
                    emoji: "👍".into(),
                    ts: 9,
                }],
                edited: true,
                starred: true,
                forwarded: Forwarded::Once,
                link_preview: Some(LinkPreview {
                    url: "https://a.io/x".into(),
                    title: Some("T".into()),
                    description: None,
                    domain: "a.io".into(),
                    thumbnail: None,
                    image_url: Some("http://asset.localhost/l.jpg".into()),
                    large: true,
                }),
                mentions: vec![],
            },
            json!({
                "key": serde_json::to_value(key()).unwrap(),
                "sender": "me", "senderName": "Você", "timestamp": 7,
                "content": { "type": "revoked" }, "status": "read",
                "quoted": { "id": "Q", "sender": "s", "senderName": "S", "preview": "p" },
                "reactions": [{ "sender": "r", "senderName": "R", "emoji": "👍", "ts": 9 }],
                "edited": true, "starred": true, "forwarded": "once",
                "linkPreview": {
                    "url": "https://a.io/x", "title": "T", "description": null, "domain": "a.io",
                    "thumbnail": null, "imageUrl": "http://asset.localhost/l.jpg", "large": true
                }
            }),
        );

        check(ConnectionState::Starting, json!({ "state": "starting" }));
        check(
            ConnectionState::WaitingForQr {
                code: "q".into(),
                expires_in_secs: 60,
            },
            json!({ "state": "waitingForQr", "code": "q", "expiresInSecs": 60 }),
        );
        check(
            ConnectionState::PairingCode {
                code: "ABCD1234".into(),
                expires_in_secs: 60,
            },
            json!({ "state": "pairingCode", "code": "ABCD1234", "expiresInSecs": 60 }),
        );
        check(
            ConnectionState::Connecting,
            json!({ "state": "connecting" }),
        );
        check(ConnectionState::Syncing, json!({ "state": "syncing" }));
        check(ConnectionState::Online, json!({ "state": "online" }));
        check(
            ConnectionState::Offline { reason: "r".into() },
            json!({ "state": "offline", "reason": "r" }),
        );
        check(ConnectionState::LoggedOut, json!({ "state": "loggedOut" }));

        let account = Account {
            jid: "me@s.whatsapp.net".into(),
            push_name: Some("Eu".into()),
        };
        check(
            account.clone(),
            json!({ "jid": "me@s.whatsapp.net", "pushName": "Eu" }),
        );

        check(
            BackendEvent::Connection {
                state: ConnectionState::Online,
            },
            json!({ "type": "connection", "state": { "state": "online" } }),
        );
        check(
            BackendEvent::ChatsChanged,
            json!({ "type": "chatsChanged" }),
        );
        check(
            BackendEvent::MessagesChanged { chat: "c".into() },
            json!({ "type": "messagesChanged", "chat": "c" }),
        );
        check(
            BackendEvent::ContactsChanged,
            json!({ "type": "contactsChanged" }),
        );
        check(
            BackendEvent::Activity {
                chat: "c".into(),
                participant: "p".into(),
                activity: ChatActivity::Typing,
            },
            json!({ "type": "activity", "chat": "c", "participant": "p", "activity": "typing" }),
        );
        check(ChatActivity::Idle, json!("idle"));
        check(ChatActivity::Recording, json!("recording"));
        check(
            BackendEvent::Presence {
                jid: "j".into(),
                online: false,
                last_seen: Some(3),
            },
            json!({ "type": "presence", "jid": "j", "online": false, "lastSeen": 3 }),
        );
        check(
            BackendEvent::MediaDownloaded {
                key: key(),
                local_path: "p".into(),
                local_url: "u".into(),
            },
            json!({
                "type": "mediaDownloaded", "key": serde_json::to_value(key()).unwrap(),
                "localPath": "p", "localUrl": "u"
            }),
        );
        check(
            BackendEvent::MediaFailed {
                key: key(),
                message: "m".into(),
            },
            json!({ "type": "mediaFailed", "key": serde_json::to_value(key()).unwrap(), "message": "m" }),
        );
        check(
            BackendEvent::Account {
                account: account.clone(),
            },
            json!({ "type": "account", "account": { "jid": "me@s.whatsapp.net", "pushName": "Eu" } }),
        );
        check(
            BackendEvent::Error {
                context: "c".into(),
                message: "m".into(),
            },
            json!({ "type": "error", "context": "c", "message": "m" }),
        );

        let playback = PlaybackState {
            path: None,
            position_ms: 1,
            duration_ms: 2,
            playing: true,
            speed: 1.5,
            ended: false,
        };
        check(
            playback.clone(),
            json!({ "path": null, "positionMs": 1, "durationMs": 2, "playing": true, "speed": 1.5, "ended": false }),
        );
        check(
            AudioEvent::Playback { state: playback },
            json!({ "type": "playback", "state": { "path": null, "positionMs": 1, "durationMs": 2, "playing": true, "speed": 1.5, "ended": false } }),
        );
        check(
            AudioEvent::Recording {
                level: 0.5,
                elapsed_ms: 1200,
            },
            json!({ "type": "recording", "level": 0.5, "elapsedMs": 1200 }),
        );
        check(
            VoiceNote {
                path: "p".into(),
                duration_secs: 4,
                waveform: vec![0, 100],
            },
            json!({ "path": "p", "durationSecs": 4, "waveform": [0, 100] }),
        );
        check(
            LaunchInfo {
                version: "0.1.0".into(),
                demo: true,
                effect: WindowEffect::None,
            },
            json!({ "version": "0.1.0", "demo": true, "effect": "none" }),
        );
        check(OpenChat { jid: "j".into() }, json!({ "jid": "j" }));
        check(ThemeMode::Light, json!("light"));
        check(WindowEffect::Acrylic, json!("acrylic"));
    }

    /// `DEFAULT_SETTINGS` do `types.ts`, e leitura do que a interface manda.
    #[test]
    fn settings_defaults_and_roundtrip() {
        let default_background = json!({
            "kind": "default", "color": null, "color2": null, "angle": 160.0,
            "imagePath": null, "imageUrl": null, "doodles": true, "dim": 0.0, "blur": 0.0
        });
        check(ChatBackground::default(), default_background.clone());
        check(
            Settings::default(),
            json!({
                "theme": "system", "palette": null, "effect": "mica", "notifications": true,
                "notificationPreview": true, "closeToTray": true, "startMinimized": false,
                "enterToSend": true,
                "chatBackgroundDark": default_background.clone(),
                "chatBackgroundLight": default_background,
                "chatBackgroundOverrides": {},
                "appIcon": "default", "customIconPath": null,
                "favoriteChats": [], "favoriteCallContacts": [],
                "launchAtStartup": false, "messageSound": true,
                "groupNotifications": true, "groupSound": true, "reactionNotifications": true,
                "securityNotifications": false, "inputDevice": null, "outputDevice": null,
                "autoDownloadEnabled": true,
                "autoDownload": {
                    "image": true, "audio": true, "voice": true, "video": false, "gif": true,
                    "document": false, "sticker": true, "maxSizeMb": 16
                },
                "autoDownloadOverrides": {},
                "communityMediaTtlMinutes": 360,
                "customEmojiFontPath": null,
                "customEmojiFontUrl": null
            }),
        );
        // Override da interface com campo faltando: completa com o padrão.
        let parsed: Settings = serde_json::from_value(json!({
            "autoDownloadEnabled": false,
            "autoDownloadOverrides": { "5511@s.whatsapp.net": { "video": true, "maxSizeMb": 0 } }
        }))
        .expect("lê");
        assert!(!parsed.auto_download_enabled);
        let rules = parsed.auto_download_overrides["5511@s.whatsapp.net"];
        assert!(rules.video && rules.image && !rules.document);
        assert_eq!(rules.max_size_mb, 0);
        for (kind, text) in [
            (ChatBackgroundKind::Default, "default"),
            (ChatBackgroundKind::Solid, "solid"),
            (ChatBackgroundKind::Gradient, "gradient"),
            (ChatBackgroundKind::Image, "image"),
        ] {
            check(kind, json!(text));
        }
        for id in [
            AppIconId::Default,
            AppIconId::Classic,
            AppIconId::Graphite,
            AppIconId::Light,
            AppIconId::Ocean,
            AppIconId::Sunset,
            AppIconId::Mono,
            AppIconId::Custom,
        ] {
            check(id, json!(id.as_str()));
        }
        // Configuração gravada quando o emblema era a variante "emblem".
        assert_eq!(
            serde_json::from_value::<AppIconId>(json!("emblem")).unwrap(),
            AppIconId::Default
        );
        check(
            ImportedFile {
                path: "p".into(),
                url: "u".into(),
            },
            json!({ "path": "p", "url": "u" }),
        );
        // O que a interface manda: números inteiros do JS, override por conversa.
        let parsed: Settings = serde_json::from_value(json!({
            "chatBackgroundDark": {
                "kind": "gradient", "color": "#112233", "color2": "#445566", "angle": 90,
                "imagePath": null, "imageUrl": null, "doodles": false, "dim": 30, "blur": 2.5
            },
            "chatBackgroundOverrides": {
                "5511@s.whatsapp.net": { "kind": "image", "imagePath": "C:\\b\\x.jpg" }
            },
            "appIcon": "ocean"
        }))
        .expect("lê");
        assert_eq!(
            parsed.chat_background_dark.kind,
            ChatBackgroundKind::Gradient
        );
        assert_eq!(
            parsed.chat_background_dark.color2.as_deref(),
            Some("#445566")
        );
        assert!((parsed.chat_background_dark.blur - 2.5).abs() < f64::EPSILON);
        let custom = &parsed.chat_background_overrides["5511@s.whatsapp.net"];
        assert_eq!(custom.kind, ChatBackgroundKind::Image);
        assert!(
            custom.doodles,
            "campo ausente no override fica com o padrão"
        );
        assert_eq!(parsed.app_icon, AppIconId::Ocean);
        assert_eq!(parsed.backgrounds().count(), 3);
        let parsed: Settings = serde_json::from_value(json!({
            "theme": "dark", "effect": "none", "notifications": false,
            "notificationPreview": false, "closeToTray": false, "startMinimized": true,
            "enterToSend": false
        }))
        .expect("lê");
        assert_eq!(parsed.theme, ThemeMode::Dark);
        assert_eq!(parsed.effect, WindowEffect::None);
        assert!(!parsed.notifications && !parsed.close_to_tray && parsed.start_minimized);
        // Arquivo antigo, sem alguns campos: completa com o padrão.
        let partial: Settings = serde_json::from_value(json!({ "theme": "light" })).expect("lê");
        assert_eq!(
            partial,
            Settings {
                theme: ThemeMode::Light,
                ..Settings::default()
            }
        );
        // `settings.json` da versão anterior (sem fundo nem ícone), exatamente como era gravado.
        let old: Settings = serde_json::from_str(
            r#"{
  "theme": "dark",
  "effect": "acrylic",
  "notifications": true,
  "notificationPreview": false,
  "closeToTray": true,
  "startMinimized": false,
  "enterToSend": true
}"#,
        )
        .expect("lê o arquivo antigo");
        assert_eq!(
            old,
            Settings {
                theme: ThemeMode::Dark,
                effect: WindowEffect::Acrylic,
                notification_preview: false,
                ..Settings::default()
            }
        );
        let key: MessageKey =
            serde_json::from_value(json!({ "chat": "c", "id": "i", "fromMe": false })).unwrap();
        assert!(!key.from_me);
        let kind: MediaKind = serde_json::from_value(json!("document")).unwrap();
        assert_eq!(kind, MediaKind::Document);
    }
}
