//! Armazenamento local de conversas em SQLite.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result, bail};
use emberzap_core::store::effective_sort;
use emberzap_core::{
    Chat, ChatKind, ChatOverview, ChatPatch, ChatStore, Contact, GalleryQuery, GallerySort,
    GalleryTab, Media, MediaKind, Message, MessageContent, MessageKey, MessageStatus, Quoted,
    Reaction, first_url,
};
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, named_params, params};

mod calls;
mod chat_menu;
mod hd_media;
mod link_preview;
mod media_ops;
mod pins;
mod receipts;
mod status;
mod storage;
#[cfg(test)]
mod tests;

/// Cada entrada leva o banco da versão `índice` para `índice + 1`
/// (`PRAGMA user_version`). Nunca edite uma entrada já publicada: acrescente.
const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE chats (
    jid          TEXT PRIMARY KEY NOT NULL,
    kind         INTEGER NOT NULL,
    name         TEXT,
    last_ts      INTEGER NOT NULL DEFAULT 0,
    last_preview TEXT,
    unread       INTEGER NOT NULL DEFAULT 0,
    archived     INTEGER NOT NULL DEFAULT 0,
    pinned       INTEGER NOT NULL DEFAULT 0,
    muted_until  INTEGER
);

CREATE TABLE messages (
    chat             TEXT NOT NULL REFERENCES chats(jid) ON DELETE CASCADE,
    id               TEXT NOT NULL,
    from_me          INTEGER NOT NULL,
    sender           TEXT NOT NULL,
    sender_name      TEXT,
    timestamp        INTEGER NOT NULL,
    status           INTEGER NOT NULL,
    edited           INTEGER NOT NULL DEFAULT 0,
    quoted_id        TEXT,
    quoted_sender    TEXT,
    quoted_preview   TEXT,
    content_type     INTEGER NOT NULL DEFAULT 0,
    body             TEXT,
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
    latitude         REAL,
    longitude        REAL,
    location_name    TEXT,
    contact_name     TEXT,
    contact_vcard    TEXT,
    PRIMARY KEY (chat, id, from_me)
);

-- Inclui from_me para cobrir a ordem total da paginação sem ordenação extra.
CREATE INDEX messages_by_time ON messages (chat, timestamp, id, from_me);

CREATE TABLE reactions (
    chat    TEXT NOT NULL,
    msg_id  TEXT NOT NULL,
    from_me INTEGER NOT NULL,
    sender  TEXT NOT NULL,
    emoji   TEXT NOT NULL,
    ts      INTEGER NOT NULL,
    PRIMARY KEY (chat, msg_id, from_me, sender),
    FOREIGN KEY (chat, msg_id, from_me)
        REFERENCES messages (chat, id, from_me) ON DELETE CASCADE
);

CREATE TABLE contacts (
    jid         TEXT PRIMARY KEY NOT NULL,
    name        TEXT,
    push_name   TEXT,
    avatar_path TEXT
);
"#,
    r#"
-- Duração das mensagens temporárias em segundos; NULL = desligadas.
ALTER TABLE chats ADD COLUMN ephemeral_secs INTEGER;
"#,
    r#"
-- Galeria: só mensagens com mídia (content_type = 1), na ordem total da paginação, para
-- todas as conversas e para uma só. Parciais para não pesar nas mensagens de texto.
CREATE INDEX messages_media_by_time ON messages (timestamp, chat, id, from_me)
    WHERE content_type = 1;
CREATE INDEX messages_media_by_chat ON messages (chat, timestamp, id, from_me)
    WHERE content_type = 1;
"#,
    r#"
-- Histórico de ligações; `id` é o call-id do protocolo.
CREATE TABLE calls (
    id            TEXT PRIMARY KEY NOT NULL,
    peer          TEXT NOT NULL,
    video         INTEGER NOT NULL DEFAULT 0,
    direction     INTEGER NOT NULL,
    outcome       INTEGER NOT NULL,
    timestamp     INTEGER NOT NULL,
    duration_secs INTEGER
);
CREATE INDEX calls_by_time ON calls (timestamp, id);
"#,
    // Versão 5: status (24 h) e status silenciados.
    status::MIGRATION,
    // Versão 6: estrela, encaminhada e listas de conversas.
    chat_menu::MIGRATION,
    // Versão 7: recibos por destinatário ("Dados da mensagem").
    receipts::MIGRATION,
    // Versão 8: foto/vídeo normal + HD gravados como duas mensagens viram uma (a HD).
    hd_media::MIGRATION,
    // Versão 9: prévias de link (cartão com imagem, título e descrição).
    link_preview::MIGRATION,
    // Versão 10: conversa de origem da citação, quando ela é de outra conversa (resposta em
    // particular a uma mensagem de grupo, resposta a status). NULL = a própria conversa.
    "ALTER TABLE messages ADD COLUMN quoted_chat TEXT;",
    // Versão 11: mensagens fixadas no topo da conversa.
    pins::MIGRATION,
    // Versão 12: mídia organizada em pastas (comunidades, SHA-256 dos arquivos, status salvos).
    storage::MIGRATION,
];

const CHAT_COLUMNS: &str =
    "jid, kind, name, last_ts, last_preview, unread, archived, pinned, muted_until";

const MESSAGE_COLUMNS: &str = "chat, id, from_me, sender, sender_name, timestamp, status, edited, \
     quoted_id, quoted_sender, quoted_preview, quoted_chat, content_type, body, media_kind, media_mime, \
     media_file_name, media_size, media_caption, media_duration, media_width, media_height, \
     media_thumbnail, media_local_path, media_opaque, latitude, longitude, location_name, \
     contact_name, contact_vcard";

const CONTENT_TEXT: i64 = 0;
const CONTENT_MEDIA: i64 = 1;
const CONTENT_LOCATION: i64 = 2;
const CONTENT_CONTACT_CARD: i64 = 3;
const CONTENT_REVOKED: i64 = 4;
const CONTENT_SYSTEM: i64 = 5;
const CONTENT_UNSUPPORTED: i64 = 6;

pub struct SqliteChatStore {
    conn: Mutex<Connection>,
}

/// Colunas que guardam caminho absoluto de arquivo (mídia, foto de perfil, imagem de link).
const PATH_COLUMNS: [(&str, &str); 4] = [
    ("messages", "media_local_path"),
    ("statuses", "media_local_path"),
    ("contacts", "avatar_path"),
    ("link_previews", "hq_path"),
];

/// A pasta de dados mudou de lugar: troca o prefixo `from` por `to` nos caminhos gravados no
/// banco `db` (com `\` ou `/` logo depois do prefixo). Devolve quantas linhas mudaram.
pub fn rebase_paths(db: &Path, from: &str, to: &str) -> Result<usize> {
    let conn = Connection::open(db).with_context(|| format!("abrindo {}", db.display()))?;
    let mut changed = 0;
    for (table, column) in PATH_COLUMNS {
        let exists: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
            params![table, column],
            |row| row.get(0),
        )?;
        if !exists {
            continue;
        }
        for sep in ["\\", "/"] {
            let prefix = format!("{from}{sep}");
            changed += conn.execute(
                &format!(
                    "UPDATE {table} SET {column} = ?2 || substr({column}, length(?1) + 1) \
                     WHERE substr({column}, 1, length(?1)) = ?1"
                ),
                params![prefix, format!("{to}{sep}")],
            )?;
        }
    }
    Ok(changed)
}

impl SqliteChatStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("criando o diretório {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("abrindo o banco {}", path.display()))?;
        Self::from_connection(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(mut conn: Connection) -> Result<Self> {
        // `journal_mode` devolve uma linha com o modo resultante, então não
        // pode ir por `execute`; em memória o SQLite responde "memory".
        let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        log::debug!("journal_mode do banco de conversas: {mode}");
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrate(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // Um pânico em outra thread não deixa a conexão inconsistente: toda
        // escrita composta roda em transação, desfeita no drop.
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with_tx<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let current = usize::try_from(version).context("user_version negativo")?;
    if current > MIGRATIONS.len() {
        bail!(
            "o banco está na versão {current}, mais nova que a suportada ({})",
            MIGRATIONS.len()
        );
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)
            .with_context(|| format!("migração {} do banco de conversas", index + 1))?;
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Códigos dos enums. Os números vão para o disco: não reordene.

fn chat_kind_code(kind: ChatKind) -> i64 {
    match kind {
        ChatKind::Direct => 0,
        ChatKind::Group => 1,
        ChatKind::Newsletter => 2,
        ChatKind::Broadcast => 3,
    }
}

fn chat_kind_from(code: i64) -> rusqlite::Result<ChatKind> {
    Ok(match code {
        0 => ChatKind::Direct,
        1 => ChatKind::Group,
        2 => ChatKind::Newsletter,
        3 => ChatKind::Broadcast,
        _ => return Err(bad_code("chats.kind", code)),
    })
}

/// A ordem numérica acompanha a de `MessageStatus`, o que permite comparar
/// status direto no SQL.
fn status_code(status: MessageStatus) -> i64 {
    match status {
        MessageStatus::Failed => 0,
        MessageStatus::Pending => 1,
        MessageStatus::Sent => 2,
        MessageStatus::Delivered => 3,
        MessageStatus::Read => 4,
        MessageStatus::Played => 5,
    }
}

fn status_from(code: i64) -> rusqlite::Result<MessageStatus> {
    Ok(match code {
        0 => MessageStatus::Failed,
        1 => MessageStatus::Pending,
        2 => MessageStatus::Sent,
        3 => MessageStatus::Delivered,
        4 => MessageStatus::Read,
        5 => MessageStatus::Played,
        _ => return Err(bad_code("messages.status", code)),
    })
}

fn media_kind_code(kind: MediaKind) -> i64 {
    match kind {
        MediaKind::Image => 0,
        MediaKind::Video => 1,
        MediaKind::Gif => 2,
        MediaKind::Audio => 3,
        MediaKind::Voice => 4,
        MediaKind::Document => 5,
        MediaKind::Sticker => 6,
    }
}

fn media_kind_from(code: i64) -> rusqlite::Result<MediaKind> {
    Ok(match code {
        0 => MediaKind::Image,
        1 => MediaKind::Video,
        2 => MediaKind::Gif,
        3 => MediaKind::Audio,
        4 => MediaKind::Voice,
        5 => MediaKind::Document,
        6 => MediaKind::Sticker,
        _ => return Err(bad_code("messages.media_kind", code)),
    })
}

fn bad_code(column: &str, code: i64) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        0,
        Type::Integer,
        format!("valor desconhecido em {column}: {code}").into(),
    )
}

fn path_to_sql(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

// ---------------------------------------------------------------------------
// Linhas → modelo

fn chat_from_row(row: &Row<'_>) -> rusqlite::Result<Chat> {
    Ok(Chat {
        jid: row.get("jid")?,
        kind: chat_kind_from(row.get("kind")?)?,
        name: row.get("name")?,
        last_ts: row.get("last_ts")?,
        last_preview: row.get("last_preview")?,
        unread: row.get("unread")?,
        archived: row.get("archived")?,
        pinned: row.get("pinned")?,
        muted_until: row.get("muted_until")?,
    })
}

fn contact_from_row(row: &Row<'_>) -> rusqlite::Result<Contact> {
    Ok(Contact {
        jid: row.get("jid")?,
        name: row.get("name")?,
        push_name: row.get("push_name")?,
        avatar_path: row
            .get::<_, Option<String>>("avatar_path")?
            .map(PathBuf::from),
    })
}

fn text_or_empty(row: &Row<'_>, column: &str) -> rusqlite::Result<String> {
    Ok(row.get::<_, Option<String>>(column)?.unwrap_or_default())
}

fn content_from_row(row: &Row<'_>) -> rusqlite::Result<MessageContent> {
    let content_type: i64 = row.get("content_type")?;
    Ok(match content_type {
        CONTENT_TEXT => MessageContent::Text(text_or_empty(row, "body")?),
        CONTENT_MEDIA => MessageContent::Media(Media {
            kind: media_kind_from(row.get::<_, Option<i64>>("media_kind")?.unwrap_or(-1))?,
            mime: text_or_empty(row, "media_mime")?,
            file_name: row.get("media_file_name")?,
            // Gravado como i64 com os mesmos bits; ver `ContentRow::new`.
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
        CONTENT_LOCATION => MessageContent::Location {
            // O SQLite grava NaN como NULL; devolvemos NaN em vez de falhar.
            latitude: row.get::<_, Option<f64>>("latitude")?.unwrap_or(f64::NAN),
            longitude: row.get::<_, Option<f64>>("longitude")?.unwrap_or(f64::NAN),
            name: row.get("location_name")?,
        },
        CONTENT_CONTACT_CARD => MessageContent::ContactCard {
            display_name: text_or_empty(row, "contact_name")?,
            vcard: text_or_empty(row, "contact_vcard")?,
        },
        CONTENT_REVOKED => MessageContent::Revoked,
        CONTENT_SYSTEM => MessageContent::System(text_or_empty(row, "body")?),
        CONTENT_UNSUPPORTED => MessageContent::Unsupported(text_or_empty(row, "body")?),
        other => return Err(bad_code("messages.content_type", other)),
    })
}

/// Monta a mensagem sem as reações, que vivem em outra tabela.
fn message_from_row(row: &Row<'_>) -> rusqlite::Result<Message> {
    let quoted = match row.get::<_, Option<String>>("quoted_id")? {
        Some(id) => Some(Quoted {
            id,
            sender: text_or_empty(row, "quoted_sender")?,
            preview: text_or_empty(row, "quoted_preview")?,
            chat: row.get("quoted_chat")?,
        }),
        None => None,
    };
    Ok(Message {
        key: MessageKey {
            chat: row.get("chat")?,
            id: row.get("id")?,
            from_me: row.get("from_me")?,
        },
        sender: row.get("sender")?,
        sender_name: row.get("sender_name")?,
        timestamp: row.get("timestamp")?,
        content: content_from_row(row)?,
        status: status_from(row.get("status")?)?,
        quoted,
        reactions: Vec::new(),
        edited: row.get("edited")?,
    })
}

fn load_reactions(conn: &Connection, key: &MessageKey) -> Result<Vec<Reaction>> {
    let mut stmt = conn.prepare_cached(
        "SELECT sender, emoji, ts FROM reactions \
         WHERE chat = ?1 AND msg_id = ?2 AND from_me = ?3 ORDER BY ts, sender",
    )?;
    let rows = stmt.query_map(params![key.chat, key.id, key.from_me], |row| {
        Ok(Reaction {
            sender: row.get(0)?,
            emoji: row.get(1)?,
            ts: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

// ---------------------------------------------------------------------------
// Modelo → colunas

/// `MessageContent` achatado nas colunas de conteúdo de `messages`.
#[derive(Default)]
struct ContentRow<'a> {
    content_type: i64,
    body: Option<&'a str>,
    media_kind: Option<i64>,
    media_mime: Option<&'a str>,
    media_file_name: Option<&'a str>,
    media_size: Option<i64>,
    media_caption: Option<&'a str>,
    media_duration: Option<u32>,
    media_width: Option<u32>,
    media_height: Option<u32>,
    media_thumbnail: Option<&'a [u8]>,
    media_local_path: Option<String>,
    media_opaque: Option<&'a [u8]>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    location_name: Option<&'a str>,
    contact_name: Option<&'a str>,
    contact_vcard: Option<&'a str>,
}

impl<'a> ContentRow<'a> {
    fn new(content: &'a MessageContent) -> Self {
        match content {
            MessageContent::Text(text) => Self {
                content_type: CONTENT_TEXT,
                body: Some(text),
                ..Self::default()
            },
            MessageContent::Media(media) => Self {
                content_type: CONTENT_MEDIA,
                media_kind: Some(media_kind_code(media.kind)),
                media_mime: Some(&media.mime),
                media_file_name: media.file_name.as_deref(),
                // O SQLite só tem inteiro de 64 bits com sinal; a conversão
                // bit a bit volta sem perda na leitura.
                media_size: media.size.map(|size| size as i64),
                media_caption: media.caption.as_deref(),
                media_duration: media.duration_secs,
                media_width: media.width,
                media_height: media.height,
                media_thumbnail: media.thumbnail.as_deref(),
                media_local_path: media.local_path.as_deref().map(path_to_sql),
                media_opaque: Some(&media.opaque),
                ..Self::default()
            },
            MessageContent::Location {
                latitude,
                longitude,
                name,
            } => Self {
                content_type: CONTENT_LOCATION,
                latitude: Some(*latitude),
                longitude: Some(*longitude),
                location_name: name.as_deref(),
                ..Self::default()
            },
            MessageContent::ContactCard {
                display_name,
                vcard,
            } => Self {
                content_type: CONTENT_CONTACT_CARD,
                contact_name: Some(display_name),
                contact_vcard: Some(vcard),
                ..Self::default()
            },
            MessageContent::Revoked => Self {
                content_type: CONTENT_REVOKED,
                ..Self::default()
            },
            MessageContent::System(text) => Self {
                content_type: CONTENT_SYSTEM,
                body: Some(text),
                ..Self::default()
            },
            MessageContent::Unsupported(what) => Self {
                content_type: CONTENT_UNSUPPORTED,
                body: Some(what),
                ..Self::default()
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Operações internas (rodam dentro de uma transação do chamador)

fn ensure_chat(conn: &Connection, jid: &str) -> Result<()> {
    conn.prepare_cached("INSERT OR IGNORE INTO chats (jid, kind) VALUES (?1, ?2)")?
        .execute(params![jid, chat_kind_code(ChatKind::from_jid(jid))])?;
    Ok(())
}

fn message_exists(conn: &Connection, key: &MessageKey) -> Result<bool> {
    Ok(conn
        .prepare_cached("SELECT 1 FROM messages WHERE chat = ?1 AND id = ?2 AND from_me = ?3")?
        .exists(params![key.chat, key.id, key.from_me])?)
}

/// Grava as colunas de conteúdo. Enquanto o conteúdo continuar sendo mídia, o
/// `local_path` já gravado vence o que vier no novo conteúdo: reenvios do
/// history sync chegam sem caminho e não podem esquecer o arquivo baixado.
/// Retorna quantas linhas foram alteradas (0 se a mensagem não existe).
fn write_content(
    conn: &Connection,
    key: &MessageKey,
    content: &MessageContent,
    edited: Option<bool>,
) -> Result<usize> {
    let row = ContentRow::new(content);
    let changed = conn
        .prepare_cached(
            "UPDATE messages SET \
                content_type = :content_type, \
                body = :body, \
                media_kind = :media_kind, \
                media_mime = :media_mime, \
                media_file_name = :media_file_name, \
                media_size = :media_size, \
                media_caption = :media_caption, \
                media_duration = :media_duration, \
                media_width = :media_width, \
                media_height = :media_height, \
                media_thumbnail = CASE WHEN :content_type = 1 \
                    THEN COALESCE(:media_thumbnail, media_thumbnail) ELSE NULL END, \
                media_local_path = CASE WHEN :content_type = 1 \
                    THEN COALESCE(media_local_path, :media_local_path) ELSE NULL END, \
                media_opaque = :media_opaque, \
                latitude = :latitude, \
                longitude = :longitude, \
                location_name = :location_name, \
                contact_name = :contact_name, \
                contact_vcard = :contact_vcard, \
                edited = COALESCE(:edited, edited) \
             WHERE chat = :chat AND id = :id AND from_me = :from_me",
        )?
        .execute(named_params! {
            ":content_type": row.content_type,
            ":body": row.body,
            ":media_kind": row.media_kind,
            ":media_mime": row.media_mime,
            ":media_file_name": row.media_file_name,
            ":media_size": row.media_size,
            ":media_caption": row.media_caption,
            ":media_duration": row.media_duration,
            ":media_width": row.media_width,
            ":media_height": row.media_height,
            ":media_thumbnail": row.media_thumbnail,
            ":media_local_path": row.media_local_path,
            ":media_opaque": row.media_opaque,
            ":latitude": row.latitude,
            ":longitude": row.longitude,
            ":location_name": row.location_name,
            ":contact_name": row.contact_name,
            ":contact_vcard": row.contact_vcard,
            ":edited": edited,
            ":chat": key.chat,
            ":id": key.id,
            ":from_me": key.from_me,
        })?;
    Ok(changed)
}

/// Insere ou substitui a mensagem sem tocar no resumo do chat; quem chama
/// decide quando rodar [`refresh_chat_summary`].
fn upsert_message_row(conn: &Connection, message: &Message) -> Result<bool> {
    let key = &message.key;
    ensure_chat(conn, &key.chat)?;

    let quoted = message.quoted.as_ref();
    let meta = named_params! {
        ":chat": key.chat,
        ":id": key.id,
        ":from_me": key.from_me,
        ":sender": message.sender,
        ":sender_name": message.sender_name,
        ":timestamp": message.timestamp,
        ":status": status_code(message.status),
        ":edited": message.edited,
        ":quoted_id": quoted.map(|q| q.id.as_str()),
        ":quoted_sender": quoted.map(|q| q.sender.as_str()),
        ":quoted_preview": quoted.map(|q| q.preview.as_str()),
        ":quoted_chat": quoted.and_then(|q| q.chat.as_deref()),
    };

    let is_new = !message_exists(conn, key)?;
    if is_new {
        conn.prepare_cached(
            "INSERT INTO messages (chat, id, from_me, sender, sender_name, timestamp, status, \
                edited, quoted_id, quoted_sender, quoted_preview, quoted_chat) \
             VALUES (:chat, :id, :from_me, :sender, :sender_name, :timestamp, :status, \
                :edited, :quoted_id, :quoted_sender, :quoted_preview, :quoted_chat)",
        )?
        .execute(meta)?;
    } else {
        // Um reenvio da mesma mensagem (history sync, retransmissão) pode
        // trazer um status mais antigo que o já confirmado; vale aqui a mesma
        // regra de não-regressão de `set_message_status`.
        conn.prepare_cached(
            "UPDATE messages SET \
                sender = :sender, \
                sender_name = :sender_name, \
                timestamp = :timestamp, \
                status = CASE WHEN :status > status OR (status = 1 AND :status = 0) \
                    THEN :status ELSE status END, \
                edited = :edited, \
                quoted_id = :quoted_id, \
                quoted_sender = :quoted_sender, \
                quoted_preview = :quoted_preview, \
                quoted_chat = :quoted_chat \
             WHERE chat = :chat AND id = :id AND from_me = :from_me",
        )?
        .execute(meta)?;
    }
    write_content(conn, key, &message.content, None)?;

    // As reações já gravadas ficam; as que vieram junto entram, e só vencem
    // uma existente do mesmo remetente se forem mais novas.
    if !message.reactions.is_empty() {
        let mut stmt = conn.prepare_cached(
            "INSERT INTO reactions (chat, msg_id, from_me, sender, emoji, ts) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
             ON CONFLICT (chat, msg_id, from_me, sender) DO UPDATE \
                SET emoji = excluded.emoji, ts = excluded.ts \
                WHERE excluded.ts > reactions.ts",
        )?;
        for reaction in message.reactions.iter().filter(|r| !r.emoji.is_empty()) {
            stmt.execute(params![
                key.chat,
                key.id,
                key.from_me,
                reaction.sender,
                reaction.emoji,
                reaction.ts
            ])?;
        }
    }
    Ok(is_new)
}

/// Recalcula `last_ts`/`last_preview` a partir da mensagem mais recente do
/// chat. Recalcular (em vez de comparar com o `last_ts` gravado) cobre de uma
/// vez mensagem nova, edição, revogação e mudança de timestamp num reenvio.
fn refresh_chat_summary(conn: &Connection, chat: &str) -> Result<()> {
    let latest = conn
        .prepare_cached(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM messages WHERE chat = ?1 \
             ORDER BY timestamp DESC, id DESC, from_me DESC LIMIT 1"
        ))?
        .query_row(params![chat], message_from_row)
        .optional()?;
    let (last_ts, last_preview) = match latest {
        Some(message) => (message.timestamp, Some(message.content.preview())),
        None => (0, None),
    };
    conn.prepare_cached("UPDATE chats SET last_ts = ?2, last_preview = ?3 WHERE jid = ?1")?
        .execute(params![chat, last_ts, last_preview])?;
    Ok(())
}

/// `MESSAGE_COLUMNS` com `chat`, `sender` e `quoted_sender` trocados de
/// `:from` para `:into`, para copiar as linhas de uma conversa para outra.
fn merge_select_list() -> String {
    MESSAGE_COLUMNS
        .split(',')
        .map(str::trim)
        .map(|column| match column {
            "chat" => ":into".to_owned(),
            "sender" | "quoted_sender" => {
                format!("CASE WHEN {column} = :from THEN :into ELSE {column} END")
            }
            other => other.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn get_message_in(conn: &Connection, key: &MessageKey) -> Result<Option<Message>> {
    let message = conn
        .prepare_cached(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM messages WHERE chat = ?1 AND id = ?2 AND from_me = ?3"
        ))?
        .query_row(params![key.chat, key.id, key.from_me], message_from_row)
        .optional()?;
    match message {
        Some(mut message) => {
            message.reactions = load_reactions(conn, key)?;
            Ok(Some(message))
        }
        None => Ok(None),
    }
}

/// `MESSAGE_COLUMNS` com o prefixo `prefix.` e sem miniatura nem dados opacos (NULL), para
/// listas que não desenham a mídia e não podem carregar milhares de miniaturas.
fn light_message_columns(prefix: &str) -> String {
    MESSAGE_COLUMNS
        .split(',')
        .map(str::trim)
        .map(|column| match column {
            "media_thumbnail" | "media_opaque" => format!("NULL AS {column}"),
            other => format!("{prefix}.{other} AS {other}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `LIKE` com `%`, `_` e `\` do texto procurado escapados.
fn like_pattern(text: &str) -> String {
    let mut pattern = String::with_capacity(text.len() + 2);
    pattern.push('%');
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

/// Ponto de partida de uma página da galeria, lido da mensagem do cursor.
struct GalleryCursor {
    size: i64,
    timestamp: i64,
    chat: String,
    id: String,
    from_me: bool,
}

fn gallery_page(
    conn: &Connection,
    query: &GalleryQuery,
    cursor: Option<&GalleryCursor>,
    limit: i64,
) -> Result<Vec<Message>> {
    let sort = effective_sort(query);
    let mut sql = format!("SELECT {MESSAGE_COLUMNS} FROM messages WHERE ");
    sql.push_str(match query.tab {
        GalleryTab::Media => "content_type = 1 AND media_kind IN (0, 1, 2, 6)",
        GalleryTab::Documents => "content_type = 1 AND media_kind = 5",
        // Pré-filtro barato; `first_url` decide de verdade depois.
        GalleryTab::Links => {
            "content_type = 0 AND (body LIKE '%http://%' OR body LIKE '%https://%' \
             OR body LIKE '%www.%')"
        }
    });
    if query.chat.is_some() {
        sql.push_str(" AND chat = :chat");
    }
    let search = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(like_pattern);
    if search.is_some() {
        sql.push_str(
            " AND (media_caption LIKE :search ESCAPE '\\' \
             OR media_file_name LIKE :search ESCAPE '\\' \
             OR (content_type = 0 AND body LIKE :search ESCAPE '\\') \
             OR sender_name LIKE :search ESCAPE '\\' \
             OR sender IN (SELECT jid FROM contacts WHERE name LIKE :search ESCAPE '\\' \
                OR push_name LIKE :search ESCAPE '\\'))",
        );
    }
    let (key, order) = match sort {
        GallerySort::Newest => (
            "(timestamp, chat, id, from_me) < (:ts, :c_chat, :c_id, :c_from_me)",
            "timestamp DESC, chat DESC, id DESC, from_me DESC",
        ),
        GallerySort::Oldest => (
            "(timestamp, chat, id, from_me) > (:ts, :c_chat, :c_id, :c_from_me)",
            "timestamp, chat, id, from_me",
        ),
        GallerySort::Largest => (
            "(COALESCE(media_size, 0), timestamp, chat, id, from_me) \
             < (:size, :ts, :c_chat, :c_id, :c_from_me)",
            "COALESCE(media_size, 0) DESC, timestamp DESC, chat DESC, id DESC, from_me DESC",
        ),
    };
    if cursor.is_some() {
        let _ = write!(sql, " AND {key}");
    }
    let _ = write!(sql, " ORDER BY {order} LIMIT :limit");

    let mut stmt = conn.prepare_cached(&sql)?;
    let mut params: Vec<(&str, &dyn rusqlite::ToSql)> = vec![(":limit", &limit)];
    if let Some(chat) = &query.chat {
        params.push((":chat", chat));
    }
    if let Some(search) = &search {
        params.push((":search", search));
    }
    if let Some(cursor) = cursor {
        params.push((":ts", &cursor.timestamp));
        params.push((":c_chat", &cursor.chat));
        params.push((":c_id", &cursor.id));
        params.push((":c_from_me", &cursor.from_me));
        if sort == GallerySort::Largest {
            params.push((":size", &cursor.size));
        }
    }
    let rows = stmt
        .query_map(params.as_slice(), message_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn gallery_cursor_of(message: &Message) -> GalleryCursor {
    let size = match &message.content {
        // Mesma conversão bit a bit da gravação (`ContentRow::new`).
        MessageContent::Media(media) => media.size.map_or(0, |s| s as i64),
        _ => 0,
    };
    GalleryCursor {
        size,
        timestamp: message.timestamp,
        chat: message.key.chat.clone(),
        id: message.key.id.clone(),
        from_me: message.key.from_me,
    }
}

// ---------------------------------------------------------------------------

impl ChatStore for SqliteChatStore {
    fn patch_chat(&self, jid: &str, patch: &ChatPatch) -> Result<()> {
        self.with_tx(|conn| {
            ensure_chat(conn, jid)?;
            conn.prepare_cached(
                "UPDATE chats SET \
                    name = COALESCE(:name, name), \
                    unread = COALESCE(:unread, unread), \
                    archived = COALESCE(:archived, archived), \
                    pinned = COALESCE(:pinned, pinned), \
                    muted_until = CASE WHEN :set_muted THEN :muted_until ELSE muted_until END \
                 WHERE jid = :jid",
            )?
            .execute(named_params! {
                ":name": patch.name,
                ":unread": patch.unread,
                ":archived": patch.archived,
                ":pinned": patch.pinned,
                ":set_muted": patch.muted_until.is_some(),
                ":muted_until": patch.muted_until.flatten(),
                ":jid": jid,
            })?;
            Ok(())
        })
    }

    fn get_chat(&self, jid: &str) -> Result<Option<Chat>> {
        let conn = self.lock();
        let chat = conn
            .prepare_cached(&format!("SELECT {CHAT_COLUMNS} FROM chats WHERE jid = ?1"))?
            .query_row(params![jid], chat_from_row)
            .optional()?;
        Ok(chat)
    }

    fn list_chats(&self) -> Result<Vec<Chat>> {
        let conn = self.lock();
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {CHAT_COLUMNS} FROM chats ORDER BY pinned DESC, last_ts DESC, jid"
        ))?;
        let chats = stmt
            .query_map([], chat_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(chats)
    }

    fn list_chats_with_last(&self) -> Result<Vec<ChatOverview>> {
        let conn = self.lock();
        // Uma consulta só: para cada conversa, a subconsulta acha o rowid da mensagem mais
        // recente pelo índice `messages_by_time` (uma busca no índice por conversa, sem
        // ordenar a tabela), e o LEFT JOIN traz a linha.
        let chat_columns = CHAT_COLUMNS
            .split(',')
            .map(|column| format!("c.{}", column.trim()))
            .collect::<Vec<_>>()
            .join(", ");
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {chat_columns}, c.ephemeral_secs, m.id IS NOT NULL AS has_last, {} \
             FROM chats c LEFT JOIN messages m ON m.rowid = ( \
                SELECT rowid FROM messages WHERE chat = c.jid \
                ORDER BY timestamp DESC, id DESC, from_me DESC LIMIT 1) \
             ORDER BY c.pinned DESC, c.last_ts DESC, c.jid",
            light_message_columns("m")
        ))?;
        let rows = stmt
            .query_map([], |row| {
                let has_last: bool = row.get("has_last")?;
                Ok(ChatOverview {
                    chat: chat_from_row(row)?,
                    last: if has_last {
                        Some(message_from_row(row)?)
                    } else {
                        None
                    },
                    ephemeral_secs: row
                        .get::<_, Option<u32>>("ephemeral_secs")?
                        .filter(|&s| s > 0),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    fn list_gallery(&self, query: &GalleryQuery) -> Result<Vec<Message>> {
        if query.limit == 0 {
            return Ok(Vec::new());
        }
        let limit = i64::try_from(query.limit.min(1000)).unwrap_or(1000);
        let conn = self.lock();
        let mut cursor = match &query.cursor {
            Some(key) => match get_message_in(&conn, key)? {
                Some(message) => Some(gallery_cursor_of(&message)),
                // Mensagem do cursor apagada: não há como saber o que vem depois dela.
                None => return Ok(Vec::new()),
            },
            None => None,
        };
        let mut items = Vec::new();
        loop {
            let page = gallery_page(&conn, query, cursor.as_ref(), limit)?;
            let exhausted = (page.len() as i64) < limit;
            cursor = page.last().map(gallery_cursor_of);
            items.extend(page.into_iter().filter(|m| match &m.content {
                // O pré-filtro de links por LIKE deixa passar falsos ("awww.").
                MessageContent::Text(text) => first_url(text).is_some(),
                _ => true,
            }));
            if exhausted || items.len() >= query.limit {
                break;
            }
        }
        items.truncate(query.limit);
        Ok(items)
    }

    fn add_unread(&self, jid: &str, count: u32) -> Result<()> {
        self.with_tx(|conn| {
            ensure_chat(conn, jid)?;
            conn.prepare_cached(
                "UPDATE chats SET unread = MIN(unread + ?2, 4294967295) WHERE jid = ?1",
            )?
            .execute(params![jid, count])?;
            Ok(())
        })
    }

    fn delete_chat(&self, jid: &str) -> Result<()> {
        // Mensagens e reações vão junto por ON DELETE CASCADE.
        self.lock()
            .prepare_cached("DELETE FROM chats WHERE jid = ?1")?
            .execute(params![jid])?;
        Ok(())
    }

    fn upsert_message(&self, message: &Message) -> Result<bool> {
        self.with_tx(|conn| {
            let is_new = upsert_message_row(conn, message)?;
            refresh_chat_summary(conn, &message.key.chat)?;
            Ok(is_new)
        })
    }

    fn upsert_messages(&self, messages: &[Message]) -> Result<usize> {
        if messages.is_empty() {
            return Ok(0);
        }
        self.with_tx(|conn| {
            let mut new_count = 0;
            let mut touched = BTreeSet::new();
            for message in messages {
                if upsert_message_row(conn, message)? {
                    new_count += 1;
                }
                touched.insert(message.key.chat.as_str());
            }
            // Um recálculo por chat, e não por mensagem: o history sync manda
            // milhares de mensagens para poucas conversas.
            for chat in touched {
                refresh_chat_summary(conn, chat)?;
            }
            Ok(new_count)
        })
    }

    fn get_message(&self, key: &MessageKey) -> Result<Option<Message>> {
        get_message_in(&self.lock(), key)
    }

    fn list_messages(
        &self,
        chat: &str,
        before: Option<&MessageKey>,
        limit: usize,
    ) -> Result<Vec<Message>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let conn = self.lock();

        // A ordem total é (timestamp, id, from_me): o desempate por id e
        // from_me mantém a paginação estável entre mensagens do mesmo segundo.
        let mut messages = match before {
            None => {
                let mut stmt = conn.prepare_cached(&format!(
                    "SELECT {MESSAGE_COLUMNS} FROM messages WHERE chat = ?1 \
                     ORDER BY timestamp DESC, id DESC, from_me DESC LIMIT ?2"
                ))?;
                stmt.query_map(params![chat, limit], message_from_row)?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            }
            Some(before) => {
                let cursor_ts: Option<i64> = conn
                    .prepare_cached(
                        "SELECT timestamp FROM messages \
                         WHERE chat = ?1 AND id = ?2 AND from_me = ?3",
                    )?
                    .query_row(params![chat, before.id, before.from_me], |row| row.get(0))
                    .optional()?;
                // Sem a mensagem de referência (apagada, ou de outro chat) não
                // há como saber o que é "anterior" a ela.
                let Some(cursor_ts) = cursor_ts else {
                    return Ok(Vec::new());
                };
                let mut stmt = conn.prepare_cached(&format!(
                    "SELECT {MESSAGE_COLUMNS} FROM messages \
                     WHERE chat = ?1 AND (timestamp, id, from_me) < (?2, ?3, ?4) \
                     ORDER BY timestamp DESC, id DESC, from_me DESC LIMIT ?5"
                ))?;
                stmt.query_map(
                    params![chat, cursor_ts, before.id, before.from_me, limit],
                    message_from_row,
                )?
                .collect::<rusqlite::Result<Vec<_>>>()?
            }
        };
        messages.reverse();
        for message in &mut messages {
            message.reactions = load_reactions(&conn, &message.key)?;
        }
        Ok(messages)
    }

    fn set_message_status(&self, key: &MessageKey, status: MessageStatus) -> Result<()> {
        self.lock()
            .prepare_cached(
                "UPDATE messages SET status = ?4 \
                 WHERE chat = ?1 AND id = ?2 AND from_me = ?3 \
                   AND (?4 > status OR (status = 1 AND ?4 = 0))",
            )?
            .execute(params![key.chat, key.id, key.from_me, status_code(status)])?;
        Ok(())
    }

    fn set_message_content(
        &self,
        key: &MessageKey,
        content: &MessageContent,
        edited: bool,
    ) -> Result<()> {
        self.with_tx(|conn| {
            if write_content(conn, key, content, Some(edited))? > 0 {
                refresh_chat_summary(conn, &key.chat)?;
            }
            Ok(())
        })
    }

    fn set_media_path(&self, key: &MessageKey, path: &Path) -> Result<()> {
        self.lock()
            .prepare_cached(
                // Arquivo novo: o SHA-256 do anterior deixa de valer (`set_media_sha256` grava
                // o novo).
                "UPDATE messages SET media_local_path = ?4, media_sha256 = NULL \
                 WHERE chat = ?1 AND id = ?2 AND from_me = ?3 AND content_type = 1",
            )?
            .execute(params![key.chat, key.id, key.from_me, path_to_sql(path)])?;
        Ok(())
    }

    fn set_reaction(
        &self,
        key: &MessageKey,
        sender: &str,
        emoji: Option<&str>,
        ts: i64,
    ) -> Result<()> {
        self.with_tx(|conn| {
            // O protocolo representa "tirar a reação" como emoji vazio.
            match emoji.filter(|emoji| !emoji.is_empty()) {
                None => {
                    conn.prepare_cached(
                        "DELETE FROM reactions \
                         WHERE chat = ?1 AND msg_id = ?2 AND from_me = ?3 AND sender = ?4",
                    )?
                    .execute(params![
                        key.chat,
                        key.id,
                        key.from_me,
                        sender
                    ])?;
                }
                Some(emoji) => {
                    // Reação a uma mensagem que não temos (chegou antes do
                    // histórico, por exemplo) é descartada em vez de violar a
                    // chave estrangeira.
                    if !message_exists(conn, key)? {
                        return Ok(());
                    }
                    conn.prepare_cached(
                        "INSERT INTO reactions (chat, msg_id, from_me, sender, emoji, ts) \
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
                         ON CONFLICT (chat, msg_id, from_me, sender) DO UPDATE \
                            SET emoji = excluded.emoji, ts = excluded.ts",
                    )?
                    .execute(params![
                        key.chat,
                        key.id,
                        key.from_me,
                        sender,
                        emoji,
                        ts
                    ])?;
                }
            }
            Ok(())
        })
    }

    fn upsert_contact(&self, contact: &Contact) -> Result<()> {
        self.lock()
            .prepare_cached(
                "INSERT INTO contacts (jid, name, push_name, avatar_path) \
                 VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (jid) DO UPDATE SET \
                    name = COALESCE(excluded.name, name), \
                    push_name = COALESCE(excluded.push_name, push_name), \
                    avatar_path = COALESCE(excluded.avatar_path, avatar_path)",
            )?
            .execute(params![
                contact.jid,
                contact.name,
                contact.push_name,
                contact.avatar_path.as_deref().map(path_to_sql),
            ])?;
        Ok(())
    }

    fn get_contact(&self, jid: &str) -> Result<Option<Contact>> {
        let conn = self.lock();
        let contact = conn
            .prepare_cached(
                "SELECT jid, name, push_name, avatar_path FROM contacts WHERE jid = ?1",
            )?
            .query_row(params![jid], contact_from_row)
            .optional()?;
        Ok(contact)
    }

    fn list_contacts(&self) -> Result<Vec<Contact>> {
        let conn = self.lock();
        let mut stmt = conn.prepare_cached(
            "SELECT jid, name, push_name, avatar_path FROM contacts \
             ORDER BY COALESCE(name, push_name, jid) COLLATE NOCASE, jid",
        )?;
        let contacts = stmt
            .query_map([], contact_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(contacts)
    }

    fn delete_message(&self, key: &MessageKey) -> Result<()> {
        self.with_tx(|conn| {
            // Reações vão junto por ON DELETE CASCADE.
            let removed = conn
                .prepare_cached(
                    "DELETE FROM messages WHERE chat = ?1 AND id = ?2 AND from_me = ?3",
                )?
                .execute(params![key.chat, key.id, key.from_me])?;
            if removed > 0 {
                refresh_chat_summary(conn, &key.chat)?;
            }
            Ok(())
        })
    }

    fn clear_chat(&self, jid: &str, up_to: Option<i64>) -> Result<()> {
        self.with_tx(|conn| {
            conn.prepare_cached(
                "DELETE FROM messages WHERE chat = ?1 AND (?2 IS NULL OR timestamp <= ?2)",
            )?
            .execute(params![jid, up_to])?;
            refresh_chat_summary(conn, jid)?;
            conn.prepare_cached(
                "UPDATE chats SET unread = 0 WHERE jid = ?1 \
                 AND NOT EXISTS (SELECT 1 FROM messages WHERE chat = ?1 AND from_me = 0)",
            )?
            .execute(params![jid])?;
            Ok(())
        })
    }

    fn clear_all(&self) -> Result<()> {
        self.with_tx(|conn| {
            // Mensagens e reações vão junto por ON DELETE CASCADE.
            conn.execute_batch("DELETE FROM chats; DELETE FROM contacts;")?;
            calls::clear(conn)?;
            status::clear(conn)?;
            chat_menu::clear(conn)?;
            Ok(())
        })?;
        // O SQLite só marca as páginas como livres; o VACUUM reescreve o
        // arquivo para o conteúdo da conta anterior não ficar no disco.
        if let Err(e) = self.lock().execute_batch("VACUUM") {
            log::warn!("VACUUM depois de limpar o banco falhou: {e}");
        }
        Ok(())
    }

    fn clear_avatar(&self, jid: &str) -> Result<()> {
        self.lock()
            .prepare_cached("UPDATE contacts SET avatar_path = NULL WHERE jid = ?1")?
            .execute(params![jid])?;
        Ok(())
    }

    fn upsert_call(&self, record: &emberzap_core::CallRecord) -> Result<()> {
        calls::upsert(&self.lock(), record)
    }

    fn list_calls(&self, limit: usize) -> Result<Vec<emberzap_core::CallRecord>> {
        calls::list(&self.lock(), limit)
    }

    fn clear_calls(&self) -> Result<()> {
        calls::clear(&self.lock())
    }

    fn upsert_status(&self, item: &emberzap_core::StatusItem) -> Result<bool> {
        status::upsert(&self.lock(), item)
    }

    fn get_status(&self, key: &MessageKey) -> Result<Option<emberzap_core::StatusItem>> {
        status::get(&self.lock(), key)
    }

    fn list_statuses(&self, since: i64) -> Result<Vec<emberzap_core::StatusItem>> {
        status::list(&self.lock(), since)
    }

    fn set_status_viewed(&self, key: &MessageKey) -> Result<bool> {
        status::set_viewed(&self.lock(), key)
    }

    fn set_status_media_path(&self, key: &MessageKey, path: &Path) -> Result<()> {
        status::set_media_path(&self.lock(), key, path)
    }

    fn delete_status(&self, key: &MessageKey) -> Result<Option<emberzap_core::StatusItem>> {
        self.with_tx(|conn| status::delete(conn, key))
    }

    fn purge_statuses(&self, before: i64) -> Result<Vec<emberzap_core::StatusItem>> {
        self.with_tx(|conn| status::purge(conn, before))
    }

    fn set_status_muted(&self, jid: &str, muted: bool) -> Result<()> {
        status::set_muted(&self.lock(), jid, muted)
    }

    fn muted_statuses(&self) -> Result<Vec<String>> {
        status::muted(&self.lock())
    }

    fn message_marks(&self, chat: &str) -> Result<Vec<(MessageKey, emberzap_core::MessageMarks)>> {
        chat_menu::marks(&self.lock(), chat)
    }

    fn set_message_starred(&self, key: &MessageKey, starred: bool) -> Result<()> {
        chat_menu::set_starred(&self.lock(), key, starred)
    }

    fn record_receipt(
        &self,
        key: &MessageKey,
        participant: &str,
        status: MessageStatus,
        at: i64,
    ) -> Result<()> {
        receipts::record(&self.lock(), key, participant, status, at)
    }

    fn message_receipts(&self, key: &MessageKey) -> Result<Vec<emberzap_core::MessageReceipt>> {
        receipts::list(&self.lock(), key)
    }

    fn upgrade_media(&self, key: &MessageKey, media: &Media) -> Result<bool> {
        hd_media::upgrade(&self.lock(), key, media)
    }

    fn set_link_preview(
        &self,
        key: &MessageKey,
        preview: &emberzap_core::LinkPreview,
    ) -> Result<()> {
        link_preview::set(&self.lock(), key, preview)
    }

    fn link_previews(&self, chat: &str) -> Result<Vec<(MessageKey, emberzap_core::LinkPreview)>> {
        link_preview::list(&self.lock(), chat)
    }

    fn link_preview(&self, key: &MessageKey) -> Result<Option<emberzap_core::LinkPreview>> {
        link_preview::get(&self.lock(), key)
    }

    fn set_link_preview_path(&self, key: &MessageKey, path: &Path) -> Result<()> {
        link_preview::set_path(&self.lock(), key, path)
    }

    fn set_pin(&self, key: &MessageKey, pinned_at: i64, expires_at: Option<i64>) -> Result<()> {
        pins::set(&self.lock(), key, pinned_at, expires_at)
    }

    fn pinned_messages(&self, chat: &str, now: i64) -> Result<Vec<(MessageKey, i64)>> {
        pins::list(&self.lock(), chat, now)
    }

    fn set_chat_community(&self, chat: &str, community: Option<&str>) -> Result<()> {
        storage::set_community(&self.lock(), chat, community)
    }

    fn community_chats(&self) -> Result<Vec<String>> {
        storage::community_chats(&self.lock())
    }

    fn set_media_sha256(&self, key: &MessageKey, sha: &str) -> Result<()> {
        storage::set_media_sha256(&self.lock(), key, sha)
    }

    fn media_by_sha256(&self, sha: &str) -> Result<Option<PathBuf>> {
        storage::media_by_sha256(&self.lock(), sha)
    }

    fn media_paths(&self) -> Result<Vec<PathBuf>> {
        storage::media_paths(&self.lock())
    }

    fn downloaded_media(
        &self,
        chat: Option<&str>,
    ) -> Result<Vec<(MessageKey, MediaKind, PathBuf)>> {
        storage::downloaded_media(&self.lock(), chat)
    }

    fn clear_media_path(&self, key: &MessageKey) -> Result<()> {
        storage::clear_media_path(&self.lock(), key)
    }

    fn move_media_path(&self, from: &Path, to: &Path) -> Result<usize> {
        self.with_tx(|conn| storage::move_media_path(conn, from, to))
    }

    fn saved_statuses(&self) -> Result<Vec<emberzap_core::StatusItem>> {
        status::list_saved(&self.lock())
    }

    fn set_status_saved(&self, key: &MessageKey, saved: bool) -> Result<()> {
        storage::set_status_saved(&self.lock(), key, saved)
    }

    fn status_saved(&self, key: &MessageKey) -> Result<bool> {
        storage::status_saved(&self.lock(), key)
    }

    fn set_message_forwarded(&self, key: &MessageKey, score: Option<u32>) -> Result<()> {
        chat_menu::set_forwarded(&self.lock(), key, score)
    }

    fn list_starred(&self, chat: Option<&str>) -> Result<Vec<Message>> {
        chat_menu::starred(&self.lock(), chat)
    }

    fn upsert_chat_list(&self, record: &emberzap_core::ChatListRecord) -> Result<()> {
        self.with_tx(|conn| chat_menu::upsert_list(conn, record))
    }

    fn list_chat_lists(&self) -> Result<Vec<emberzap_core::ChatListRecord>> {
        chat_menu::lists(&self.lock())
    }

    fn set_chat_in_list(&self, list_id: &str, chat: &str, in_list: bool) -> Result<()> {
        chat_menu::set_member(&self.lock(), list_id, chat, in_list)
    }

    fn chat_list_members(&self) -> Result<Vec<(String, String)>> {
        chat_menu::members(&self.lock())
    }

    fn set_media_thumbnail(&self, key: &MessageKey, thumbnail: &[u8]) -> Result<()> {
        media_ops::set_thumbnail(&self.lock(), key, thumbnail)
    }

    fn list_media_by_kind(&self, kind: MediaKind, limit: usize) -> Result<Vec<Message>> {
        media_ops::by_kind(&self.lock(), kind, limit)
    }

    fn chat_ephemeral(&self, jid: &str) -> Result<Option<u32>> {
        let conn = self.lock();
        let seconds: Option<Option<u32>> = conn
            .prepare_cached("SELECT ephemeral_secs FROM chats WHERE jid = ?1")?
            .query_row(params![jid], |row| row.get(0))
            .optional()?;
        Ok(seconds.flatten().filter(|&s| s > 0))
    }

    fn set_chat_ephemeral(&self, jid: &str, seconds: Option<u32>) -> Result<()> {
        self.lock()
            .prepare_cached("UPDATE chats SET ephemeral_secs = ?2 WHERE jid = ?1")?
            .execute(params![jid, seconds.filter(|&s| s > 0)])?;
        Ok(())
    }

    fn merge_chat(&self, from: &str, into: &str) -> Result<()> {
        if from == into {
            return Ok(());
        }
        self.with_tx(|conn| {
            let source = conn
                .prepare_cached(&format!(
                    "SELECT {CHAT_COLUMNS}, ephemeral_secs FROM chats WHERE jid = ?1"
                ))?
                .query_row(params![from], |row| {
                    Ok((
                        chat_from_row(row)?,
                        row.get::<_, Option<u32>>("ephemeral_secs")?,
                    ))
                })
                .optional()?;
            let Some((source, source_ephemeral)) = source else {
                return Ok(());
            };
            let target_existed = conn
                .prepare_cached("SELECT 1 FROM chats WHERE jid = ?1")?
                .exists(params![into])?;
            ensure_chat(conn, into)?;

            // Mensagens que já existem no destino (mesma chave) ficam como
            // estão; as cópias da origem somem com ela.
            conn.execute(
                &format!(
                    "INSERT OR IGNORE INTO messages ({MESSAGE_COLUMNS}) \
                     SELECT {} FROM messages WHERE chat = :from",
                    merge_select_list()
                ),
                named_params! { ":from": from, ":into": into },
            )?;
            conn.prepare_cached(
                "INSERT OR IGNORE INTO reactions (chat, msg_id, from_me, sender, emoji, ts) \
                 SELECT :into, msg_id, from_me, \
                    CASE WHEN sender = :from THEN :into ELSE sender END, emoji, ts \
                 FROM reactions WHERE chat = :from",
            )?
            .execute(named_params! { ":from": from, ":into": into })?;

            conn.prepare_cached(
                "UPDATE chats SET \
                    unread = MIN(unread + :unread, 4294967295), \
                    name = COALESCE(name, :name), \
                    pinned = MAX(pinned, :pinned), \
                    archived = CASE WHEN :target_existed THEN archived ELSE :archived END, \
                    muted_until = COALESCE(muted_until, :muted_until), \
                    ephemeral_secs = COALESCE(ephemeral_secs, :ephemeral) \
                 WHERE jid = :into",
            )?
            .execute(named_params! {
                ":unread": source.unread,
                ":name": source.name,
                ":pinned": source.pinned,
                ":target_existed": target_existed,
                ":archived": source.archived,
                ":muted_until": source.muted_until,
                ":ephemeral": source_ephemeral,
                ":into": into,
            })?;
            conn.prepare_cached("DELETE FROM chats WHERE jid = ?1")?
                .execute(params![from])?;
            chat_menu::merge(conn, from, into)?;
            refresh_chat_summary(conn, into)?;
            Ok(())
        })
    }
}
