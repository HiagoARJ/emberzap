//! Exportação de conversas, compartilhada pela CLI e pelo app: texto no formato do
//! "Exportar conversa" do WhatsApp, HTML e JSON, e o `.zip` com as mídias.

mod bundle;
mod format;
pub mod render;

pub use bundle::{
    Format, MAX_MEDIA_DOWNLOAD_BYTES, MAX_MEDIA_DOWNLOADS, Request, attachment_names, base_name,
    missing_media, parse_format, target_path, write,
};
pub use format::{Export, escape_html, load_all_messages, to_html, to_json, to_txt};
pub use render::Zone;

#[cfg(test)]
mod testkit {
    use std::path::PathBuf;

    use chrono::FixedOffset;
    use emberzap_core::{Contact, Message, MessageContent, MessageKey, MessageStatus};

    use crate::Zone;

    pub fn brt() -> Zone {
        Zone::Fixed(FixedOffset::west_opt(3 * 3600).unwrap())
    }

    pub fn contact(jid: &str, name: Option<&str>, push_name: Option<&str>) -> Contact {
        Contact {
            jid: jid.to_owned(),
            name: name.map(str::to_owned),
            push_name: push_name.map(str::to_owned),
            avatar_path: None,
        }
    }

    pub fn message(
        chat: &str,
        id: &str,
        from_me: bool,
        ts: i64,
        content: MessageContent,
    ) -> Message {
        Message {
            key: MessageKey {
                chat: chat.to_owned(),
                id: id.to_owned(),
                from_me,
            },
            sender: if from_me {
                "5511900000000@s.whatsapp.net".to_owned()
            } else {
                chat.to_owned()
            },
            sender_name: None,
            timestamp: ts,
            content,
            status: if from_me {
                MessageStatus::Read
            } else {
                MessageStatus::Delivered
            },
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        }
    }

    pub fn text_message(chat: &str, id: &str, from_me: bool, ts: i64, text: &str) -> Message {
        message(chat, id, from_me, ts, MessageContent::Text(text.to_owned()))
    }

    pub fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "emberzap-export-test-{}-{name}",
            std::process::id()
        ))
    }
}
