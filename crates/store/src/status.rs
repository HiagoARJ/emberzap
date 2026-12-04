//! Tabelas `statuses` e `status_mutes` (migração 5).

use std::path::{Path, PathBuf};

use anyhow::Result;
use emberzap_core::{Media, MessageKey, STATUS_BROADCAST, StatusContent, StatusItem};
use rusqlite::{Connection, OptionalExtension, Row, named_params, params};

use super::{media_kind_code, media_kind_from, path_to_sql};

pub(crate) const MIGRATION: &str = r#"
-- Status (24 h). A chave é a mesma das mensagens sem o chat (sempre status@broadcast).
CREATE TABLE statuses (
    id               TEXT NOT NULL,
    from_me          INTEGER NOT NULL,
    sender           TEXT NOT NULL,
    timestamp        INTEGER NOT NULL,
    viewed           INTEGER NOT NULL DEFAULT 0,
    -- 0 = texto, 1 = mídia
    content_type     INTEGER NOT NULL,
    body             TEXT,
    background_argb  INTEGER,
    font             INTEGER,
    media_kind       INTEGER,
    media_mime       TEXT,
    media_file_name  TEXT,
    media_size       INTEGER,
    media_caption    TEXT,
    media_duration   INTEGER,
    media_width      INTEGER,
    media_height     INTEGER,
    media_thumbnail  BLOB,
    media_local_path TEXT,
    media_opaque     BLOB,
    PRIMARY KEY (id, from_me)
);
CREATE INDEX statuses_by_time ON statuses (timestamp, id);

-- Pessoas cujos status foram silenciados.
CREATE TABLE status_mutes (
    jid TEXT PRIMARY KEY NOT NULL
);
"#;

const COLUMNS: &str = "id, from_me, sender, timestamp, viewed, content_type, body, \
    background_argb, font, media_kind, media_mime, media_file_name, media_size, media_caption, \
    media_duration, media_width, media_height, media_thumbnail, media_local_path, media_opaque";

const CONTENT_TEXT: i64 = 0;
const CONTENT_MEDIA: i64 = 1;

fn item_from_row(row: &Row<'_>) -> rusqlite::Result<StatusItem> {
    let content = match row.get::<_, i64>("content_type")? {
        CONTENT_MEDIA => StatusContent::Media(Media {
            kind: media_kind_from(row.get::<_, Option<i64>>("media_kind")?.unwrap_or(-1))?,
            mime: row
                .get::<_, Option<String>>("media_mime")?
                .unwrap_or_default(),
            file_name: row.get("media_file_name")?,
            // Mesma conversão bit a bit das mensagens.
            size: row
                .get::<_, Option<i64>>("media_size")?
                .map(|size| size as u64),
            caption: row.get("media_caption")?,
            duration_secs: row.get("media_duration")?,
            width: row.get("media_width")?,
            height: row.get("media_height")?,
            thumbnail: row.get("media_thumbnail")?,
            local_path: row
                .get::<_, Option<String>>("media_local_path")?
                .map(PathBuf::from),
            opaque: row
                .get::<_, Option<Vec<u8>>>("media_opaque")?
                .unwrap_or_default(),
        }),
        _ => StatusContent::Text {
            text: row.get::<_, Option<String>>("body")?.unwrap_or_default(),
            background_argb: row
                .get::<_, Option<i64>>("background_argb")?
                .and_then(|argb| u32::try_from(argb).ok()),
            font: row
                .get::<_, Option<i64>>("font")?
                .and_then(|font| u8::try_from(font).ok()),
        },
    };
    Ok(StatusItem {
        key: MessageKey {
            chat: STATUS_BROADCAST.to_owned(),
            id: row.get("id")?,
            from_me: row.get("from_me")?,
        },
        sender: row.get("sender")?,
        timestamp: row.get("timestamp")?,
        content,
        viewed: row.get("viewed")?,
    })
}

pub(crate) fn upsert(conn: &Connection, item: &StatusItem) -> Result<bool> {
    let exists = conn
        .prepare_cached("SELECT 1 FROM statuses WHERE id = ?1 AND from_me = ?2")?
        .exists(params![item.key.id, item.key.from_me])?;
    let (content_type, body, argb, font, media) = match &item.content {
        StatusContent::Text {
            text,
            background_argb,
            font,
        } => (
            CONTENT_TEXT,
            Some(text.as_str()),
            background_argb.map(i64::from),
            font.map(i64::from),
            None,
        ),
        StatusContent::Media(media) => (CONTENT_MEDIA, None, None, None, Some(media)),
    };
    conn.prepare_cached(&format!(
        "INSERT INTO statuses ({COLUMNS}) VALUES (:id, :from_me, :sender, :timestamp, :viewed, \
            :content_type, :body, :argb, :font, :kind, :mime, :file_name, :size, :caption, \
            :duration, :width, :height, :thumbnail, :local_path, :opaque) \
         ON CONFLICT (id, from_me) DO UPDATE SET \
            sender = excluded.sender, \
            timestamp = excluded.timestamp, \
            viewed = MAX(viewed, excluded.viewed), \
            content_type = excluded.content_type, \
            body = excluded.body, \
            background_argb = excluded.background_argb, \
            font = excluded.font, \
            media_kind = excluded.media_kind, \
            media_mime = excluded.media_mime, \
            media_file_name = excluded.media_file_name, \
            media_size = excluded.media_size, \
            media_caption = excluded.media_caption, \
            media_duration = excluded.media_duration, \
            media_width = excluded.media_width, \
            media_height = excluded.media_height, \
            media_thumbnail = excluded.media_thumbnail, \
            media_local_path = COALESCE(media_local_path, excluded.media_local_path), \
            media_opaque = excluded.media_opaque"
    ))?
    .execute(named_params! {
        ":id": item.key.id,
        ":from_me": item.key.from_me,
        ":sender": item.sender,
        ":timestamp": item.timestamp,
        ":viewed": item.viewed,
        ":content_type": content_type,
        ":body": body,
        ":argb": argb,
        ":font": font,
        ":kind": media.map(|m| media_kind_code(m.kind)),
        ":mime": media.map(|m| m.mime.as_str()),
        ":file_name": media.and_then(|m| m.file_name.as_deref()),
        ":size": media.and_then(|m| m.size).map(|size| size as i64),
        ":caption": media.and_then(|m| m.caption.as_deref()),
        ":duration": media.and_then(|m| m.duration_secs),
        ":width": media.and_then(|m| m.width),
        ":height": media.and_then(|m| m.height),
        ":thumbnail": media.and_then(|m| m.thumbnail.as_deref()),
        ":local_path": media.and_then(|m| m.local_path.as_deref()).map(path_to_sql),
        ":opaque": media.map(|m| m.opaque.as_slice()),
    })?;
    Ok(!exists)
}

pub(crate) fn get(conn: &Connection, key: &MessageKey) -> Result<Option<StatusItem>> {
    if key.chat != STATUS_BROADCAST {
        return Ok(None);
    }
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLUMNS} FROM statuses WHERE id = ?1 AND from_me = ?2"
        ))?
        .query_row(params![key.id, key.from_me], item_from_row)
        .optional()?)
}

pub(crate) fn list(conn: &Connection, since: i64) -> Result<Vec<StatusItem>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM statuses WHERE timestamp > ?1 ORDER BY timestamp, id"
    ))?;
    let items = stmt
        .query_map(params![since], item_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(items)
}

/// Os salvos pelo usuário (de qualquer data), em ordem cronológica.
pub(crate) fn list_saved(conn: &Connection) -> Result<Vec<StatusItem>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM statuses WHERE saved = 1 ORDER BY timestamp, id"
    ))?;
    let items = stmt
        .query_map([], item_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(items)
}

pub(crate) fn set_viewed(conn: &Connection, key: &MessageKey) -> Result<bool> {
    if key.chat != STATUS_BROADCAST {
        return Ok(false);
    }
    let changed = conn
        .prepare_cached(
            "UPDATE statuses SET viewed = 1 WHERE id = ?1 AND from_me = ?2 AND viewed = 0",
        )?
        .execute(params![key.id, key.from_me])?;
    Ok(changed > 0)
}

pub(crate) fn set_media_path(conn: &Connection, key: &MessageKey, path: &Path) -> Result<()> {
    conn.prepare_cached(
        "UPDATE statuses SET media_local_path = ?3 \
         WHERE id = ?1 AND from_me = ?2 AND content_type = 1",
    )?
    .execute(params![key.id, key.from_me, path_to_sql(path)])?;
    Ok(())
}

pub(crate) fn delete(conn: &Connection, key: &MessageKey) -> Result<Option<StatusItem>> {
    let Some(item) = get(conn, key)? else {
        return Ok(None);
    };
    conn.prepare_cached("DELETE FROM statuses WHERE id = ?1 AND from_me = ?2")?
        .execute(params![key.id, key.from_me])?;
    Ok(Some(item))
}

/// Os salvos ficam.
pub(crate) fn purge(conn: &Connection, before: i64) -> Result<Vec<StatusItem>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM statuses WHERE timestamp <= ?1 AND saved = 0"
    ))?;
    let removed = stmt
        .query_map(params![before], item_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if !removed.is_empty() {
        conn.prepare_cached("DELETE FROM statuses WHERE timestamp <= ?1 AND saved = 0")?
            .execute(params![before])?;
    }
    Ok(removed)
}

pub(crate) fn set_muted(conn: &Connection, jid: &str, muted: bool) -> Result<()> {
    let sql = if muted {
        "INSERT OR IGNORE INTO status_mutes (jid) VALUES (?1)"
    } else {
        "DELETE FROM status_mutes WHERE jid = ?1"
    };
    conn.prepare_cached(sql)?.execute(params![jid])?;
    Ok(())
}

pub(crate) fn muted(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached("SELECT jid FROM status_mutes ORDER BY jid")?;
    let jids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(jids)
}

pub(crate) fn clear(conn: &Connection) -> Result<()> {
    conn.execute_batch("DELETE FROM statuses; DELETE FROM status_mutes;")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use emberzap_core::{ChatStore, MediaKind};

    use crate::SqliteChatStore;

    use super::*;

    fn key(id: &str, from_me: bool) -> MessageKey {
        MessageKey {
            chat: STATUS_BROADCAST.into(),
            id: id.into(),
            from_me,
        }
    }

    fn text(id: &str, ts: i64) -> StatusItem {
        StatusItem {
            key: key(id, false),
            sender: "5511988887777@s.whatsapp.net".into(),
            timestamp: ts,
            content: StatusContent::Text {
                text: "bom dia".into(),
                background_argb: Some(0xFF7E57C2),
                font: Some(3),
            },
            viewed: false,
        }
    }

    fn photo(id: &str, ts: i64) -> StatusItem {
        StatusItem {
            content: StatusContent::Media(Media {
                kind: MediaKind::Image,
                mime: "image/jpeg".into(),
                file_name: None,
                size: Some(u64::MAX),
                caption: Some("praia".into()),
                duration_secs: None,
                width: Some(1080),
                height: Some(1920),
                thumbnail: Some(vec![0xFF, 0xD8]),
                local_path: None,
                opaque: vec![1, 2, 3],
            }),
            ..text(id, ts)
        }
    }

    #[test]
    fn statuses_round_trip_and_keep_viewed_and_path() {
        let store = SqliteChatStore::open_in_memory().unwrap();
        assert!(store.upsert_status(&text("t1", 100)).unwrap());
        assert!(store.upsert_status(&photo("p1", 200)).unwrap());
        assert_eq!(
            store.get_status(&key("t1", false)).unwrap(),
            Some(text("t1", 100))
        );
        assert_eq!(
            store.get_status(&key("p1", false)).unwrap(),
            Some(photo("p1", 200))
        );
        // Chave de mensagem comum não acha status.
        let mut other = key("t1", false);
        other.chat = "5511@s.whatsapp.net".into();
        assert_eq!(store.get_status(&other).unwrap(), None);

        assert!(store.set_status_viewed(&key("p1", false)).unwrap());
        assert!(!store.set_status_viewed(&key("p1", false)).unwrap());
        store
            .set_status_media_path(&key("p1", false), Path::new(r"C:\m\p1.jpg"))
            .unwrap();
        // Reenvio (fila offline, histórico) não esquece o visto nem o arquivo.
        assert!(!store.upsert_status(&photo("p1", 200)).unwrap());
        let again = store.get_status(&key("p1", false)).unwrap().unwrap();
        assert!(again.viewed);
        assert_eq!(
            again.media().and_then(|m| m.local_path.clone()),
            Some(PathBuf::from(r"C:\m\p1.jpg"))
        );
        assert_eq!(again.media().and_then(|m| m.size), Some(u64::MAX));

        let ids: Vec<String> = store
            .list_statuses(150)
            .unwrap()
            .into_iter()
            .map(|i| i.key.id)
            .collect();
        assert_eq!(ids, ["p1"]);
        assert_eq!(store.list_statuses(0).unwrap().len(), 2);
    }

    #[test]
    fn saved_statuses_survive_the_purge() {
        let store = SqliteChatStore::open_in_memory().unwrap();
        for (id, ts) in [("a", 10), ("b", 20), ("c", 30)] {
            store.upsert_status(&text(id, ts)).unwrap();
        }
        store.set_status_saved(&key("a", false), true).unwrap();
        assert!(store.status_saved(&key("a", false)).unwrap());
        assert!(!store.status_saved(&key("b", false)).unwrap());
        let removed: Vec<String> = store
            .purge_statuses(20)
            .unwrap()
            .into_iter()
            .map(|i| i.key.id)
            .collect();
        assert_eq!(removed, ["b"]);
        let saved: Vec<String> = store
            .saved_statuses()
            .unwrap()
            .into_iter()
            .map(|i| i.key.id)
            .collect();
        assert_eq!(saved, ["a"]);
        // Regravar o status (chegou de novo) não desfaz o "salvo".
        store.upsert_status(&text("a", 10)).unwrap();
        assert!(store.status_saved(&key("a", false)).unwrap());
    }

    #[test]
    fn purge_delete_mute_and_clear() {
        let store = SqliteChatStore::open_in_memory().unwrap();
        for (id, ts) in [("a", 10), ("b", 20), ("c", 30)] {
            store.upsert_status(&text(id, ts)).unwrap();
        }
        let removed = store.purge_statuses(20).unwrap();
        assert_eq!(removed.len(), 2);
        assert_eq!(store.list_statuses(0).unwrap().len(), 1);
        assert!(store.purge_statuses(20).unwrap().is_empty());

        assert_eq!(
            store
                .delete_status(&key("c", false))
                .unwrap()
                .map(|i| i.key.id),
            Some("c".to_owned())
        );
        assert_eq!(store.delete_status(&key("c", false)).unwrap(), None);

        store.set_status_muted("x@s", true).unwrap();
        store.set_status_muted("x@s", true).unwrap();
        store.set_status_muted("y@s", true).unwrap();
        store.set_status_muted("y@s", false).unwrap();
        assert_eq!(store.muted_statuses().unwrap(), ["x@s"]);

        store.upsert_status(&text("d", 40)).unwrap();
        store.clear_all().unwrap();
        assert!(store.list_statuses(0).unwrap().is_empty());
        assert!(store.muted_statuses().unwrap().is_empty());
    }
}
