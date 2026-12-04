//! Histórico de ligações (tabela `calls`).

use anyhow::Result;
use emberzap_core::{CallDirection, CallOutcome, CallRecord};
use rusqlite::types::Type;
use rusqlite::{Connection, Row, params};

// Códigos que vão para o disco: não reordene.

fn direction_code(direction: CallDirection) -> i64 {
    match direction {
        CallDirection::Incoming => 0,
        CallDirection::Outgoing => 1,
    }
}

fn direction_from(code: i64) -> Option<CallDirection> {
    Some(match code {
        0 => CallDirection::Incoming,
        1 => CallDirection::Outgoing,
        _ => return None,
    })
}

fn outcome_code(outcome: CallOutcome) -> i64 {
    match outcome {
        CallOutcome::Answered => 0,
        CallOutcome::Missed => 1,
        CallOutcome::Declined => 2,
        CallOutcome::Unanswered => 3,
        CallOutcome::Elsewhere => 4,
    }
}

fn outcome_from(code: i64) -> Option<CallOutcome> {
    Some(match code {
        0 => CallOutcome::Answered,
        1 => CallOutcome::Missed,
        2 => CallOutcome::Declined,
        3 => CallOutcome::Unanswered,
        4 => CallOutcome::Elsewhere,
        _ => return None,
    })
}

fn bad_code(index: usize, code: i64) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        index,
        Type::Integer,
        format!("código desconhecido {code}").into(),
    )
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<CallRecord> {
    let direction: i64 = row.get(3)?;
    let outcome: i64 = row.get(4)?;
    Ok(CallRecord {
        id: row.get(0)?,
        peer: row.get(1)?,
        video: row.get(2)?,
        direction: direction_from(direction).ok_or_else(|| bad_code(3, direction))?,
        outcome: outcome_from(outcome).ok_or_else(|| bad_code(4, outcome))?,
        timestamp: row.get(5)?,
        duration_secs: row.get(6)?,
    })
}

pub(crate) fn upsert(conn: &Connection, record: &CallRecord) -> Result<()> {
    conn.prepare_cached(
        "INSERT OR REPLACE INTO calls \
         (id, peer, video, direction, outcome, timestamp, duration_secs) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?
    .execute(params![
        record.id,
        record.peer,
        record.video,
        direction_code(record.direction),
        outcome_code(record.outcome),
        record.timestamp,
        record.duration_secs,
    ])?;
    Ok(())
}

pub(crate) fn list(conn: &Connection, limit: usize) -> Result<Vec<CallRecord>> {
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let mut stmt = conn.prepare_cached(
        "SELECT id, peer, video, direction, outcome, timestamp, duration_secs \
         FROM calls ORDER BY timestamp DESC, id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn clear(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM calls", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use emberzap_core::ChatStore;

    use super::*;
    use crate::SqliteChatStore;

    fn record(id: &str, ts: i64, outcome: CallOutcome) -> CallRecord {
        CallRecord {
            id: id.to_owned(),
            peer: "5511999999999@s.whatsapp.net".to_owned(),
            video: false,
            direction: CallDirection::Incoming,
            outcome,
            timestamp: ts,
            duration_secs: None,
        }
    }

    #[test]
    fn calls_round_trip_newest_first() {
        let store = SqliteChatStore::open_in_memory().expect("store");
        store
            .upsert_call(&record("A", 10, CallOutcome::Missed))
            .expect("grava");
        let mut answered = record("B", 30, CallOutcome::Answered);
        answered.direction = CallDirection::Outgoing;
        answered.video = true;
        answered.duration_secs = Some(75);
        store.upsert_call(&answered).expect("grava");
        store
            .upsert_call(&record("C", 20, CallOutcome::Elsewhere))
            .expect("grava");
        let ids: Vec<String> = store
            .list_calls(10)
            .expect("lista")
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(ids, ["B", "C", "A"]);
        assert_eq!(store.list_calls(1).expect("lista"), [answered]);

        // Mesmo id substitui (ex.: tocou e depois foi recusada).
        store
            .upsert_call(&record("A", 10, CallOutcome::Declined))
            .expect("grava");
        let calls = store.list_calls(10).expect("lista");
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[2].outcome, CallOutcome::Declined);

        store.clear_calls().expect("limpa");
        assert!(store.list_calls(10).expect("lista").is_empty());
    }

    #[test]
    fn clear_all_forgets_calls() {
        let store = SqliteChatStore::open_in_memory().expect("store");
        store
            .upsert_call(&record("A", 10, CallOutcome::Missed))
            .expect("grava");
        store.clear_all().expect("limpa");
        assert!(store.list_calls(10).expect("lista").is_empty());
    }
}
