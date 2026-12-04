//! Tipos de domínio compartilhados entre backend, armazenamento e interface.

use std::path::PathBuf;

/// JID em forma de texto, sem sufixo de dispositivo
/// (`5511999999999@s.whatsapp.net`, `1203...@g.us`, `...@lid`, `...@newsletter`).
pub type Jid = String;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MessageKey {
    pub chat: Jid,
    pub id: String,
    pub from_me: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChatKind {
    Direct,
    Group,
    Newsletter,
    Broadcast,
}

impl ChatKind {
    pub fn from_jid(jid: &str) -> Self {
        match jid.rsplit_once('@').map(|(_, server)| server) {
            Some("g.us") => Self::Group,
            Some("newsletter") => Self::Newsletter,
            Some("broadcast") => Self::Broadcast,
            _ => Self::Direct,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chat {
    pub jid: Jid,
    pub kind: ChatKind,
    /// Assunto do grupo ou nome salvo; `None` quando só o número é conhecido.
    pub name: Option<String>,
    /// Unix em segundos da última mensagem; 0 se o chat ainda não tem mensagens.
    pub last_ts: i64,
    /// Resumo em uma linha da última mensagem, mantido pelo armazenamento.
    pub last_preview: Option<String>,
    pub unread: u32,
    pub archived: bool,
    pub pinned: bool,
    /// Unix em segundos; `Some(i64::MAX)` significa silenciado para sempre.
    pub muted_until: Option<i64>,
}

/// Alteração parcial de um chat: campos `None` ficam como estão.
#[derive(Clone, Debug, Default)]
pub struct ChatPatch {
    pub name: Option<String>,
    pub unread: Option<u32>,
    pub archived: Option<bool>,
    pub pinned: Option<bool>,
    pub muted_until: Option<Option<i64>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    pub jid: Jid,
    /// Nome salvo na agenda do telefone.
    pub name: Option<String>,
    /// Nome que a própria pessoa definiu no perfil.
    pub push_name: Option<String>,
    pub avatar_path: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MessageStatus {
    Failed,
    Pending,
    Sent,
    Delivered,
    Read,
    Played,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaKind {
    Image,
    Video,
    Gif,
    Audio,
    Voice,
    Document,
    Sticker,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub kind: MediaKind,
    pub mime: String,
    pub file_name: Option<String>,
    pub size: Option<u64>,
    pub caption: Option<String>,
    pub duration_secs: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Miniatura JPEG embutida na mensagem.
    pub thumbnail: Option<Vec<u8>>,
    /// Preenchido depois que o arquivo foi baixado (ou no envio).
    pub local_path: Option<PathBuf>,
    /// Dados que só o backend interpreta (o submessage protobuf serializado),
    /// guardados para permitir o download posterior.
    pub opaque: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MessageContent {
    Text(String),
    Media(Media),
    Location {
        latitude: f64,
        longitude: f64,
        name: Option<String>,
    },
    ContactCard {
        display_name: String,
        vcard: String,
    },
    /// Mensagem apagada para todos.
    Revoked,
    /// Aviso do sistema (entrada/saída de grupo, mudança de assunto etc.).
    System(String),
    /// Tipo ainda não tratado; o texto descreve o que era.
    Unsupported(String),
}

impl MessageContent {
    /// Resumo em uma linha para a lista de conversas.
    pub fn preview(&self) -> String {
        match self {
            Self::Text(text) => text.lines().next().unwrap_or_default().to_owned(),
            Self::Media(media) => {
                let label = match media.kind {
                    MediaKind::Image => "📷 Foto",
                    MediaKind::Video => "🎥 Vídeo",
                    MediaKind::Gif => "GIF",
                    MediaKind::Audio => "🎵 Áudio",
                    MediaKind::Voice => "🎤 Mensagem de voz",
                    MediaKind::Document => "📄 Documento",
                    MediaKind::Sticker => "Figurinha",
                };
                match media.caption.as_deref().filter(|c| !c.is_empty()) {
                    Some(caption) => format!("{label}: {caption}"),
                    None => match (&media.kind, &media.file_name) {
                        (MediaKind::Document, Some(name)) => format!("📄 {name}"),
                        _ => label.to_owned(),
                    },
                }
            }
            Self::Location { name, .. } => match name {
                Some(name) => format!("📍 {name}"),
                None => "📍 Localização".to_owned(),
            },
            Self::ContactCard { display_name, .. } => format!("👤 {display_name}"),
            Self::Revoked => "🚫 Mensagem apagada".to_owned(),
            Self::System(text) => text.clone(),
            Self::Unsupported(what) => format!("[{what}]"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Quoted {
    pub id: String,
    pub sender: Jid,
    pub preview: String,
    /// Conversa da mensagem citada quando ela é de outra conversa: resposta em particular a
    /// uma mensagem de grupo (o grupo) ou resposta a um status. `None` = a própria conversa.
    pub chat: Option<Jid>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reaction {
    pub sender: Jid,
    pub emoji: String,
    pub ts: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub key: MessageKey,
    /// Quem enviou: o participante em grupos, o próprio chat em conversas
    /// diretas, ou o JID da conta quando `key.from_me`.
    pub sender: Jid,
    /// Nome de perfil que veio junto com a mensagem.
    pub sender_name: Option<String>,
    /// Unix em segundos.
    pub timestamp: i64,
    pub content: MessageContent,
    /// Só tem significado para mensagens enviadas pela conta.
    pub status: MessageStatus,
    pub quoted: Option<Quoted>,
    pub reactions: Vec<Reaction>,
    pub edited: bool,
}

/// Linha da lista de conversas: o chat, a última mensagem e o prazo das
/// mensagens temporárias, lidos de uma vez por
/// [`ChatStore::list_chats_with_last`](crate::ChatStore::list_chats_with_last).
#[derive(Clone, Debug, PartialEq)]
pub struct ChatOverview {
    pub chat: Chat,
    /// Sem reações (a lista não as mostra); `None` se a conversa está vazia.
    pub last: Option<Message>,
    /// Segundos; `None` quando desligadas.
    pub ephemeral_secs: Option<u32>,
}

/// Perfil da própria conta.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub jid: Jid,
    pub push_name: Option<String>,
    /// Recado ("about").
    pub about: Option<String>,
    pub avatar_path: Option<PathBuf>,
}

/// Configuração de privacidade guardada no servidor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrivacySetting {
    LastSeen,
    Online,
    ProfilePhoto,
    About,
    Groups,
    ReadReceipts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrivacyValue {
    All,
    Contacts,
    ContactBlacklist,
    None,
    MatchLastSeen,
}

impl PrivacySetting {
    /// Combinações aceitas pelo WhatsApp (as mesmas do WhatsApp Web).
    pub fn accepts(self, value: PrivacyValue) -> bool {
        match self {
            Self::LastSeen | Self::ProfilePhoto | Self::About | Self::Groups => matches!(
                value,
                PrivacyValue::All
                    | PrivacyValue::Contacts
                    | PrivacyValue::ContactBlacklist
                    | PrivacyValue::None
            ),
            Self::Online => matches!(value, PrivacyValue::All | PrivacyValue::MatchLastSeen),
            Self::ReadReceipts => matches!(value, PrivacyValue::All | PrivacyValue::None),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrivacySettings {
    pub last_seen: PrivacyValue,
    pub online: PrivacyValue,
    pub profile_photo: PrivacyValue,
    pub about: PrivacyValue,
    pub groups: PrivacyValue,
    pub read_receipts: PrivacyValue,
    /// Prazo padrão das mensagens temporárias em conversas novas; `None` = desligado.
    pub default_disappearing_secs: Option<u32>,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            last_seen: PrivacyValue::All,
            online: PrivacyValue::All,
            profile_photo: PrivacyValue::All,
            about: PrivacyValue::All,
            groups: PrivacyValue::All,
            read_receipts: PrivacyValue::All,
            default_disappearing_secs: None,
        }
    }
}

/// Abas da galeria de mídia.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GalleryTab {
    /// Imagem, vídeo, GIF e figurinha.
    Media,
    Documents,
    /// Mensagens de texto com URL.
    Links,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GallerySort {
    #[default]
    Newest,
    Oldest,
    /// Maior arquivo primeiro (empate pelo mais recente); para links vale `Newest`.
    Largest,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GalleryQuery {
    pub tab: GalleryTab,
    /// `None` = todas as conversas.
    pub chat: Option<Jid>,
    /// Trecho procurado (sem diferenciar maiúsculas de minúsculas ASCII) na legenda, no nome
    /// do arquivo, no texto do link ou no nome de quem enviou.
    pub search: Option<String>,
    pub sort: GallerySort,
    /// Itens depois deste na ordem pedida.
    pub cursor: Option<MessageKey>,
    pub limit: usize,
}

impl GalleryTab {
    /// A mensagem pertence a esta aba (sem olhar a busca).
    pub fn matches(self, content: &MessageContent) -> bool {
        match (self, content) {
            (Self::Media, MessageContent::Media(media)) => matches!(
                media.kind,
                MediaKind::Image | MediaKind::Video | MediaKind::Gif | MediaKind::Sticker
            ),
            (Self::Documents, MessageContent::Media(media)) => media.kind == MediaKind::Document,
            (Self::Links, MessageContent::Text(text)) => first_url(text).is_some(),
            _ => false,
        }
    }
}

/// Primeira URL `http(s)://` ou `www.` do texto, sem a pontuação final que costuma
/// grudar nela ("veja https://x.com." → `https://x.com`).
pub fn first_url(text: &str) -> Option<&str> {
    let lower = text.to_ascii_lowercase();
    let start = ["https://", "http://", "www."]
        .iter()
        .filter_map(|prefix| {
            lower.match_indices(prefix).map(|(i, _)| i).find(|&i| {
                // `www.` no meio de uma palavra (ex.: "awww.") não é link.
                i == 0
                    || !text[..i]
                        .chars()
                        .next_back()
                        .is_some_and(char::is_alphanumeric)
            })
        })
        .min()?;
    let rest = &text[start..];
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`'))
        .unwrap_or(rest.len());
    let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}', '\'']);
    let host = url
        .split_once("://")
        .map_or(url, |(_, after)| after)
        .trim_start_matches("www.");
    (!host.is_empty() && host.contains('.')).then_some(url)
}

/// Parte do JID antes do `@`, usada como último recurso de exibição.
pub fn jid_user(jid: &str) -> &str {
    let user = jid.split_once('@').map_or(jid, |(user, _)| user);
    user.split_once(':').map_or(user, |(user, _)| user)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_url_finds_links_and_trims_punctuation() {
        assert_eq!(
            first_url("veja https://x.com/a?b=1."),
            Some("https://x.com/a?b=1")
        );
        assert_eq!(first_url("(www.rust-lang.org)"), Some("www.rust-lang.org"));
        assert_eq!(
            first_url("HTTP://EXEMPLO.COM.BR, ok"),
            Some("HTTP://EXEMPLO.COM.BR")
        );
        assert_eq!(
            first_url("a www.b.com e depois https://c.com"),
            Some("www.b.com")
        );
        assert_eq!(first_url("awww.que fofo"), None);
        assert_eq!(first_url("sem link nenhum"), None);
        assert_eq!(first_url("https:// quebrado"), None);
        assert_eq!(
            first_url("olá 😀 https://ç.com.br/ã"),
            Some("https://ç.com.br/ã")
        );
    }

    #[test]
    fn privacy_combinations() {
        assert!(PrivacySetting::Online.accepts(PrivacyValue::MatchLastSeen));
        assert!(!PrivacySetting::Online.accepts(PrivacyValue::Contacts));
        assert!(!PrivacySetting::ReadReceipts.accepts(PrivacyValue::Contacts));
        assert!(PrivacySetting::Groups.accepts(PrivacyValue::ContactBlacklist));
    }
}
