//! Miniaturas que chegam depois da mensagem e a lista do painel de figurinhas/GIFs.

use anyhow::Result;
use ferrozap_core::{MediaKind, Message, MessageKey};
use rusqlite::{Connection, params};

use crate::{MESSAGE_COLUMNS, media_kind_code, message_from_row};

/// Só mensagens com mídia (`content_type = 1`); as outras ficam como estão.
pub(crate) fn set_thumbnail(conn: &Connection, key: &MessageKey, thumbnail: &[u8]) -> Result<()> {
    conn.prepare_cached(
        "UPDATE messages SET media_thumbnail = ?4 \
         WHERE chat = ?1 AND id = ?2 AND from_me = ?3 AND content_type = 1",
    )?
    .execute(params![key.chat, key.id, key.from_me, thumbnail])?;
    Ok(())
}

/// Pelo índice parcial `messages_media_by_time` (mídia em ordem de tempo).
pub(crate) fn by_kind(conn: &Connection, kind: MediaKind, limit: usize) -> Result<Vec<Message>> {
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM messages \
         WHERE content_type = 1 AND media_kind = ?1 \
         ORDER BY timestamp DESC, chat DESC, id DESC, from_me DESC LIMIT ?2"
    ))?;
    let rows = stmt
        .query_map(params![media_kind_code(kind), limit], message_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use ferrozap_core::{ChatStore, Media, MessageContent, MessageStatus};

    use super::*;
    use crate::SqliteChatStore;

    fn message(id: &str, ts: i64, content: MessageContent) -> Message {
        Message {
            key: MessageKey {
                chat: "5511900000000@s.whatsapp.net".into(),
                id: id.into(),
                from_me: false,
            },
            sender: "5511900000000@s.whatsapp.net".into(),
            sender_name: None,
            timestamp: ts,
            content,
            status: MessageStatus::Delivered,
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        }
    }

    fn media(kind: MediaKind) -> MessageContent {
        MessageContent::Media(Media {
            kind,
            mime: "image/webp".into(),
            file_name: None,
            size: Some(10),
            caption: None,
            duration_secs: None,
            width: None,
            height: None,
            thumbnail: None,
            local_path: None,
            opaque: vec![5, 1],
        })
    }

    #[test]
    fn thumbnail_is_set_later_and_kinds_are_listed_newest_first() {
        let store = SqliteChatStore::open_in_memory().unwrap();
        store
            .upsert_messages(&[
                message("S1", 10, media(MediaKind::Sticker)),
                message("S2", 30, media(MediaKind::Sticker)),
                message("G1", 20, media(MediaKind::Gif)),
                message("T1", 40, MessageContent::Text("oi".into())),
            ])
            .unwrap();
        let ids = |kind| {
            store
                .list_media_by_kind(kind, 10)
                .unwrap()
                .into_iter()
                .map(|m| m.key.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(MediaKind::Sticker), ["S2", "S1"]);
        assert_eq!(ids(MediaKind::Gif), ["G1"]);
        assert_eq!(
            store
                .list_media_by_kind(MediaKind::Sticker, 1)
                .unwrap()
                .len(),
            1
        );

        let key = message("S1", 0, media(MediaKind::Sticker)).key;
        store.set_media_thumbnail(&key, &[0xFF, 0xD8, 1]).unwrap();
        let MessageContent::Media(stored) = store.get_message(&key).unwrap().unwrap().content
        else {
            panic!("esperava mídia");
        };
        assert_eq!(stored.thumbnail.as_deref(), Some(&[0xFF, 0xD8, 1][..]));
        assert_eq!(stored.opaque, vec![5, 1]);
        // A mesma mensagem chegando de novo (histórico) sem miniatura não a apaga.
        store
            .upsert_message(&message("S1", 10, media(MediaKind::Sticker)))
            .unwrap();
        let MessageContent::Media(again) = store.get_message(&key).unwrap().unwrap().content else {
            panic!("esperava mídia");
        };
        assert_eq!(again.thumbnail.as_deref(), Some(&[0xFF, 0xD8, 1][..]));

        // Texto não ganha miniatura; chave inexistente não é erro.
        let text = message("T1", 0, MessageContent::Text(String::new())).key;
        store.set_media_thumbnail(&text, &[1]).unwrap();
        assert_eq!(
            store.get_message(&text).unwrap().unwrap().content,
            MessageContent::Text("oi".into())
        );
        let missing = message("NADA", 0, MessageContent::Text(String::new())).key;
        store.set_media_thumbnail(&missing, &[1]).unwrap();
    }
}
