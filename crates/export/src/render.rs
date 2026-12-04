//! Formatação compartilhada: datas, nomes, rótulos e a forma JSON dos dados.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::{DateTime, FixedOffset, Local, TimeZone, Utc};
use ferrozap_core::{Chat, ChatKind, ChatStore, MediaKind, Message, MessageContent, MessageStatus};
use serde::Serialize;

/// Fuso usado para exibir horários; fixo nos testes para a saída ser estável.
#[derive(Clone, Copy, Debug)]
pub enum Zone {
    Local,
    Fixed(FixedOffset),
}

impl Zone {
    pub fn datetime(&self, ts: i64) -> DateTime<FixedOffset> {
        let utc = DateTime::<Utc>::from_timestamp(ts, 0).unwrap_or_default();
        match self {
            Self::Local => utc.with_timezone(&Local).fixed_offset(),
            Self::Fixed(offset) => offset.from_utc_datetime(&utc.naive_utc()),
        }
    }

    /// `18/11/2026 18:53`, como no "Exportar conversa" do WhatsApp.
    pub fn short(&self, ts: i64) -> String {
        self.datetime(ts).format("%d/%m/%Y %H:%M").to_string()
    }

    pub fn day(&self, ts: i64) -> String {
        self.datetime(ts).format("%d/%m/%Y").to_string()
    }

    pub fn time(&self, ts: i64) -> String {
        self.datetime(ts).format("%H:%M").to_string()
    }

    pub fn rfc3339(&self, ts: i64) -> String {
        self.datetime(ts).to_rfc3339()
    }
}

/// Nome de quem enviou, como aparece numa exportação.
pub fn sender_label(store: &dyn ChatStore, message: &Message) -> String {
    if message.key.from_me {
        return "Você".to_owned();
    }
    let name = store.display_name(&message.sender);
    // `display_name` cai para "+número" quando não conhece ninguém; o nome de
    // perfil que veio na própria mensagem é melhor que isso.
    if name.starts_with('+')
        && let Some(push) = message
            .sender_name
            .as_deref()
            .filter(|n| !n.trim().is_empty())
    {
        return push.to_owned();
    }
    name
}

pub fn status_code(status: MessageStatus) -> &'static str {
    match status {
        MessageStatus::Failed => "failed",
        MessageStatus::Pending => "pending",
        MessageStatus::Sent => "sent",
        MessageStatus::Delivered => "delivered",
        MessageStatus::Read => "read",
        MessageStatus::Played => "played",
    }
}

pub fn status_label(status: MessageStatus) -> &'static str {
    match status {
        MessageStatus::Failed => "falhou",
        MessageStatus::Pending => "pendente",
        MessageStatus::Sent => "enviada",
        MessageStatus::Delivered => "entregue",
        MessageStatus::Read => "lida",
        MessageStatus::Played => "reproduzida",
    }
}

pub fn media_kind_code(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Image => "image",
        MediaKind::Video => "video",
        MediaKind::Gif => "gif",
        MediaKind::Audio => "audio",
        MediaKind::Voice => "voice",
        MediaKind::Document => "document",
        MediaKind::Sticker => "sticker",
    }
}

pub fn chat_kind_code(kind: ChatKind) -> &'static str {
    match kind {
        ChatKind::Direct => "direct",
        ChatKind::Group => "group",
        ChatKind::Newsletter => "newsletter",
        ChatKind::Broadcast => "broadcast",
    }
}

#[derive(Serialize, Debug)]
pub struct ChatJson {
    pub jid: String,
    pub kind: &'static str,
    pub name: Option<String>,
    pub display_name: String,
    pub last_ts: i64,
    pub last_datetime: Option<String>,
    pub last_preview: Option<String>,
    pub unread: u32,
    pub archived: bool,
    pub pinned: bool,
    pub muted_until: Option<i64>,
}

impl ChatJson {
    pub fn new(store: &dyn ChatStore, zone: &Zone, chat: &Chat) -> Self {
        Self {
            jid: chat.jid.clone(),
            kind: chat_kind_code(chat.kind),
            name: chat.name.clone(),
            display_name: store.display_name(&chat.jid),
            last_ts: chat.last_ts,
            last_datetime: (chat.last_ts > 0).then(|| zone.rfc3339(chat.last_ts)),
            last_preview: chat.last_preview.clone(),
            unread: chat.unread,
            archived: chat.archived,
            pinned: chat.pinned,
            muted_until: chat.muted_until,
        }
    }
}

#[derive(Serialize, Debug)]
pub struct MediaJson {
    pub kind: &'static str,
    pub mime: String,
    pub file_name: Option<String>,
    pub size: Option<u64>,
    pub caption: Option<String>,
    pub duration_secs: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub local_path: Option<String>,
    pub has_thumbnail: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail_base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opaque_base64: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct LocationJson {
    pub latitude: f64,
    pub longitude: f64,
    pub name: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct ContactCardJson {
    pub display_name: String,
    pub vcard: String,
}

#[derive(Serialize, Debug)]
pub struct QuotedJson {
    pub id: String,
    pub sender: String,
    pub preview: String,
}

#[derive(Serialize, Debug)]
pub struct ReactionJson {
    pub sender: String,
    pub emoji: String,
    pub ts: i64,
}

#[derive(Serialize, Debug)]
pub struct MessageJson {
    pub chat: String,
    pub chat_name: String,
    pub id: String,
    pub from_me: bool,
    pub sender: String,
    pub sender_name: Option<String>,
    pub sender_display: String,
    pub timestamp: i64,
    pub datetime: String,
    pub status: &'static str,
    /// `text`, `media`, `location`, `contact`, `revoked`, `system` ou `unsupported`.
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// Texto da mensagem, legenda da mídia ou descrição; sempre legível.
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media: Option<MediaJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<LocationJson>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactCardJson>,
    pub quoted: Option<QuotedJson>,
    pub reactions: Vec<ReactionJson>,
    pub edited: bool,
}

impl MessageJson {
    /// `binary` inclui miniatura e dados opacos em base64 (só na exportação,
    /// para as linhas do `listen` não ficarem enormes).
    pub fn new(
        store: &dyn ChatStore,
        zone: &Zone,
        chat_name: &str,
        message: &Message,
        binary: bool,
    ) -> Self {
        let mut media = None;
        let mut location = None;
        let mut contact = None;
        let (kind, text) = match &message.content {
            MessageContent::Text(text) => ("text", text.clone()),
            MessageContent::Media(m) => {
                media = Some(MediaJson {
                    kind: media_kind_code(m.kind),
                    mime: m.mime.clone(),
                    file_name: m.file_name.clone(),
                    size: m.size,
                    caption: m.caption.clone(),
                    duration_secs: m.duration_secs,
                    width: m.width,
                    height: m.height,
                    local_path: m.local_path.as_ref().map(|p| p.display().to_string()),
                    has_thumbnail: m.thumbnail.is_some(),
                    thumbnail_base64: m
                        .thumbnail
                        .as_ref()
                        .filter(|_| binary)
                        .map(|bytes| BASE64.encode(bytes)),
                    opaque_base64: (binary && !m.opaque.is_empty())
                        .then(|| BASE64.encode(&m.opaque)),
                });
                ("media", m.caption.clone().unwrap_or_default())
            }
            MessageContent::Location {
                latitude,
                longitude,
                name,
            } => {
                location = Some(LocationJson {
                    latitude: *latitude,
                    longitude: *longitude,
                    name: name.clone(),
                });
                ("location", message.content.preview())
            }
            MessageContent::ContactCard {
                display_name,
                vcard,
            } => {
                contact = Some(ContactCardJson {
                    display_name: display_name.clone(),
                    vcard: vcard.clone(),
                });
                ("contact", display_name.clone())
            }
            MessageContent::Revoked => ("revoked", String::new()),
            MessageContent::System(text) => ("system", text.clone()),
            MessageContent::Unsupported(what) => ("unsupported", what.clone()),
        };
        Self {
            chat: message.key.chat.clone(),
            chat_name: chat_name.to_owned(),
            id: message.key.id.clone(),
            from_me: message.key.from_me,
            sender: message.sender.clone(),
            sender_name: message.sender_name.clone(),
            sender_display: sender_label(store, message),
            timestamp: message.timestamp,
            datetime: zone.rfc3339(message.timestamp),
            status: status_code(message.status),
            kind,
            text,
            media,
            location,
            contact,
            quoted: message.quoted.as_ref().map(|q| QuotedJson {
                id: q.id.clone(),
                sender: q.sender.clone(),
                preview: q.preview.clone(),
            }),
            reactions: message
                .reactions
                .iter()
                .map(|r| ReactionJson {
                    sender: r.sender.clone(),
                    emoji: r.emoji.clone(),
                    ts: r.ts,
                })
                .collect(),
            edited: message.edited,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_zone_formats_like_whatsapp() {
        let zone = Zone::Fixed(FixedOffset::west_opt(3 * 3600).unwrap());
        // 2026-11-18 21:53 UTC = 18:53 em Brasília.
        let ts = 1_795_038_780;
        assert_eq!(zone.short(ts), "18/11/2026 18:53");
        assert_eq!(zone.rfc3339(ts), "2026-11-18T18:53:00-03:00");
    }
}
