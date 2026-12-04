//! Prévias de link das mensagens de texto (`LinkPreview`). Tabela própria, sem chave
//! estrangeira, como as marcas: chega junto com a mensagem, mas o histórico pode regravar.

use std::path::{Path, PathBuf};

use anyhow::Result;
use ferrozap_core::{LinkPreview, MessageKey};
use rusqlite::{Connection, OptionalExtension, Row, params};

use super::path_to_sql;

pub(crate) const MIGRATION: &str = r#"
CREATE TABLE link_previews (
    chat        TEXT NOT NULL,
    id          TEXT NOT NULL,
    from_me     INTEGER NOT NULL,
    url         TEXT NOT NULL,
    title       TEXT,
    description TEXT,
    thumbnail   BLOB,
    -- Dados para baixar a imagem grande (o backend sabe ler); vazio = sem imagem grande.
    hq          BLOB NOT NULL DEFAULT x'',
    hq_path     TEXT,
    PRIMARY KEY (chat, id, from_me)
);
"#;

const COLUMNS: &str = "id, from_me, url, title, description, thumbnail, hq, hq_path";

fn from_row(row: &Row<'_>, chat: &str) -> rusqlite::Result<(MessageKey, LinkPreview)> {
    Ok((
        MessageKey {
            chat: chat.to_owned(),
            id: row.get(0)?,
            from_me: row.get(1)?,
        },
        LinkPreview {
            url: row.get(2)?,
            title: row.get(3)?,
            description: row.get(4)?,
            thumbnail: row.get(5)?,
            hq: row.get(6)?,
            hq_path: row.get::<_, Option<String>>(7)?.map(PathBuf::from),
        },
    ))
}

pub(crate) fn set(conn: &Connection, key: &MessageKey, p: &LinkPreview) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO link_previews (chat, id, from_me, url, title, description, thumbnail, hq, hq_path) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
         ON CONFLICT (chat, id, from_me) DO UPDATE SET \
            url = excluded.url, title = excluded.title, description = excluded.description, \
            thumbnail = COALESCE(excluded.thumbnail, link_previews.thumbnail), \
            hq = CASE WHEN length(excluded.hq) > 0 THEN excluded.hq ELSE link_previews.hq END, \
            hq_path = COALESCE(link_previews.hq_path, excluded.hq_path)",
    )?
    .execute(params![
        key.chat,
        key.id,
        key.from_me,
        p.url,
        p.title,
        p.description,
        p.thumbnail,
        p.hq,
        p.hq_path.as_deref().map(path_to_sql),
    ])?;
    Ok(())
}

pub(crate) fn list(conn: &Connection, chat: &str) -> Result<Vec<(MessageKey, LinkPreview)>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM link_previews WHERE chat = ?1"
    ))?;
    let rows = stmt.query_map(params![chat], |row| from_row(row, chat))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub(crate) fn get(conn: &Connection, key: &MessageKey) -> Result<Option<LinkPreview>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLUMNS} FROM link_previews WHERE chat = ?1 AND id = ?2 AND from_me = ?3"
        ))?
        .query_row(params![key.chat, key.id, key.from_me], |row| {
            from_row(row, &key.chat)
        })
        .optional()?
        .map(|(_, p)| p))
}

pub(crate) fn set_path(conn: &Connection, key: &MessageKey, path: &Path) -> Result<()> {
    conn.prepare_cached(
        "UPDATE link_previews SET hq_path = ?4 WHERE chat = ?1 AND id = ?2 AND from_me = ?3",
    )?
    .execute(params![key.chat, key.id, key.from_me, path_to_sql(path)])?;
    Ok(())
}
