//! Miniaturas que faltam nas mensagens lidas pela interface: o backend busca em segundo plano
//! (CDN do WhatsApp ou arquivo baixado) e avisa com `MessagesChanged` quando gravar. Quem
//! chama não espera; dedupe, concorrência e cache de falhas ficam no backend.

use ferrozap_core::{Command, MediaCommand, MediaKind, Message, MessageContent, MessageKey};

use crate::state::AppState;

/// Mídias que a interface desenha com miniatura (áudio não tem).
fn wants_thumbnail(kind: MediaKind) -> bool {
    !matches!(kind, MediaKind::Audio | MediaKind::Voice)
}

pub fn missing(messages: &[Message]) -> Vec<MessageKey> {
    messages
        .iter()
        .filter(|m| {
            matches!(&m.content, MessageContent::Media(media)
                if media.thumbnail.is_none() && wants_thumbnail(media.kind) && !media.opaque.is_empty())
        })
        .map(|m| m.key.clone())
        .collect()
}

/// Imagens grandes de prévias de link que faltam nessas mensagens (só textos com link).
pub fn request_missing_links(state: &AppState, messages: &[Message]) {
    let keys: Vec<MessageKey> = messages
        .iter()
        .filter(
            |m| matches!(&m.content, MessageContent::Text(t) if crate::convert::may_have_link(t)),
        )
        .filter(|m| {
            state
                .store
                .link_preview(&m.key)
                .ok()
                .flatten()
                .is_some_and(|p| {
                    !p.hq.is_empty() && !p.hq_path.as_deref().is_some_and(std::path::Path::is_file)
                })
        })
        .map(|m| m.key.clone())
        .collect();
    if keys.is_empty() {
        return;
    }
    if let Err(e) = state.send(Command::Media(MediaCommand::FetchLinkImages { keys })) {
        log::debug!("imagens de link não pedidas: {e}");
    }
}

pub fn request_missing(state: &AppState, messages: &[Message]) {
    let keys = missing(messages);
    if keys.is_empty() {
        return;
    }
    // Sem backend (ainda subindo) não há o que fazer; a próxima leitura pede de novo.
    if let Err(e) = state.send(Command::Media(MediaCommand::FetchThumbnails { keys })) {
        log::debug!("miniaturas não pedidas: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrozap_core::{Media, MessageStatus};

    fn message(id: &str, kind: MediaKind, thumbnail: Option<Vec<u8>>) -> Message {
        Message {
            key: MessageKey {
                chat: "c@g.us".into(),
                id: id.into(),
                from_me: false,
            },
            sender: "s@s.whatsapp.net".into(),
            sender_name: None,
            timestamp: 1,
            content: MessageContent::Media(Media {
                kind,
                mime: String::new(),
                file_name: None,
                size: None,
                caption: None,
                duration_secs: None,
                width: None,
                height: None,
                thumbnail,
                local_path: None,
                opaque: vec![1],
            }),
            status: MessageStatus::Delivered,
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        }
    }

    #[test]
    fn only_media_without_thumbnail_is_requested() {
        let mut text = message("T", MediaKind::Image, None);
        text.content = MessageContent::Text("oi".into());
        let keys = missing(&[
            message("A", MediaKind::Image, None),
            message("B", MediaKind::Image, Some(vec![1])),
            message("C", MediaKind::Voice, None),
            message("D", MediaKind::Sticker, None),
            text,
        ]);
        let ids: Vec<_> = keys.iter().map(|k| k.id.as_str()).collect();
        assert_eq!(ids, ["A", "D"]);
    }
}
