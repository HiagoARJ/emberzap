//! Mensagens fixadas no topo da conversa ("Fixar" do WhatsApp: até 3 por conversa, cada uma por
//! 24 horas, 7 dias ou 30 dias). Tabela própria, sem chave estrangeira: a fixação chega como
//! mensagem de protocolo e pode vir antes da mensagem fixada (histórico).

use anyhow::Result;
use emberzap_core::MessageKey;
use rusqlite::{Connection, params};

pub(crate) const MIGRATION: &str = r#"
CREATE TABLE pinned_messages (
    chat        TEXT NOT NULL,
    id          TEXT NOT NULL,
    from_me     INTEGER NOT NULL,
    -- Quando a fixação foi feita e até quando vale (segundos Unix).
    pinned_at   INTEGER NOT NULL,
    expires_at  INTEGER NOT NULL,
    PRIMARY KEY (chat, id, from_me)
);
"#;

/// O WhatsApp mostra no máximo três fixadas por conversa; a mais antiga sai.
const MAX_PER_CHAT: i64 = 3;

/// Fixa (`expires_at` = até quando) ou desafixa (`None`) a mensagem.
pub(crate) fn set(
    conn: &Connection,
    key: &MessageKey,
    pinned_at: i64,
    expires_at: Option<i64>,
) -> Result<()> {
    let Some(expires_at) = expires_at else {
        conn.prepare_cached(
            "DELETE FROM pinned_messages WHERE chat = ?1 AND id = ?2 AND from_me = ?3",
        )?
        .execute(params![key.chat, key.id, key.from_me])?;
        return Ok(());
    };
    conn.prepare_cached(
        "INSERT INTO pinned_messages (chat, id, from_me, pinned_at, expires_at) \
         VALUES (?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT (chat, id, from_me) DO UPDATE SET \
            pinned_at = excluded.pinned_at, expires_at = excluded.expires_at",
    )?
    .execute(params![
        key.chat,
        key.id,
        key.from_me,
        pinned_at,
        expires_at
    ])?;
    conn.prepare_cached(
        "DELETE FROM pinned_messages WHERE chat = ?1 AND rowid NOT IN ( \
            SELECT rowid FROM pinned_messages WHERE chat = ?1 \
            ORDER BY pinned_at DESC LIMIT ?2)",
    )?
    .execute(params![key.chat, MAX_PER_CHAT])?;
    Ok(())
}

/// Fixadas que ainda valem em `now`, da mais recente para a mais antiga, com o prazo.
pub(crate) fn list(conn: &Connection, chat: &str, now: i64) -> Result<Vec<(MessageKey, i64)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, from_me, expires_at FROM pinned_messages \
         WHERE chat = ?1 AND expires_at > ?2 ORDER BY pinned_at DESC",
    )?;
    let rows = stmt.query_map(params![chat, now], |row| {
        Ok((
            MessageKey {
                chat: chat.to_owned(),
                id: row.get(0)?,
                from_me: row.get(1)?,
            },
            row.get(2)?,
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
