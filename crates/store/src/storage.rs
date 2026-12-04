//! Organização da mídia em disco (`crates/wa/src/storage.rs`): comunidade de cada grupo, o
//! SHA-256 dos arquivos baixados (a mesma mídia em outra conversa vira um link para o mesmo
//! arquivo) e os status que o usuário salvou.

use std::path::{Path, PathBuf};

use anyhow::Result;
use emberzap_core::{MediaKind, MessageKey};
use rusqlite::{Connection, OptionalExtension, params};

use crate::{media_kind_from, path_to_sql};

/// Versão 12.
pub(crate) const MIGRATION: &str = r#"
-- Comunidade do grupo (o jid do grupo pai); NULL = grupo comum.
ALTER TABLE chats ADD COLUMN community TEXT;
-- SHA-256 (hex) do arquivo baixado. Só vale junto com `media_local_path`.
ALTER TABLE messages ADD COLUMN media_sha256 TEXT;
CREATE INDEX messages_by_media_sha ON messages (media_sha256) WHERE media_sha256 IS NOT NULL;
-- Quem usa um arquivo (trocar o caminho ao organizar, apagar só o que sobrou).
CREATE INDEX messages_by_local_path ON messages (media_local_path) WHERE media_local_path IS NOT NULL;
-- Salvo pelo usuário: fica depois das 24 h, em `media\status\salvos`.
ALTER TABLE statuses ADD COLUMN saved INTEGER NOT NULL DEFAULT 0;
"#;

pub(crate) fn set_community(conn: &Connection, chat: &str, community: Option<&str>) -> Result<()> {
    conn.prepare_cached("UPDATE chats SET community = ?2 WHERE jid = ?1")?
        .execute(params![chat, community])?;
    Ok(())
}

pub(crate) fn community_chats(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached("SELECT jid FROM chats WHERE community IS NOT NULL")?;
    let jids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(jids)
}

pub(crate) fn set_media_sha256(conn: &Connection, key: &MessageKey, sha: &str) -> Result<()> {
    conn.prepare_cached(
        "UPDATE messages SET media_sha256 = ?4 \
         WHERE chat = ?1 AND id = ?2 AND from_me = ?3 AND content_type = 1",
    )?
    .execute(params![key.chat, key.id, key.from_me, sha])?;
    Ok(())
}

pub(crate) fn media_by_sha256(conn: &Connection, sha: &str) -> Result<Option<PathBuf>> {
    let path: Option<String> = conn
        .prepare_cached(
            "SELECT media_local_path FROM messages \
             WHERE media_sha256 = ?1 AND media_local_path IS NOT NULL LIMIT 1",
        )?
        .query_row(params![sha], |row| row.get(0))
        .optional()?;
    Ok(path.map(PathBuf::from))
}

pub(crate) fn media_paths(conn: &Connection) -> Result<Vec<PathBuf>> {
    let mut stmt = conn.prepare_cached(
        "SELECT media_local_path FROM messages WHERE media_local_path IS NOT NULL \
         UNION SELECT media_local_path FROM statuses WHERE media_local_path IS NOT NULL \
         UNION SELECT hq_path FROM link_previews WHERE hq_path IS NOT NULL",
    )?;
    let paths = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .map(|path| path.map(PathBuf::from))
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(paths)
}

pub(crate) fn downloaded_media(
    conn: &Connection,
    chat: Option<&str>,
) -> Result<Vec<(MessageKey, MediaKind, PathBuf)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT chat, id, from_me, media_kind, media_local_path FROM messages \
         WHERE content_type = 1 AND media_local_path IS NOT NULL \
           AND (?1 IS NULL OR chat = ?1)",
    )?;
    let rows = stmt
        .query_map(params![chat], |row| {
            let key = MessageKey {
                chat: row.get(0)?,
                id: row.get(1)?,
                from_me: row.get(2)?,
            };
            let kind = media_kind_from(row.get(3)?)?;
            Ok((key, kind, PathBuf::from(row.get::<_, String>(4)?)))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) fn clear_media_path(conn: &Connection, key: &MessageKey) -> Result<()> {
    conn.prepare_cached(
        "UPDATE messages SET media_local_path = NULL, media_sha256 = NULL \
         WHERE chat = ?1 AND id = ?2 AND from_me = ?3",
    )?
    .execute(params![key.chat, key.id, key.from_me])?;
    Ok(())
}

pub(crate) fn move_media_path(conn: &Connection, from: &Path, to: &Path) -> Result<usize> {
    let (from, to) = (path_to_sql(from), path_to_sql(to));
    let mut changed = 0;
    for sql in [
        "UPDATE messages SET media_local_path = ?2 WHERE media_local_path = ?1",
        "UPDATE statuses SET media_local_path = ?2 WHERE media_local_path = ?1",
        "UPDATE link_previews SET hq_path = ?2 WHERE hq_path = ?1",
    ] {
        changed += conn.prepare_cached(sql)?.execute(params![from, to])?;
    }
    Ok(changed)
}

pub(crate) fn set_status_saved(conn: &Connection, key: &MessageKey, saved: bool) -> Result<()> {
    conn.prepare_cached("UPDATE statuses SET saved = ?3 WHERE id = ?1 AND from_me = ?2")?
        .execute(params![key.id, key.from_me, saved])?;
    Ok(())
}

pub(crate) fn status_saved(conn: &Connection, key: &MessageKey) -> Result<bool> {
    let saved = conn
        .prepare_cached("SELECT saved FROM statuses WHERE id = ?1 AND from_me = ?2")?
        .query_row(params![key.id, key.from_me], |row| row.get(0))
        .optional()?;
    Ok(saved.unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use emberzap_core::{ChatPatch, ChatStore, Media, Message, MessageContent, MessageStatus};

    use super::*;
    use crate::SqliteChatStore;

    fn photo(chat: &str, id: &str) -> Message {
        Message {
            key: MessageKey {
                chat: chat.into(),
                id: id.into(),
                from_me: false,
            },
            sender: chat.into(),
            sender_name: None,
            timestamp: 10,
            content: MessageContent::Media(Media {
                kind: MediaKind::Image,
                mime: "image/jpeg".into(),
                file_name: None,
                size: Some(10),
                caption: None,
                duration_secs: None,
                width: None,
                height: None,
                thumbnail: None,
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
    fn same_file_is_found_by_hash_and_paths_move_together() {
        let store = SqliteChatStore::open_in_memory().unwrap();
        let a = photo("1@g.us", "A");
        let b = photo("2@g.us", "B");
        store.upsert_messages(&[a.clone(), b.clone()]).unwrap();
        let old = Path::new(r"C:\dados\media\A.jpg");
        store.set_media_path(&a.key, old).unwrap();
        store.set_media_sha256(&a.key, "abc").unwrap();
        assert_eq!(store.media_by_sha256("abc").unwrap().as_deref(), Some(old));
        assert_eq!(store.media_by_sha256("outro").unwrap(), None);
        // A mesma imagem em outro grupo aponta para o mesmo arquivo.
        store.set_media_path(&b.key, old).unwrap();

        let new = Path::new(r"C:\dados\media\groups\Família\A.jpg");
        assert_eq!(store.move_media_path(old, new).unwrap(), 2);
        assert_eq!(store.media_paths().unwrap(), [new.to_path_buf()]);
        assert_eq!(store.media_by_sha256("abc").unwrap().as_deref(), Some(new));

        let in_a = store.downloaded_media(Some("1@g.us")).unwrap();
        assert_eq!(in_a, [(a.key.clone(), MediaKind::Image, new.to_path_buf())]);
        assert_eq!(store.downloaded_media(None).unwrap().len(), 2);

        // Esquecer o arquivo leva o hash junto; gravar outro caminho também.
        store.clear_media_path(&a.key).unwrap();
        assert_eq!(store.downloaded_media(Some("1@g.us")).unwrap(), []);
        store.set_media_sha256(&b.key, "abc").unwrap();
        store.set_media_path(&b.key, old).unwrap();
        assert_eq!(store.media_by_sha256("abc").unwrap(), None);
    }

    #[test]
    fn groups_remember_their_community() {
        let store = SqliteChatStore::open_in_memory().unwrap();
        for jid in ["1@g.us", "2@g.us"] {
            store.patch_chat(jid, &ChatPatch::default()).unwrap();
        }
        store.set_chat_community("1@g.us", Some("9@g.us")).unwrap();
        assert_eq!(store.community_chats().unwrap(), ["1@g.us"]);
        store.set_chat_community("1@g.us", None).unwrap();
        assert!(store.community_chats().unwrap().is_empty());
    }
}
