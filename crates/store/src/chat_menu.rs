//! Marcas de mensagem (estrela, encaminhada) e listas de conversas.
//!
//! Ficam em tabelas próprias, sem chave estrangeira para `messages`/`chats`: a estrela e a
//! etiqueta chegam pelo app state e podem vir antes da mensagem ou da conversa (o histórico
//! é sincronizado depois). As consultas juntam com `messages` e ignoram o que sobrou.

use anyhow::Result;
use emberzap_core::{ChatListRecord, Message, MessageKey, MessageMarks};
use rusqlite::{Connection, params};

use super::{MESSAGE_COLUMNS, message_from_row};

pub(crate) const MIGRATION: &str = r#"
CREATE TABLE message_marks (
    chat          TEXT NOT NULL,
    id            TEXT NOT NULL,
    from_me       INTEGER NOT NULL,
    starred       INTEGER NOT NULL DEFAULT 0,
    -- forwardingScore do protocolo; NULL = não encaminhada.
    forward_score INTEGER,
    PRIMARY KEY (chat, id, from_me)
);
CREATE INDEX message_marks_starred ON message_marks (chat) WHERE starred = 1;

-- Etiquetas do app state (as "Listas" do WhatsApp são etiquetas do tipo CUSTOM).
CREATE TABLE chat_lists (
    id        TEXT PRIMARY KEY NOT NULL,
    name      TEXT NOT NULL DEFAULT '',
    color     INTEGER,
    list_type INTEGER NOT NULL DEFAULT 0,
    deleted   INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE chat_list_members (
    list_id TEXT NOT NULL,
    chat    TEXT NOT NULL,
    PRIMARY KEY (list_id, chat)
);
"#;

/// Teto de `list_starred`: a tela de favoritas não pagina.
const MAX_STARRED: i64 = 2000;

pub(crate) fn marks(conn: &Connection, chat: &str) -> Result<Vec<(MessageKey, MessageMarks)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, from_me, starred, forward_score FROM message_marks \
         WHERE chat = ?1 AND (starred = 1 OR forward_score IS NOT NULL)",
    )?;
    let rows = stmt.query_map(params![chat], |row| {
        Ok((
            MessageKey {
                chat: chat.to_owned(),
                id: row.get(0)?,
                from_me: row.get(1)?,
            },
            MessageMarks {
                starred: row.get(2)?,
                forward_score: row.get(3)?,
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub(crate) fn set_starred(conn: &Connection, key: &MessageKey, starred: bool) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO message_marks (chat, id, from_me, starred) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT (chat, id, from_me) DO UPDATE SET starred = excluded.starred",
    )?
    .execute(params![key.chat, key.id, key.from_me, starred])?;
    Ok(())
}

pub(crate) fn set_forwarded(conn: &Connection, key: &MessageKey, score: Option<u32>) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO message_marks (chat, id, from_me, forward_score) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT (chat, id, from_me) DO UPDATE SET forward_score = excluded.forward_score",
    )?
    .execute(params![key.chat, key.id, key.from_me, score])?;
    Ok(())
}

pub(crate) fn starred(conn: &Connection, chat: Option<&str>) -> Result<Vec<Message>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM messages \
         WHERE (chat, id, from_me) IN \
            (SELECT chat, id, from_me FROM message_marks \
             WHERE starred = 1 AND (?1 IS NULL OR chat = ?1)) \
         ORDER BY timestamp DESC, chat DESC, id DESC, from_me DESC LIMIT ?2"
    ))?;
    let rows = stmt
        .query_map(params![chat, MAX_STARRED], message_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(crate) fn upsert_list(conn: &Connection, record: &ChatListRecord) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO chat_lists (id, name, color, list_type, deleted) VALUES (?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, color = excluded.color, \
            list_type = excluded.list_type, deleted = excluded.deleted",
    )?
    .execute(params![
        record.id,
        record.name,
        record.color,
        record.list_type,
        record.deleted
    ])?;
    if record.deleted {
        // Como o WhatsApp Web: apagar a etiqueta solta as conversas dela.
        conn.prepare_cached("DELETE FROM chat_list_members WHERE list_id = ?1")?
            .execute(params![record.id])?;
    }
    Ok(())
}

pub(crate) fn lists(conn: &Connection) -> Result<Vec<ChatListRecord>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, name, color, list_type, deleted FROM chat_lists \
         ORDER BY CAST(id AS INTEGER), id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ChatListRecord {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?,
            list_type: row.get(3)?,
            deleted: row.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub(crate) fn set_member(
    conn: &Connection,
    list_id: &str,
    chat: &str,
    in_list: bool,
) -> Result<()> {
    if in_list {
        conn.prepare_cached(
            "INSERT OR IGNORE INTO chat_list_members (list_id, chat) VALUES (?1, ?2)",
        )?
        .execute(params![list_id, chat])?;
    } else {
        conn.prepare_cached("DELETE FROM chat_list_members WHERE list_id = ?1 AND chat = ?2")?
            .execute(params![list_id, chat])?;
    }
    Ok(())
}

pub(crate) fn members(conn: &Connection) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT m.list_id, m.chat FROM chat_list_members m \
         JOIN chat_lists l ON l.id = m.list_id AND l.deleted = 0 \
         ORDER BY m.list_id, m.chat",
    )?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// `merge_chat`: as marcas e as listas da conversa `from` passam para `into`.
pub(crate) fn merge(conn: &Connection, from: &str, into: &str) -> Result<()> {
    conn.prepare_cached(
        "INSERT OR IGNORE INTO message_marks (chat, id, from_me, starred, forward_score) \
         SELECT ?2, id, from_me, starred, forward_score FROM message_marks WHERE chat = ?1",
    )?
    .execute(params![from, into])?;
    conn.prepare_cached("DELETE FROM message_marks WHERE chat = ?1")?
        .execute(params![from])?;
    conn.prepare_cached(
        "INSERT OR IGNORE INTO chat_list_members (list_id, chat) \
         SELECT list_id, ?2 FROM chat_list_members WHERE chat = ?1",
    )?
    .execute(params![from, into])?;
    conn.prepare_cached("DELETE FROM chat_list_members WHERE chat = ?1")?
        .execute(params![from])?;
    Ok(())
}

pub(crate) fn clear(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "DELETE FROM message_marks; DELETE FROM chat_lists; DELETE FROM chat_list_members;",
    )?;
    Ok(())
}

/// Só para testes: a marca de uma mensagem.
#[cfg(test)]
pub(crate) fn mark(conn: &Connection, key: &MessageKey) -> Result<Option<MessageMarks>> {
    use rusqlite::OptionalExtension as _;
    Ok(conn
        .query_row(
            "SELECT starred, forward_score FROM message_marks \
             WHERE chat = ?1 AND id = ?2 AND from_me = ?3",
            params![key.chat, key.id, key.from_me],
            |row| {
                Ok(MessageMarks {
                    starred: row.get(0)?,
                    forward_score: row.get(1)?,
                })
            },
        )
        .optional()?)
}

#[cfg(test)]
mod tests {
    use emberzap_core::{ChatStore, MessageContent, MessageStatus};

    use super::*;
    use crate::SqliteChatStore;

    const ANA: &str = "5511977776666@s.whatsapp.net";
    const LID: &str = "123456@lid";

    fn message(chat: &str, id: &str, ts: i64) -> Message {
        Message {
            key: MessageKey {
                chat: chat.into(),
                id: id.into(),
                from_me: false,
            },
            sender: chat.into(),
            sender_name: None,
            timestamp: ts,
            content: MessageContent::Text(format!("texto {id}")),
            status: MessageStatus::Delivered,
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        }
    }

    #[test]
    fn stars_and_forwards_are_independent() {
        let store = SqliteChatStore::open_in_memory().unwrap();
        let m1 = message(ANA, "m1", 10);
        let m2 = message(ANA, "m2", 20);
        store.upsert_messages(&[m1.clone(), m2.clone()]).unwrap();

        store.set_message_forwarded(&m1.key, Some(0)).unwrap();
        store.set_message_starred(&m1.key, true).unwrap();
        // Estrela que chegou antes da mensagem (app state antes do histórico).
        let early = MessageKey {
            chat: ANA.into(),
            id: "m3".into(),
            from_me: false,
        };
        store.set_message_starred(&early, true).unwrap();

        let marks = store.message_marks(ANA).unwrap();
        assert_eq!(marks.len(), 2);
        let m1_marks = marks.iter().find(|(k, _)| *k == m1.key).unwrap().1;
        assert_eq!(
            m1_marks,
            MessageMarks {
                starred: true,
                forward_score: Some(0)
            }
        );
        assert_eq!(
            store
                .list_starred(None)
                .unwrap()
                .into_iter()
                .map(|m| m.key.id)
                .collect::<Vec<_>>(),
            vec!["m1"]
        );
        store.upsert_message(&message(ANA, "m3", 30)).unwrap();
        let ids: Vec<String> = store
            .list_starred(Some(ANA))
            .unwrap()
            .into_iter()
            .map(|m| m.key.id)
            .collect();
        assert_eq!(ids, ["m3", "m1"], "mais recente primeiro");
        assert!(
            store
                .list_starred(Some("outro@s.whatsapp.net"))
                .unwrap()
                .is_empty()
        );

        store.set_message_starred(&m1.key, false).unwrap();
        let conn = store.lock();
        assert_eq!(
            mark(&conn, &m1.key).unwrap(),
            Some(MessageMarks {
                starred: false,
                forward_score: Some(0)
            }),
            "tirar a estrela mantém o encaminhamento"
        );
    }

    #[test]
    fn lists_members_and_merge() {
        let store = SqliteChatStore::open_in_memory().unwrap();
        let list = |id: &str, deleted| ChatListRecord {
            id: id.into(),
            name: format!("Lista {id}"),
            color: Some(3),
            list_type: emberzap_core::chat_menu::LIST_TYPE_CUSTOM,
            deleted,
        };
        store.upsert_chat_list(&list("2", false)).unwrap();
        store.upsert_chat_list(&list("10", false)).unwrap();
        store.set_chat_in_list("2", ANA, true).unwrap();
        store.set_chat_in_list("2", ANA, true).unwrap();
        store.set_chat_in_list("10", LID, true).unwrap();
        // Associação de uma etiqueta ainda desconhecida não aparece.
        store.set_chat_in_list("99", ANA, true).unwrap();
        let ids: Vec<String> = store
            .list_chat_lists()
            .unwrap()
            .into_iter()
            .map(|l| l.id)
            .collect();
        assert_eq!(ids, ["2", "10"], "ordem numérica");
        assert_eq!(
            store.chat_list_members().unwrap(),
            vec![
                ("10".to_owned(), LID.to_owned()),
                ("2".to_owned(), ANA.to_owned())
            ]
        );

        store.upsert_message(&message(LID, "x", 1)).unwrap();
        store
            .set_message_starred(
                &MessageKey {
                    chat: LID.into(),
                    id: "x".into(),
                    from_me: false,
                },
                true,
            )
            .unwrap();
        store.merge_chat(LID, ANA).unwrap();
        assert_eq!(
            store.chat_list_members().unwrap(),
            vec![
                ("10".to_owned(), ANA.to_owned()),
                ("2".to_owned(), ANA.to_owned())
            ]
        );
        assert_eq!(store.list_starred(Some(ANA)).unwrap().len(), 1);

        store.upsert_chat_list(&list("2", true)).unwrap();
        assert_eq!(
            store.chat_list_members().unwrap(),
            vec![("10".to_owned(), ANA.to_owned())]
        );
        assert!(store.list_chat_lists().unwrap()[0].deleted);

        store.set_chat_in_list("10", ANA, false).unwrap();
        assert!(store.chat_list_members().unwrap().is_empty());

        store.clear_all().unwrap();
        assert!(store.list_chat_lists().unwrap().is_empty());
    }
}
