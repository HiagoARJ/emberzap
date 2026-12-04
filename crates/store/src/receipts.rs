//! Recibos por destinatário das mensagens enviadas pela conta ("Dados da mensagem": lida
//! por, entregue para). Sem chave estrangeira: o recibo pode chegar antes de a mensagem
//! enviada por outro aparelho da conta ser gravada.

use anyhow::Result;
use ferrozap_core::{MessageKey, MessageReceipt, MessageStatus};
use rusqlite::{Connection, params};

pub(crate) const MIGRATION: &str = r#"
CREATE TABLE receipts (
    chat         TEXT NOT NULL,
    id           TEXT NOT NULL,
    participant  TEXT NOT NULL,
    delivered_at INTEGER,
    read_at      INTEGER,
    played_at    INTEGER,
    PRIMARY KEY (chat, id, participant)
);
"#;

pub(crate) fn record(
    conn: &Connection,
    key: &MessageKey,
    participant: &str,
    status: MessageStatus,
    at: i64,
) -> Result<()> {
    // Lida implica entregue e reproduzida implica lida: cada etapa guarda o primeiro
    // horário que chegou, e as anteriores herdam o horário quando faltam.
    let (delivered, read, played) = match status {
        MessageStatus::Delivered => (Some(at), None, None),
        MessageStatus::Read => (Some(at), Some(at), None),
        MessageStatus::Played => (Some(at), Some(at), Some(at)),
        _ => return Ok(()),
    };
    conn.prepare_cached(
        "INSERT INTO receipts (chat, id, participant, delivered_at, read_at, played_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
         ON CONFLICT (chat, id, participant) DO UPDATE SET \
            delivered_at = COALESCE(receipts.delivered_at, excluded.delivered_at), \
            read_at = COALESCE(receipts.read_at, excluded.read_at), \
            played_at = COALESCE(receipts.played_at, excluded.played_at)",
    )?
    .execute(params![
        key.chat,
        key.id,
        participant,
        delivered,
        read,
        played
    ])?;
    Ok(())
}

pub(crate) fn list(conn: &Connection, key: &MessageKey) -> Result<Vec<MessageReceipt>> {
    let mut stmt = conn.prepare_cached(
        "SELECT participant, delivered_at, read_at, played_at FROM receipts \
         WHERE chat = ?1 AND id = ?2 ORDER BY COALESCE(read_at, delivered_at) DESC, participant",
    )?;
    let rows = stmt.query_map(params![key.chat, key.id], |row| {
        Ok(MessageReceipt {
            participant: row.get(0)?,
            delivered_at: row.get(1)?,
            read_at: row.get(2)?,
            played_at: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
