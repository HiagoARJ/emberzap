use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use emberzap_core::{
    ChatKind, ChatOverview, ChatPatch, ChatStore, Contact, GalleryQuery, GallerySort, GalleryTab,
    Media, MediaKind, Message, MessageContent, MessageKey, MessageStatus, Quoted, Reaction,
};

use super::SqliteChatStore;

const DIRECT: &str = "5511999999999@s.whatsapp.net";
const GROUP: &str = "120363000000000000@g.us";

fn store() -> SqliteChatStore {
    SqliteChatStore::open_in_memory().unwrap()
}

fn key(chat: &str, id: &str, from_me: bool) -> MessageKey {
    MessageKey {
        chat: chat.to_owned(),
        id: id.to_owned(),
        from_me,
    }
}

fn message(chat: &str, id: &str, ts: i64, content: MessageContent) -> Message {
    Message {
        key: key(chat, id, false),
        sender: chat.to_owned(),
        sender_name: None,
        timestamp: ts,
        content,
        status: MessageStatus::Delivered,
        quoted: None,
        reactions: Vec::new(),
        edited: false,
    }
}

fn text(chat: &str, id: &str, ts: i64, body: &str) -> Message {
    message(chat, id, ts, MessageContent::Text(body.to_owned()))
}

fn media(kind: MediaKind) -> Media {
    Media {
        kind,
        mime: "image/jpeg".to_owned(),
        file_name: Some("foto.jpg".to_owned()),
        size: Some(u64::MAX),
        caption: Some("legenda".to_owned()),
        duration_secs: Some(42),
        width: Some(1920),
        height: Some(1080),
        thumbnail: Some(vec![0xFF, 0xD8, 0x00, 0x01, 0xFF, 0xD9]),
        local_path: Some(PathBuf::from(r"C:\midia\foto.jpg")),
        opaque: vec![0x0A, 0x00, 0x12, 0x03, 0xFF],
    }
}

fn media_of(message: &Message) -> &Media {
    match &message.content {
        MessageContent::Media(media) => media,
        other => panic!("esperava mídia, veio {other:?}"),
    }
}

fn ids(messages: &[Message]) -> Vec<&str> {
    messages.iter().map(|m| m.key.id.as_str()).collect()
}

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "emberzap-store-test-{}-{nanos}",
            std::process::id()
        ));
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ---------------------------------------------------------------------------
// Abertura e migração

#[test]
fn open_creates_parent_dirs_and_persists() {
    let dir = TempDir::new();
    let path = dir.path().join("a").join("b").join("chats.db");
    {
        let store = SqliteChatStore::open(&path).unwrap();
        store.upsert_message(&text(DIRECT, "m1", 10, "oi")).unwrap();
        let conn = store.lock();
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(mode.to_lowercase(), "wal");
        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, super::MIGRATIONS.len() as i64);
    }
    assert!(path.exists());

    // Reabrir não reaplica a migração e mantém os dados.
    let store = SqliteChatStore::open(&path).unwrap();
    let got = store.get_message(&key(DIRECT, "m1", false)).unwrap();
    assert_eq!(got.unwrap().content, MessageContent::Text("oi".to_owned()));
}

#[test]
fn open_rejects_newer_schema() {
    let dir = TempDir::new();
    let path = dir.path().join("chats.db");
    drop(SqliteChatStore::open(&path).unwrap());
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", 999).unwrap();
    }
    assert!(SqliteChatStore::open(&path).is_err());
}

#[test]
fn list_messages_uses_index() {
    let store = store();
    let conn = store.lock();
    let plan: Vec<String> = conn
        .prepare(&format!(
            "EXPLAIN QUERY PLAN SELECT {} FROM messages \
             WHERE chat = ?1 AND (timestamp, id, from_me) < (?2, ?3, ?4) \
             ORDER BY timestamp DESC, id DESC, from_me DESC LIMIT ?5",
            super::MESSAGE_COLUMNS
        ))
        .unwrap()
        .query_map(rusqlite::params!["c", 1, "x", false, 10], |row| {
            row.get::<_, String>(3)
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let plan = plan.join("\n");
    assert!(plan.contains("messages_by_time"), "{plan}");
    assert!(!plan.contains("TEMP B-TREE"), "{plan}");
}

// ---------------------------------------------------------------------------
// Chats

#[test]
fn patch_chat_creates_and_applies_partial_fields() {
    let store = store();
    assert_eq!(store.get_chat(GROUP).unwrap(), None);

    store
        .patch_chat(
            GROUP,
            &ChatPatch {
                name: Some("Família".to_owned()),
                unread: Some(3),
                muted_until: Some(Some(i64::MAX)),
                ..ChatPatch::default()
            },
        )
        .unwrap();
    let chat = store.get_chat(GROUP).unwrap().unwrap();
    assert_eq!(chat.kind, ChatKind::Group);
    assert_eq!(chat.name.as_deref(), Some("Família"));
    assert_eq!(chat.unread, 3);
    assert_eq!(chat.muted_until, Some(i64::MAX));
    assert_eq!(chat.last_ts, 0);
    assert_eq!(chat.last_preview, None);
    assert!(!chat.archived && !chat.pinned);

    // Campos None ficam como estão.
    store
        .patch_chat(
            GROUP,
            &ChatPatch {
                archived: Some(true),
                pinned: Some(true),
                ..ChatPatch::default()
            },
        )
        .unwrap();
    let chat = store.get_chat(GROUP).unwrap().unwrap();
    assert_eq!(chat.name.as_deref(), Some("Família"));
    assert_eq!(chat.unread, 3);
    assert_eq!(chat.muted_until, Some(i64::MAX));
    assert!(chat.archived && chat.pinned);

    // Some(None) tira o silêncio.
    store
        .patch_chat(
            GROUP,
            &ChatPatch {
                muted_until: Some(None),
                unread: Some(0),
                ..ChatPatch::default()
            },
        )
        .unwrap();
    let chat = store.get_chat(GROUP).unwrap().unwrap();
    assert_eq!(chat.muted_until, None);
    assert_eq!(chat.unread, 0);
}

#[test]
fn chat_kind_comes_from_jid() {
    let store = store();
    for (jid, kind) in [
        (DIRECT, ChatKind::Direct),
        ("123@lid", ChatKind::Direct),
        (GROUP, ChatKind::Group),
        ("999@newsletter", ChatKind::Newsletter),
        ("status@broadcast", ChatKind::Broadcast),
    ] {
        store.patch_chat(jid, &ChatPatch::default()).unwrap();
        assert_eq!(store.get_chat(jid).unwrap().unwrap().kind, kind, "{jid}");
    }
}

#[test]
fn list_chats_pinned_first_then_recent() {
    let store = store();
    store
        .upsert_message(&text("a@s.whatsapp.net", "1", 100, "a"))
        .unwrap();
    store
        .upsert_message(&text("b@s.whatsapp.net", "1", 300, "b"))
        .unwrap();
    store
        .upsert_message(&text("c@s.whatsapp.net", "1", 200, "c"))
        .unwrap();
    store
        .upsert_message(&text("d@s.whatsapp.net", "1", 50, "d"))
        .unwrap();
    store
        .patch_chat("e@s.whatsapp.net", &ChatPatch::default())
        .unwrap();
    for jid in ["a@s.whatsapp.net", "d@s.whatsapp.net"] {
        store
            .patch_chat(
                jid,
                &ChatPatch {
                    pinned: Some(true),
                    ..ChatPatch::default()
                },
            )
            .unwrap();
    }
    let order: Vec<String> = store
        .list_chats()
        .unwrap()
        .into_iter()
        .map(|c| c.jid)
        .collect();
    assert_eq!(
        order,
        [
            "a@s.whatsapp.net",
            "d@s.whatsapp.net",
            "b@s.whatsapp.net",
            "c@s.whatsapp.net",
            "e@s.whatsapp.net",
        ]
    );
}

#[test]
fn add_unread_creates_accumulates_and_saturates() {
    let store = store();
    store.add_unread(DIRECT, 2).unwrap();
    store.add_unread(DIRECT, 5).unwrap();
    assert_eq!(store.get_chat(DIRECT).unwrap().unwrap().unread, 7);
    store.add_unread(DIRECT, u32::MAX).unwrap();
    assert_eq!(store.get_chat(DIRECT).unwrap().unwrap().unread, u32::MAX);
}

#[test]
fn delete_chat_removes_messages_and_reactions() {
    let store = store();
    store.upsert_message(&text(DIRECT, "m1", 1, "x")).unwrap();
    store.upsert_message(&text(GROUP, "g1", 1, "y")).unwrap();
    store
        .set_reaction(&key(DIRECT, "m1", false), "z@s.whatsapp.net", Some("👍"), 2)
        .unwrap();

    store.delete_chat(DIRECT).unwrap();
    assert_eq!(store.get_chat(DIRECT).unwrap(), None);
    assert_eq!(store.get_message(&key(DIRECT, "m1", false)).unwrap(), None);
    let reactions: i64 = store
        .lock()
        .query_row("SELECT COUNT(*) FROM reactions", [], |row| row.get(0))
        .unwrap();
    assert_eq!(reactions, 0);
    // Os outros chats não são afetados; apagar o que não existe não falha.
    assert!(store.get_chat(GROUP).unwrap().is_some());
    store.delete_chat("nada@s.whatsapp.net").unwrap();
}

// ---------------------------------------------------------------------------
// Mensagens

#[test]
fn round_trip_every_content_variant() {
    let store = store();
    let mut no_extras = media(MediaKind::Document);
    no_extras.file_name = None;
    no_extras.size = None;
    no_extras.caption = None;
    no_extras.duration_secs = None;
    no_extras.width = None;
    no_extras.height = None;
    no_extras.thumbnail = None;
    no_extras.local_path = None;
    no_extras.opaque = Vec::new();
    let mut empty_thumb = media(MediaKind::Sticker);
    empty_thumb.thumbnail = Some(Vec::new());

    let mut contents = vec![
        MessageContent::Text("linha 1\nlinha 2 — ação ✓".to_owned()),
        MessageContent::Text(String::new()),
        MessageContent::Media(no_extras),
        MessageContent::Media(empty_thumb),
        MessageContent::Location {
            latitude: -23.55052,
            longitude: -46.633308,
            name: Some("São Paulo".to_owned()),
        },
        MessageContent::Location {
            latitude: 0.0,
            longitude: 0.0,
            name: None,
        },
        MessageContent::ContactCard {
            display_name: "Fulano".to_owned(),
            vcard: "BEGIN:VCARD\nFN:Fulano\nEND:VCARD".to_owned(),
        },
        MessageContent::Revoked,
        MessageContent::System("Fulano entrou".to_owned()),
        MessageContent::Unsupported("enquete".to_owned()),
    ];
    for kind in [
        MediaKind::Image,
        MediaKind::Video,
        MediaKind::Gif,
        MediaKind::Audio,
        MediaKind::Voice,
        MediaKind::Document,
        MediaKind::Sticker,
    ] {
        contents.push(MessageContent::Media(media(kind)));
    }

    for (i, content) in contents.into_iter().enumerate() {
        let mut msg = message(GROUP, &format!("m{i}"), 1000 + i as i64, content);
        msg.key.from_me = i % 2 == 0;
        msg.sender = "5511888888888@s.whatsapp.net".to_owned();
        msg.sender_name = Some("Ciclano".to_owned());
        msg.status = MessageStatus::Read;
        msg.edited = i % 3 == 0;
        msg.quoted = (i % 2 == 1).then(|| Quoted {
            id: "q1".to_owned(),
            sender: DIRECT.to_owned(),
            preview: "original".to_owned(),
            chat: None,
        });
        msg.reactions = vec![Reaction {
            sender: DIRECT.to_owned(),
            emoji: "❤️".to_owned(),
            ts: 5,
        }];
        assert!(store.upsert_message(&msg).unwrap());
        assert_eq!(store.get_message(&msg.key).unwrap().as_ref(), Some(&msg));
    }
}

#[test]
fn upsert_message_creates_chat_and_tracks_latest() {
    let store = store();
    store.add_unread(DIRECT, 4).unwrap();

    assert!(
        store
            .upsert_message(&text(GROUP, "m2", 200, "segunda\nresto"))
            .unwrap()
    );
    let chat = store.get_chat(GROUP).unwrap().unwrap();
    assert_eq!(chat.kind, ChatKind::Group);
    assert_eq!(chat.last_ts, 200);
    assert_eq!(chat.last_preview.as_deref(), Some("segunda"));
    assert_eq!(chat.unread, 0);

    // Mensagem mais antiga não mexe no resumo.
    assert!(
        store
            .upsert_message(&text(GROUP, "m1", 100, "primeira"))
            .unwrap()
    );
    let chat = store.get_chat(GROUP).unwrap().unwrap();
    assert_eq!(chat.last_ts, 200);
    assert_eq!(chat.last_preview.as_deref(), Some("segunda"));

    // Substituição retorna false e atualiza o resumo se for a mais recente.
    assert!(
        !store
            .upsert_message(&text(GROUP, "m2", 200, "corrigida"))
            .unwrap()
    );
    let chat = store.get_chat(GROUP).unwrap().unwrap();
    assert_eq!(chat.last_preview.as_deref(), Some("corrigida"));

    // A mesma id com from_me diferente é outra mensagem.
    let mut mine = text(GROUP, "m2", 300, "minha");
    mine.key.from_me = true;
    assert!(store.upsert_message(&mine).unwrap());
    assert_eq!(
        store
            .get_chat(GROUP)
            .unwrap()
            .unwrap()
            .last_preview
            .as_deref(),
        Some("minha")
    );

    // unread nunca é tocado por upsert.
    store.upsert_message(&text(DIRECT, "d1", 10, "oi")).unwrap();
    assert_eq!(store.get_chat(DIRECT).unwrap().unwrap().unread, 4);
}

#[test]
fn upsert_message_preserves_reactions_and_local_path() {
    let store = store();
    let k = key(DIRECT, "m1", false);
    let mut msg = message(
        DIRECT,
        "m1",
        10,
        MessageContent::Media(media(MediaKind::Image)),
    );
    if let MessageContent::Media(m) = &mut msg.content {
        m.local_path = None;
    }
    store.upsert_message(&msg).unwrap();
    store
        .set_media_path(&k, Path::new(r"C:\baixados\a.jpg"))
        .unwrap();
    store
        .set_reaction(&k, "x@s.whatsapp.net", Some("😂"), 20)
        .unwrap();
    store
        .set_reaction(&k, "y@s.whatsapp.net", Some("👍"), 21)
        .unwrap();

    // Reenvio do history sync: sem reações, sem caminho, legenda nova.
    if let MessageContent::Media(m) = &mut msg.content {
        m.caption = Some("nova".to_owned());
    }
    msg.reactions = vec![Reaction {
        sender: "y@s.whatsapp.net".to_owned(),
        emoji: "🔥".to_owned(),
        ts: 5, // mais antiga que a gravada: perde
    }];
    assert!(!store.upsert_message(&msg).unwrap());

    let got = store.get_message(&k).unwrap().unwrap();
    let m = media_of(&got);
    assert_eq!(m.caption.as_deref(), Some("nova"));
    assert_eq!(
        m.local_path.as_deref(),
        Some(Path::new(r"C:\baixados\a.jpg"))
    );
    assert_eq!(
        got.reactions,
        vec![
            Reaction {
                sender: "x@s.whatsapp.net".to_owned(),
                emoji: "😂".to_owned(),
                ts: 20
            },
            Reaction {
                sender: "y@s.whatsapp.net".to_owned(),
                emoji: "👍".to_owned(),
                ts: 21
            },
        ]
    );

    // Um caminho vindo no conteúdo não sobrescreve o já gravado.
    if let MessageContent::Media(m) = &mut msg.content {
        m.local_path = Some(PathBuf::from(r"C:\outro.jpg"));
    }
    store.upsert_message(&msg).unwrap();
    let got = store.get_message(&k).unwrap().unwrap();
    assert_eq!(
        media_of(&got).local_path.as_deref(),
        Some(Path::new(r"C:\baixados\a.jpg"))
    );
}

#[test]
fn upsert_message_does_not_regress_status() {
    let store = store();
    let mut msg = text(DIRECT, "m1", 1, "oi");
    msg.key.from_me = true;
    msg.status = MessageStatus::Read;
    store.upsert_message(&msg).unwrap();
    msg.status = MessageStatus::Sent;
    store.upsert_message(&msg).unwrap();
    let got = store.get_message(&msg.key).unwrap().unwrap();
    assert_eq!(got.status, MessageStatus::Read);
}

#[test]
fn upsert_messages_batch() {
    let store = store();
    assert_eq!(store.upsert_messages(&[]).unwrap(), 0);

    let batch: Vec<Message> = (0..2000)
        .map(|i| {
            let chat = if i % 2 == 0 { DIRECT } else { GROUP };
            text(
                chat,
                &format!("m{i:04}"),
                i64::from(i),
                &format!("texto {i}"),
            )
        })
        .collect();
    assert_eq!(store.upsert_messages(&batch).unwrap(), 2000);
    // Repetir metade junto com novas conta só as novas.
    let mut again = batch[..1000].to_vec();
    again.push(text(DIRECT, "novo", 1, "novo"));
    assert_eq!(store.upsert_messages(&again).unwrap(), 1);

    let direct = store.get_chat(DIRECT).unwrap().unwrap();
    assert_eq!(direct.last_ts, 1998);
    assert_eq!(direct.last_preview.as_deref(), Some("texto 1998"));
    let group = store.get_chat(GROUP).unwrap().unwrap();
    assert_eq!(group.kind, ChatKind::Group);
    assert_eq!(group.last_ts, 1999);
    assert_eq!(
        store.list_messages(GROUP, None, usize::MAX).unwrap().len(),
        1000
    );
}

#[test]
fn get_message_missing_is_none() {
    let store = store();
    assert_eq!(store.get_message(&key(DIRECT, "x", false)).unwrap(), None);
    store.upsert_message(&text(DIRECT, "x", 1, "a")).unwrap();
    assert_eq!(store.get_message(&key(DIRECT, "x", true)).unwrap(), None);
}

#[test]
fn list_messages_paginates_stably_with_equal_timestamps() {
    let store = store();
    // Doze mensagens, quatro por segundo, inseridas fora de ordem.
    let mut all = Vec::new();
    for ts in [30, 10, 20] {
        for id in ["d", "b", "a", "c"] {
            let mut msg = text(DIRECT, &format!("{ts}{id}"), ts, id);
            msg.key.from_me = id == "b";
            all.push(msg);
        }
    }
    // Mesma id e timestamp, só from_me diferente.
    let mut twin = text(DIRECT, "20a", 20, "gêmea");
    twin.key.from_me = true;
    all.push(twin);
    store.upsert_messages(&all).unwrap();
    store
        .upsert_message(&text(GROUP, "outro", 999, "outro chat"))
        .unwrap();

    let expected = [
        "10a", "10b", "10c", "10d", "20a", "20a", "20b", "20c", "20d", "30a", "30b", "30c", "30d",
    ];
    let full = store.list_messages(DIRECT, None, 100).unwrap();
    assert_eq!(ids(&full), expected);
    assert!(!full[4].key.from_me && full[5].key.from_me);

    // Páginas de 3 de trás para frente cobrem tudo, sem repetir nem pular.
    let mut pages = Vec::new();
    let mut before: Option<MessageKey> = None;
    loop {
        let page = store.list_messages(DIRECT, before.as_ref(), 3).unwrap();
        if page.is_empty() {
            break;
        }
        assert!(page.windows(2).all(|w| w[0].timestamp <= w[1].timestamp));
        before = Some(page[0].key.clone());
        pages.push(page);
    }
    assert_eq!(pages[0].len(), 3);
    let stitched: Vec<Message> = pages.into_iter().rev().flatten().collect();
    assert_eq!(stitched, full);

    assert!(store.list_messages(DIRECT, None, 0).unwrap().is_empty());
    let latest = store.list_messages(DIRECT, None, 2).unwrap();
    assert_eq!(ids(&latest), ["30c", "30d"]);
    // Cursor inexistente ou de outro chat.
    let ghost = key(DIRECT, "fantasma", false);
    assert!(
        store
            .list_messages(DIRECT, Some(&ghost), 10)
            .unwrap()
            .is_empty()
    );
    let foreign = key(GROUP, "outro", false);
    assert!(
        store
            .list_messages(DIRECT, Some(&foreign), 10)
            .unwrap()
            .is_empty()
    );
    assert!(
        store
            .list_messages("vazio@g.us", None, 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn list_messages_includes_reactions() {
    let store = store();
    store.upsert_message(&text(DIRECT, "m1", 1, "a")).unwrap();
    store
        .set_reaction(&key(DIRECT, "m1", false), "x@s.whatsapp.net", Some("👍"), 3)
        .unwrap();
    let page = store.list_messages(DIRECT, None, 10).unwrap();
    assert_eq!(page[0].reactions.len(), 1);
}

#[test]
fn set_message_status_never_regresses() {
    use MessageStatus::*;
    let store = store();
    let mut msg = text(DIRECT, "m1", 1, "oi");
    msg.key.from_me = true;
    msg.status = Pending;
    store.upsert_message(&msg).unwrap();
    let status = || store.get_message(&msg.key).unwrap().unwrap().status;

    store.set_message_status(&msg.key, Sent).unwrap();
    assert_eq!(status(), Sent);
    store.set_message_status(&msg.key, Read).unwrap();
    assert_eq!(status(), Read);
    for older in [Delivered, Sent, Pending, Failed] {
        store.set_message_status(&msg.key, older).unwrap();
        assert_eq!(status(), Read, "{older:?}");
    }
    store.set_message_status(&msg.key, Played).unwrap();
    assert_eq!(status(), Played);

    // Pending → Failed é a única descida permitida.
    let mut other = text(DIRECT, "m2", 2, "falha");
    other.key.from_me = true;
    other.status = Pending;
    store.upsert_message(&other).unwrap();
    store.set_message_status(&other.key, Failed).unwrap();
    assert_eq!(
        store.get_message(&other.key).unwrap().unwrap().status,
        Failed
    );
    // Uma confirmação tardia do servidor ainda vale.
    store.set_message_status(&other.key, Delivered).unwrap();
    assert_eq!(
        store.get_message(&other.key).unwrap().unwrap().status,
        Delivered
    );
    store.set_message_status(&other.key, Failed).unwrap();
    assert_eq!(
        store.get_message(&other.key).unwrap().unwrap().status,
        Delivered
    );

    // Mensagem inexistente: nada a fazer, sem erro.
    store
        .set_message_status(&key(DIRECT, "x", true), Read)
        .unwrap();
}

#[test]
fn set_message_content_edit_and_revoke_update_preview() {
    let store = store();
    store
        .upsert_message(&text(DIRECT, "old", 1, "antiga"))
        .unwrap();
    store
        .upsert_message(&text(DIRECT, "new", 2, "recente"))
        .unwrap();

    let new_key = key(DIRECT, "new", false);
    store
        .set_message_content(&new_key, &MessageContent::Text("editada".to_owned()), true)
        .unwrap();
    let got = store.get_message(&new_key).unwrap().unwrap();
    assert!(got.edited);
    assert_eq!(got.content, MessageContent::Text("editada".to_owned()));
    let chat = store.get_chat(DIRECT).unwrap().unwrap();
    assert_eq!(chat.last_preview.as_deref(), Some("editada"));
    assert_eq!(chat.last_ts, 2);

    store
        .set_message_content(&new_key, &MessageContent::Revoked, false)
        .unwrap();
    let got = store.get_message(&new_key).unwrap().unwrap();
    assert_eq!(got.content, MessageContent::Revoked);
    assert!(!got.edited);
    assert_eq!(
        store
            .get_chat(DIRECT)
            .unwrap()
            .unwrap()
            .last_preview
            .as_deref(),
        Some("🚫 Mensagem apagada")
    );

    // Editar uma mensagem antiga não muda o resumo.
    store
        .set_message_content(
            &key(DIRECT, "old", false),
            &MessageContent::Text("antiga editada".to_owned()),
            true,
        )
        .unwrap();
    assert_eq!(
        store
            .get_chat(DIRECT)
            .unwrap()
            .unwrap()
            .last_preview
            .as_deref(),
        Some("🚫 Mensagem apagada")
    );

    // Mensagem inexistente: sem erro e sem criar nada.
    store
        .set_message_content(&key(GROUP, "x", false), &MessageContent::Revoked, false)
        .unwrap();
    assert_eq!(store.get_chat(GROUP).unwrap(), None);
}

#[test]
fn set_message_content_keeps_downloaded_file_on_caption_edit() {
    let store = store();
    let k = key(DIRECT, "m1", true);
    let mut msg = message(
        DIRECT,
        "m1",
        1,
        MessageContent::Media(media(MediaKind::Video)),
    );
    msg.key.from_me = true;
    store.upsert_message(&msg).unwrap();

    let mut edited = media(MediaKind::Video);
    edited.caption = Some("legenda editada".to_owned());
    edited.local_path = None;
    store
        .set_message_content(&k, &MessageContent::Media(edited), true)
        .unwrap();
    let got = store.get_message(&k).unwrap().unwrap();
    let m = media_of(&got);
    assert_eq!(m.caption.as_deref(), Some("legenda editada"));
    assert_eq!(
        m.local_path.as_deref(),
        Some(Path::new(r"C:\midia\foto.jpg"))
    );
    assert_eq!(
        store
            .get_chat(DIRECT)
            .unwrap()
            .unwrap()
            .last_preview
            .as_deref(),
        Some("🎥 Vídeo: legenda editada")
    );
}

#[test]
fn set_media_path_only_on_media() {
    let store = store();
    let mut no_path = media(MediaKind::Document);
    no_path.local_path = None;
    store
        .upsert_message(&message(DIRECT, "doc", 1, MessageContent::Media(no_path)))
        .unwrap();
    store
        .upsert_message(&text(DIRECT, "txt", 2, "texto"))
        .unwrap();

    let doc = key(DIRECT, "doc", false);
    store
        .set_media_path(&doc, Path::new(r"C:\docs\a.pdf"))
        .unwrap();
    let got = store.get_message(&doc).unwrap().unwrap();
    assert_eq!(
        media_of(&got).local_path.as_deref(),
        Some(Path::new(r"C:\docs\a.pdf"))
    );
    // set_media_path explícito substitui o caminho anterior.
    store.set_media_path(&doc, Path::new(r"D:\b.pdf")).unwrap();
    let got = store.get_message(&doc).unwrap().unwrap();
    assert_eq!(
        media_of(&got).local_path.as_deref(),
        Some(Path::new(r"D:\b.pdf"))
    );

    let txt = key(DIRECT, "txt", false);
    store.set_media_path(&txt, Path::new(r"C:\x")).unwrap();
    assert_eq!(
        store.get_message(&txt).unwrap().unwrap().content,
        MessageContent::Text("texto".to_owned())
    );
    store
        .set_media_path(&key(DIRECT, "nada", false), Path::new("x"))
        .unwrap();
}

#[test]
fn set_reaction_add_replace_remove() {
    let store = store();
    let k = key(GROUP, "m1", false);
    store.upsert_message(&text(GROUP, "m1", 1, "a")).unwrap();
    let reactions = || store.get_message(&k).unwrap().unwrap().reactions;

    store
        .set_reaction(&k, "x@s.whatsapp.net", Some("👍"), 10)
        .unwrap();
    store
        .set_reaction(&k, "y@s.whatsapp.net", Some("❤️"), 11)
        .unwrap();
    store
        .set_reaction(&k, "x@s.whatsapp.net", Some("😮"), 12)
        .unwrap();
    assert_eq!(
        reactions(),
        vec![
            Reaction {
                sender: "y@s.whatsapp.net".to_owned(),
                emoji: "❤️".to_owned(),
                ts: 11
            },
            Reaction {
                sender: "x@s.whatsapp.net".to_owned(),
                emoji: "😮".to_owned(),
                ts: 12
            },
        ]
    );

    store
        .set_reaction(&k, "x@s.whatsapp.net", None, 13)
        .unwrap();
    assert_eq!(reactions().len(), 1);
    // Emoji vazio também remove, como no protocolo.
    store
        .set_reaction(&k, "y@s.whatsapp.net", Some(""), 14)
        .unwrap();
    assert!(reactions().is_empty());
    // Remover o que não existe não falha.
    store
        .set_reaction(&k, "z@s.whatsapp.net", None, 15)
        .unwrap();

    // Reação a mensagem desconhecida é ignorada.
    let ghost = key(GROUP, "fantasma", false);
    store
        .set_reaction(&ghost, "x@s.whatsapp.net", Some("👍"), 1)
        .unwrap();
    assert_eq!(store.get_message(&ghost).unwrap(), None);
}

// ---------------------------------------------------------------------------
// Contatos e nomes

#[test]
fn upsert_contact_none_does_not_erase() {
    let store = store();
    assert_eq!(store.get_contact(DIRECT).unwrap(), None);
    store
        .upsert_contact(&Contact {
            jid: DIRECT.to_owned(),
            name: Some("Mãe".to_owned()),
            push_name: None,
            avatar_path: Some(PathBuf::from(r"C:\avatares\mae.jpg")),
        })
        .unwrap();
    store
        .upsert_contact(&Contact {
            jid: DIRECT.to_owned(),
            name: None,
            push_name: Some("Maria".to_owned()),
            avatar_path: None,
        })
        .unwrap();
    assert_eq!(
        store.get_contact(DIRECT).unwrap(),
        Some(Contact {
            jid: DIRECT.to_owned(),
            name: Some("Mãe".to_owned()),
            push_name: Some("Maria".to_owned()),
            avatar_path: Some(PathBuf::from(r"C:\avatares\mae.jpg")),
        })
    );
    store
        .upsert_contact(&Contact {
            jid: DIRECT.to_owned(),
            name: Some("Mamãe".to_owned()),
            push_name: None,
            avatar_path: None,
        })
        .unwrap();
    assert_eq!(
        store.get_contact(DIRECT).unwrap().unwrap().name.as_deref(),
        Some("Mamãe")
    );
}

#[test]
fn list_contacts_returns_all_sorted_by_name() {
    let store = store();
    for (jid, name, push) in [
        ("3@s.whatsapp.net", Some("carla"), None),
        ("1@s.whatsapp.net", None, Some("Bruno")),
        ("2@s.whatsapp.net", Some("Ana"), Some("Zé")),
    ] {
        store
            .upsert_contact(&Contact {
                jid: jid.to_owned(),
                name: name.map(str::to_owned),
                push_name: push.map(str::to_owned),
                avatar_path: None,
            })
            .unwrap();
    }
    let jids: Vec<String> = store
        .list_contacts()
        .unwrap()
        .into_iter()
        .map(|c| c.jid)
        .collect();
    assert_eq!(
        jids,
        ["2@s.whatsapp.net", "1@s.whatsapp.net", "3@s.whatsapp.net"]
    );
}

#[test]
fn display_name_fallbacks() {
    let store = store();
    // Nada conhecido: número; grupo e canal sem nome não viram "+número".
    assert_eq!(store.display_name(DIRECT), "+5511999999999");
    assert_eq!(store.display_name("120363000000000001@g.us"), "Grupo");
    assert_eq!(store.display_name("120363000000000002@newsletter"), "Canal");

    // Só o chat tem nome.
    store
        .patch_chat(
            DIRECT,
            &ChatPatch {
                name: Some("Nome do chat".to_owned()),
                ..ChatPatch::default()
            },
        )
        .unwrap();
    assert_eq!(store.display_name(DIRECT), "Nome do chat");

    // push_name vence o nome do chat direto; nome da agenda vence o push_name.
    let mut contact = Contact {
        jid: DIRECT.to_owned(),
        name: None,
        push_name: Some("Perfil".to_owned()),
        avatar_path: None,
    };
    store.upsert_contact(&contact).unwrap();
    assert_eq!(store.display_name(DIRECT), "Perfil");
    contact.name = Some("Agenda".to_owned());
    store.upsert_contact(&contact).unwrap();
    assert_eq!(store.display_name(DIRECT), "Agenda");

    // Em grupos o assunto vence tudo.
    store
        .upsert_contact(&Contact {
            jid: GROUP.to_owned(),
            name: Some("Contato".to_owned()),
            push_name: None,
            avatar_path: None,
        })
        .unwrap();
    assert_eq!(store.display_name(GROUP), "Contato");
    store
        .patch_chat(
            GROUP,
            &ChatPatch {
                name: Some("Assunto".to_owned()),
                ..ChatPatch::default()
            },
        )
        .unwrap();
    assert_eq!(store.display_name(GROUP), "Assunto");

    // Sufixo de dispositivo some do número.
    assert_eq!(store.display_name("5511777:12@s.whatsapp.net"), "+5511777");
}

#[test]
fn store_is_shareable_across_threads() {
    let store = std::sync::Arc::new(store());
    let handles: Vec<_> = (0..4)
        .map(|t| {
            let store = store.clone();
            std::thread::spawn(move || {
                for i in 0..50 {
                    store
                        .upsert_message(&text(DIRECT, &format!("t{t}-{i}"), i, "x"))
                        .unwrap();
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(store.list_messages(DIRECT, None, 1000).unwrap().len(), 200);
}

// ---------------------------------------------------------------------------
// Apagar, limpar, temporárias, mesclar

const LID: &str = "100000000000001@lid";

fn mine(chat: &str, id: &str, ts: i64, body: &str) -> Message {
    let mut m = text(chat, id, ts, body);
    m.key.from_me = true;
    m.sender = "5511900000000@s.whatsapp.net".to_owned();
    m
}

#[test]
fn migration_from_v1_keeps_data_and_adds_ephemeral() {
    let dir = TempDir::new();
    let path = dir.path().join("chats.db");
    std::fs::create_dir_all(dir.path()).unwrap();
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(super::MIGRATIONS[0]).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO chats (jid, kind, name) VALUES (?1, 0, 'Antigo')",
            [DIRECT],
        )
        .unwrap();
    }
    let store = SqliteChatStore::open(&path).unwrap();
    assert_eq!(
        store.get_chat(DIRECT).unwrap().unwrap().name.as_deref(),
        Some("Antigo")
    );
    assert_eq!(store.chat_ephemeral(DIRECT).unwrap(), None);
    store.set_chat_ephemeral(DIRECT, Some(86_400)).unwrap();
    assert_eq!(store.chat_ephemeral(DIRECT).unwrap(), Some(86_400));
}

#[test]
fn delete_message_recomputes_summary() {
    let store = store();
    store
        .upsert_message(&text(DIRECT, "a", 10, "primeira"))
        .unwrap();
    store
        .upsert_message(&text(DIRECT, "b", 20, "segunda"))
        .unwrap();
    store
        .set_reaction(&key(DIRECT, "b", false), DIRECT, Some("👍"), 21)
        .unwrap();

    store.delete_message(&key(DIRECT, "b", false)).unwrap();
    assert_eq!(store.get_message(&key(DIRECT, "b", false)).unwrap(), None);
    let chat = store.get_chat(DIRECT).unwrap().unwrap();
    assert_eq!(chat.last_ts, 10);
    assert_eq!(chat.last_preview.as_deref(), Some("primeira"));

    // Chave inexistente ou de outra autoria não é erro nem apaga nada.
    store.delete_message(&key(DIRECT, "a", true)).unwrap();
    store.delete_message(&key(DIRECT, "zzz", false)).unwrap();
    assert_eq!(ids(&store.list_messages(DIRECT, None, 10).unwrap()), ["a"]);

    store.delete_message(&key(DIRECT, "a", false)).unwrap();
    let chat = store.get_chat(DIRECT).unwrap().unwrap();
    assert_eq!((chat.last_ts, chat.last_preview), (0, None));
}

#[test]
fn clear_chat_respects_range_and_unread() {
    let store = store();
    store.upsert_message(&text(DIRECT, "a", 10, "a")).unwrap();
    store.upsert_message(&mine(DIRECT, "b", 20, "b")).unwrap();
    store.upsert_message(&text(DIRECT, "c", 30, "c")).unwrap();
    store.upsert_message(&text(GROUP, "g", 15, "g")).unwrap();
    store.add_unread(DIRECT, 2).unwrap();

    store.clear_chat(DIRECT, Some(20)).unwrap();
    assert_eq!(ids(&store.list_messages(DIRECT, None, 10).unwrap()), ["c"]);
    let chat = store.get_chat(DIRECT).unwrap().unwrap();
    // Sobrou uma recebida: o contador fica.
    assert_eq!(chat.unread, 2);
    assert_eq!(chat.last_ts, 30);

    store.clear_chat(DIRECT, None).unwrap();
    assert!(store.list_messages(DIRECT, None, 10).unwrap().is_empty());
    let chat = store.get_chat(DIRECT).unwrap().unwrap();
    assert_eq!((chat.unread, chat.last_ts, chat.last_preview), (0, 0, None));
    // Outras conversas não são afetadas.
    assert_eq!(store.list_messages(GROUP, None, 10).unwrap().len(), 1);
}

#[test]
fn clear_all_wipes_everything() {
    let store = store();
    store.upsert_message(&text(DIRECT, "a", 10, "a")).unwrap();
    store
        .set_reaction(&key(DIRECT, "a", false), DIRECT, Some("😀"), 11)
        .unwrap();
    store
        .upsert_contact(&Contact {
            jid: DIRECT.to_owned(),
            name: Some("Fulano".to_owned()),
            push_name: None,
            avatar_path: None,
        })
        .unwrap();
    store.clear_all().unwrap();
    assert!(store.list_chats().unwrap().is_empty());
    assert!(store.list_contacts().unwrap().is_empty());
    let reactions: i64 = store
        .lock()
        .query_row("SELECT COUNT(*) FROM reactions", [], |row| row.get(0))
        .unwrap();
    assert_eq!(reactions, 0);
    // Continua utilizável depois.
    store.upsert_message(&text(DIRECT, "b", 20, "b")).unwrap();
    assert_eq!(store.list_chats().unwrap().len(), 1);
}

#[test]
fn clear_avatar_keeps_names() {
    let store = store();
    store
        .upsert_contact(&Contact {
            jid: DIRECT.to_owned(),
            name: Some("Fulano".to_owned()),
            push_name: Some("Fu".to_owned()),
            avatar_path: Some(PathBuf::from(r"C:\a\b.jpg")),
        })
        .unwrap();
    store.clear_avatar(DIRECT).unwrap();
    let contact = store.get_contact(DIRECT).unwrap().unwrap();
    assert_eq!(contact.avatar_path, None);
    assert_eq!(contact.name.as_deref(), Some("Fulano"));
    assert_eq!(contact.push_name.as_deref(), Some("Fu"));
    store.clear_avatar("ninguem@s.whatsapp.net").unwrap();
}

#[test]
fn ephemeral_setting_roundtrip() {
    let store = store();
    // Sem conversa não grava (nem cria a conversa).
    store.set_chat_ephemeral(GROUP, Some(604_800)).unwrap();
    assert_eq!(store.get_chat(GROUP).unwrap(), None);
    assert_eq!(store.chat_ephemeral(GROUP).unwrap(), None);

    store.patch_chat(GROUP, &ChatPatch::default()).unwrap();
    store.set_chat_ephemeral(GROUP, Some(604_800)).unwrap();
    assert_eq!(store.chat_ephemeral(GROUP).unwrap(), Some(604_800));
    store.set_chat_ephemeral(GROUP, Some(0)).unwrap();
    assert_eq!(store.chat_ephemeral(GROUP).unwrap(), None);
    store.set_chat_ephemeral(GROUP, Some(86_400)).unwrap();
    store.set_chat_ephemeral(GROUP, None).unwrap();
    assert_eq!(store.chat_ephemeral(GROUP).unwrap(), None);
}

#[test]
fn merge_chat_moves_messages_and_metadata() {
    let store = store();
    // Conversa LID com nome, não lidas, reação e uma mensagem repetida.
    store
        .patch_chat(
            LID,
            &ChatPatch {
                name: Some("Nome do histórico".to_owned()),
                unread: Some(2),
                archived: Some(true),
                ..ChatPatch::default()
            },
        )
        .unwrap();
    store
        .upsert_message(&text(LID, "l1", 10, "do lid"))
        .unwrap();
    let mut quoting = text(LID, "l2", 40, "mais nova");
    quoting.quoted = Some(Quoted {
        id: "l1".to_owned(),
        sender: LID.to_owned(),
        preview: "do lid".to_owned(),
        chat: None,
    });
    store.upsert_message(&quoting).unwrap();
    store
        .upsert_message(&text(LID, "dup", 20, "versão lid"))
        .unwrap();
    store
        .set_reaction(&key(LID, "l1", false), LID, Some("❤️"), 11)
        .unwrap();
    store.set_chat_ephemeral(LID, Some(86_400)).unwrap();

    store
        .upsert_message(&text(DIRECT, "p1", 30, "do telefone"))
        .unwrap();
    store
        .upsert_message(&text(DIRECT, "dup", 20, "versão telefone"))
        .unwrap();
    store.add_unread(DIRECT, 1).unwrap();

    store.merge_chat(LID, DIRECT).unwrap();

    assert_eq!(store.get_chat(LID).unwrap(), None);
    let messages = store.list_messages(DIRECT, None, 10).unwrap();
    assert_eq!(ids(&messages), ["l1", "dup", "p1", "l2"]);
    let l1 = &messages[0];
    assert_eq!(l1.sender, DIRECT);
    assert_eq!(l1.reactions.len(), 1);
    assert_eq!(l1.reactions[0].sender, DIRECT);
    assert_eq!(
        messages[1].content,
        MessageContent::Text("versão telefone".into())
    );
    assert_eq!(messages[3].quoted.as_ref().unwrap().sender, DIRECT);

    let chat = store.get_chat(DIRECT).unwrap().unwrap();
    assert_eq!(chat.unread, 3);
    assert_eq!(chat.name.as_deref(), Some("Nome do histórico"));
    // O destino já existia: o arquivamento dele vale.
    assert!(!chat.archived);
    assert_eq!(chat.last_ts, 40);
    assert_eq!(chat.last_preview.as_deref(), Some("mais nova"));
    assert_eq!(store.chat_ephemeral(DIRECT).unwrap(), Some(86_400));

    // Sem origem ou origem = destino: nada muda.
    store.merge_chat(LID, DIRECT).unwrap();
    store.merge_chat(DIRECT, DIRECT).unwrap();
    assert_eq!(store.list_messages(DIRECT, None, 10).unwrap().len(), 4);
}

#[test]
fn merge_chat_into_new_target_keeps_flags_and_name_preference() {
    let store = store();
    store
        .patch_chat(
            LID,
            &ChatPatch {
                name: Some("Do LID".to_owned()),
                archived: Some(true),
                pinned: Some(true),
                muted_until: Some(Some(i64::MAX)),
                ..ChatPatch::default()
            },
        )
        .unwrap();
    store.upsert_message(&mine(LID, "m", 5, "oi")).unwrap();
    store.merge_chat(LID, DIRECT).unwrap();
    let chat = store.get_chat(DIRECT).unwrap().unwrap();
    assert_eq!(chat.kind, ChatKind::Direct);
    assert!(chat.archived && chat.pinned);
    assert_eq!(chat.muted_until, Some(i64::MAX));
    assert_eq!(chat.name.as_deref(), Some("Do LID"));
    // Remetente da própria conta não muda.
    let m = store.get_message(&key(DIRECT, "m", true)).unwrap().unwrap();
    assert_eq!(m.sender, "5511900000000@s.whatsapp.net");

    // Nome do destino vence o da origem.
    store
        .patch_chat(
            LID,
            &ChatPatch {
                name: Some("Outro".to_owned()),
                ..ChatPatch::default()
            },
        )
        .unwrap();
    store.merge_chat(LID, DIRECT).unwrap();
    assert_eq!(
        store.get_chat(DIRECT).unwrap().unwrap().name.as_deref(),
        Some("Do LID")
    );
}

// ---------------------------------------------------------------------------
// Lista com a última mensagem e galeria

/// Store que só implementa o obrigatório, delegando ao SQLite: exercita as implementações
/// padrão do trait para comparar com as consultas próprias do SQLite.
struct Plain(SqliteChatStore);

impl ChatStore for Plain {
    fn patch_chat(&self, jid: &str, patch: &ChatPatch) -> anyhow::Result<()> {
        self.0.patch_chat(jid, patch)
    }
    fn get_chat(&self, jid: &str) -> anyhow::Result<Option<emberzap_core::Chat>> {
        self.0.get_chat(jid)
    }
    fn list_chats(&self) -> anyhow::Result<Vec<emberzap_core::Chat>> {
        self.0.list_chats()
    }
    fn add_unread(&self, jid: &str, count: u32) -> anyhow::Result<()> {
        self.0.add_unread(jid, count)
    }
    fn delete_chat(&self, jid: &str) -> anyhow::Result<()> {
        self.0.delete_chat(jid)
    }
    fn upsert_message(&self, message: &Message) -> anyhow::Result<bool> {
        self.0.upsert_message(message)
    }
    fn upsert_messages(&self, messages: &[Message]) -> anyhow::Result<usize> {
        self.0.upsert_messages(messages)
    }
    fn get_message(&self, key: &MessageKey) -> anyhow::Result<Option<Message>> {
        self.0.get_message(key)
    }
    fn list_messages(
        &self,
        chat: &str,
        before: Option<&MessageKey>,
        limit: usize,
    ) -> anyhow::Result<Vec<Message>> {
        self.0.list_messages(chat, before, limit)
    }
    fn set_message_status(&self, key: &MessageKey, status: MessageStatus) -> anyhow::Result<()> {
        self.0.set_message_status(key, status)
    }
    fn set_message_content(
        &self,
        key: &MessageKey,
        content: &MessageContent,
        edited: bool,
    ) -> anyhow::Result<()> {
        self.0.set_message_content(key, content, edited)
    }
    fn set_media_path(&self, key: &MessageKey, path: &Path) -> anyhow::Result<()> {
        self.0.set_media_path(key, path)
    }
    fn set_reaction(
        &self,
        key: &MessageKey,
        sender: &str,
        emoji: Option<&str>,
        ts: i64,
    ) -> anyhow::Result<()> {
        self.0.set_reaction(key, sender, emoji, ts)
    }
    fn upsert_contact(&self, contact: &Contact) -> anyhow::Result<()> {
        self.0.upsert_contact(contact)
    }
    fn get_contact(&self, jid: &str) -> anyhow::Result<Option<Contact>> {
        self.0.get_contact(jid)
    }
    fn list_contacts(&self) -> anyhow::Result<Vec<Contact>> {
        self.0.list_contacts()
    }
    fn chat_ephemeral(&self, jid: &str) -> anyhow::Result<Option<u32>> {
        self.0.chat_ephemeral(jid)
    }
}

fn strip_heavy(mut overview: Vec<ChatOverview>) -> Vec<ChatOverview> {
    for row in &mut overview {
        if let Some(MessageContent::Media(media)) = row.last.as_mut().map(|m| &mut m.content) {
            media.thumbnail = None;
            media.opaque.clear();
        }
    }
    overview
}

#[test]
fn chats_with_last_brings_latest_message_and_ephemeral() {
    let store = store();
    store
        .upsert_message(&text(DIRECT, "a", 10, "primeira"))
        .unwrap();
    let mut photo = message(
        DIRECT,
        "b",
        20,
        MessageContent::Media(media(MediaKind::Image)),
    );
    photo.reactions.push(Reaction {
        sender: GROUP.into(),
        emoji: "👍".into(),
        ts: 21,
    });
    store.upsert_message(&photo).unwrap();
    // Mesmo segundo: desempata por id, como a paginação.
    store.upsert_message(&text(GROUP, "x", 30, "x")).unwrap();
    store.upsert_message(&text(GROUP, "y", 30, "y")).unwrap();
    store
        .patch_chat("vazia@s.whatsapp.net", &ChatPatch::default())
        .unwrap();
    store.set_chat_ephemeral(GROUP, Some(86_400)).unwrap();
    store
        .patch_chat(
            DIRECT,
            &ChatPatch {
                pinned: Some(true),
                ..Default::default()
            },
        )
        .unwrap();

    let rows = store.list_chats_with_last().unwrap();
    let jids: Vec<&str> = rows.iter().map(|r| r.chat.jid.as_str()).collect();
    assert_eq!(jids, [DIRECT, GROUP, "vazia@s.whatsapp.net"]);
    let direct = rows[0].last.as_ref().unwrap();
    assert_eq!(direct.key.id, "b");
    assert!(direct.reactions.is_empty());
    let media = media_of(direct);
    assert_eq!(media.thumbnail, None, "a lista não carrega miniaturas");
    assert!(media.opaque.is_empty());
    assert_eq!(media.caption.as_deref(), Some("legenda"));
    assert_eq!(media.duration_secs, Some(42));
    assert_eq!(rows[1].last.as_ref().unwrap().key.id, "y");
    assert_eq!(rows[1].ephemeral_secs, Some(86_400));
    assert_eq!(rows[0].ephemeral_secs, None);
    assert!(rows[2].last.is_none());

    // Mesmo resultado da implementação padrão (a menos da miniatura).
    let plain = Plain(store);
    let default_rows = strip_heavy(ChatStore::list_chats_with_last(&plain).unwrap());
    assert_eq!(default_rows, rows);
}

#[test]
fn chats_with_last_is_one_fast_query() {
    const CHATS: usize = 3000;
    const PER_CHAT: usize = 20;
    let store = store();
    let mut batch = Vec::with_capacity(CHATS * PER_CHAT);
    for c in 0..CHATS {
        let chat = format!("55119{c:08}@s.whatsapp.net");
        for m in 0..PER_CHAT {
            let ts = 1_700_000_000 + (c * 7 + m * 13) as i64;
            let mut msg = if m % 5 == 0 {
                message(
                    &chat,
                    &format!("M{m:03}"),
                    ts,
                    MessageContent::Media(media(MediaKind::Image)),
                )
            } else {
                text(&chat, &format!("M{m:03}"), ts, "mensagem qualquer de teste")
            };
            msg.key.from_me = m % 2 == 0;
            batch.push(msg);
        }
    }
    store.upsert_messages(&batch).unwrap();

    // Aquece o cache de instruções, depois mede.
    let _ = store.list_chats_with_last().unwrap();
    let started = std::time::Instant::now();
    let rows = store.list_chats_with_last().unwrap();
    let elapsed = started.elapsed();
    assert_eq!(rows.len(), CHATS);
    assert!(
        rows.iter()
            .all(|r| r.last.as_ref().is_some_and(|m| m.key.id == "M019"))
    );
    eprintln!("list_chats_with_last: {CHATS} conversas x {PER_CHAT} mensagens em {elapsed:?}");
    // Folgado para debug em máquina lenta; em release fica bem abaixo de 50 ms.
    let budget = if cfg!(debug_assertions) { 500 } else { 50 };
    assert!(
        elapsed.as_millis() < budget,
        "lento demais: {elapsed:?} (limite {budget} ms)"
    );
}

fn doc(chat: &str, id: &str, ts: i64, name: &str, size: u64) -> Message {
    message(
        chat,
        id,
        ts,
        MessageContent::Media(Media {
            kind: MediaKind::Document,
            mime: "application/pdf".into(),
            file_name: Some(name.into()),
            size: Some(size),
            caption: None,
            duration_secs: None,
            width: None,
            height: None,
            thumbnail: None,
            local_path: None,
            opaque: Vec::new(),
        }),
    )
}

fn gallery_fixture() -> SqliteChatStore {
    let store = store();
    let mut image = media(MediaKind::Image);
    image.size = Some(500);
    image.caption = Some("Praia de Copacabana".into());
    let mut sticker = media(MediaKind::Sticker);
    sticker.caption = None;
    sticker.size = Some(10);
    let mut voice = media(MediaKind::Voice);
    voice.caption = None;
    let mut from_ana = text(GROUP, "l2", 60, "olha www.exemplo.com.br!");
    from_ana.sender = "5511888@s.whatsapp.net".into();
    from_ana.sender_name = Some("Ana".into());
    store
        .upsert_messages(&[
            message(DIRECT, "i1", 10, MessageContent::Media(image)),
            message(GROUP, "s1", 20, MessageContent::Media(sticker)),
            message(DIRECT, "v1", 30, MessageContent::Media(voice)),
            doc(DIRECT, "d1", 40, "Relatório.pdf", 2_000),
            doc(GROUP, "d2", 41, "contrato.pdf", 9_000),
            text(DIRECT, "l1", 50, "veja https://rust-lang.org agora"),
            from_ana,
            text(DIRECT, "t1", 70, "awww que fofo"),
            text(DIRECT, "t2", 80, "texto sem link"),
        ])
        .unwrap();
    store
        .upsert_contact(&Contact {
            jid: "5511888@s.whatsapp.net".into(),
            name: Some("Ana Beatriz".into()),
            push_name: None,
            avatar_path: None,
        })
        .unwrap();
    store
}

fn gallery_query(tab: GalleryTab) -> GalleryQuery {
    GalleryQuery {
        tab,
        chat: None,
        search: None,
        sort: GallerySort::Newest,
        cursor: None,
        limit: 50,
    }
}

#[test]
fn gallery_tabs_search_sort_and_cursor() {
    let store = gallery_fixture();
    let run = |q: &GalleryQuery| -> Vec<String> {
        let sqlite: Vec<String> = ids(&store.list_gallery(q).unwrap())
            .into_iter()
            .map(str::to_owned)
            .collect();
        sqlite
    };
    assert_eq!(run(&gallery_query(GalleryTab::Media)), ["s1", "i1"]);
    assert_eq!(run(&gallery_query(GalleryTab::Documents)), ["d2", "d1"]);
    assert_eq!(run(&gallery_query(GalleryTab::Links)), ["l2", "l1"]);

    let mut q = gallery_query(GalleryTab::Media);
    q.sort = GallerySort::Oldest;
    assert_eq!(run(&q), ["i1", "s1"]);
    q.chat = Some(DIRECT.into());
    assert_eq!(run(&q), ["i1"]);

    let mut q = gallery_query(GalleryTab::Documents);
    q.sort = GallerySort::Largest;
    assert_eq!(run(&q), ["d2", "d1"]);
    q.search = Some("RELAT".into());
    assert_eq!(run(&q), ["d1"]);

    let mut q = gallery_query(GalleryTab::Media);
    q.search = Some("copacabana".into());
    assert_eq!(run(&q), ["i1"]);
    let mut q = gallery_query(GalleryTab::Links);
    q.search = Some("beatriz".into());
    assert_eq!(run(&q), ["l2"], "busca pelo nome salvo de quem enviou");
    q.search = Some("100%_".into());
    assert!(run(&q).is_empty(), "% e _ são literais");

    // Paginação: uma por vez, sem pular nem repetir.
    let mut q = gallery_query(GalleryTab::Documents);
    q.limit = 1;
    assert_eq!(run(&q), ["d2"]);
    q.cursor = Some(key(GROUP, "d2", false));
    assert_eq!(run(&q), ["d1"]);
    q.cursor = Some(key(DIRECT, "d1", false));
    assert!(run(&q).is_empty());
    q.cursor = Some(key(DIRECT, "nao-existe", false));
    assert!(run(&q).is_empty());

    // Links com limite 1 pulam o falso positivo do pré-filtro.
    let mut q = gallery_query(GalleryTab::Links);
    q.limit = 1;
    q.cursor = Some(key(GROUP, "l2", false));
    assert_eq!(run(&q), ["l1"]);
}

#[test]
fn gallery_default_matches_sqlite() {
    let plain = Plain(gallery_fixture());
    for tab in [GalleryTab::Media, GalleryTab::Documents, GalleryTab::Links] {
        for sort in [
            GallerySort::Newest,
            GallerySort::Oldest,
            GallerySort::Largest,
        ] {
            for search in [None, Some("pdf"), Some("ana")] {
                let mut q = gallery_query(tab);
                q.sort = sort;
                q.search = search.map(str::to_owned);
                let sqlite = plain.0.list_gallery(&q).unwrap();
                let default = ChatStore::list_gallery(&plain, &q).unwrap();
                assert_eq!(ids(&sqlite), ids(&default), "{tab:?} {sort:?} {search:?}");
                if let Some(first) = sqlite.first() {
                    q.cursor = Some(first.key.clone());
                    assert_eq!(
                        ids(&plain.0.list_gallery(&q).unwrap()),
                        ids(&ChatStore::list_gallery(&plain, &q).unwrap())
                    );
                }
            }
        }
    }
}

#[test]
fn receipts_only_move_forward_and_keep_first_time() {
    let store = store();
    let k = key(GROUP, "out1", true);
    let ana = "5511888@s.whatsapp.net";
    let bia = "5511777@s.whatsapp.net";
    store
        .record_receipt(&k, ana, MessageStatus::Delivered, 10)
        .unwrap();
    store
        .record_receipt(&k, ana, MessageStatus::Read, 20)
        .unwrap();
    // Entregue atrasado não desfaz a leitura nem troca o horário.
    store
        .record_receipt(&k, ana, MessageStatus::Delivered, 30)
        .unwrap();
    // Lida sem entregue antes: a entrega fica com o horário da leitura.
    store
        .record_receipt(&k, bia, MessageStatus::Read, 15)
        .unwrap();
    store
        .record_receipt(&k, bia, MessageStatus::Sent, 16)
        .unwrap();
    let rows = store.message_receipts(&k).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].participant, ana);
    assert_eq!(
        (rows[0].delivered_at, rows[0].read_at, rows[0].played_at),
        (Some(10), Some(20), None)
    );
    assert_eq!(rows[1].participant, bia);
    assert_eq!(
        (rows[1].delivered_at, rows[1].read_at),
        (Some(15), Some(15))
    );
    assert!(
        store
            .message_receipts(&key(GROUP, "outra", true))
            .unwrap()
            .is_empty()
    );
}

fn photo(id: &str, ts: i64, (w, h): (u32, u32), thumb: &[u8], path: &str) -> Message {
    let mut m = media(MediaKind::Image);
    m.width = Some(w);
    m.height = Some(h);
    m.size = Some(u64::from(w) * 10);
    m.thumbnail = Some(thumb.to_vec());
    m.local_path = Some(PathBuf::from(path));
    m.opaque = vec![1, w as u8];
    let mut msg = message(DIRECT, id, ts, MessageContent::Media(m));
    msg.key.from_me = true;
    msg
}

#[test]
fn hd_pairs_already_stored_become_one_message_with_the_hd_media() {
    let store = store();
    store
        .upsert_messages(&[
            photo("sd", 100, (720, 1280), &[1, 2, 3], r"C:\m\sd.jpg"),
            photo("hd", 101, (2252, 4000), &[1, 2, 3], r"C:\m\hd.jpg"),
            // Outra foto logo depois, mas com miniatura diferente: não é par.
            photo("outra", 102, (3000, 4000), &[9, 9], r"C:\m\outra.jpg"),
        ])
        .unwrap();
    store
        .set_reaction(&key(DIRECT, "sd", true), DIRECT, Some("❤️"), 103)
        .unwrap();
    store
        .lock()
        .execute_batch(super::hd_media::MIGRATION)
        .unwrap();

    let all = store.list_messages(DIRECT, None, 10).unwrap();
    assert_eq!(ids(&all), ["sd", "outra"]);
    let sd = &all[0];
    let m = media_of(sd);
    assert_eq!((m.width, m.height), (Some(2252), Some(4000)));
    assert_eq!(m.local_path.as_deref(), Some(Path::new(r"C:\m\hd.jpg")));
    assert_eq!(m.caption.as_deref(), Some("legenda"));
    assert_eq!(sd.reactions.len(), 1, "a reação da principal fica");
}

#[test]
fn upgrade_media_swaps_the_file_and_keeps_caption() {
    let store = store();
    store
        .upsert_message(&photo("sd", 100, (720, 1280), &[1, 2, 3], r"C:\m\sd.jpg"))
        .unwrap();
    let mut hd = media(MediaKind::Image);
    hd.width = Some(2252);
    hd.caption = None;
    hd.thumbnail = None;
    hd.local_path = None;
    assert!(store.upgrade_media(&key(DIRECT, "sd", true), &hd).unwrap());
    let m = media_of(
        &store
            .get_message(&key(DIRECT, "sd", true))
            .unwrap()
            .unwrap(),
    )
    .clone();
    assert_eq!(m.width, Some(2252));
    assert_eq!(
        m.local_path, None,
        "o arquivo da versão normal deixa de valer"
    );
    assert_eq!(m.caption.as_deref(), Some("legenda"));
    assert_eq!(m.thumbnail.as_deref(), Some(&[1u8, 2, 3][..]));
    assert!(!store.upgrade_media(&key(DIRECT, "nao", true), &hd).unwrap());
}

#[test]
fn link_previews_round_trip_and_keep_the_downloaded_image() {
    let store = store();
    let k = key(DIRECT, "l1", false);
    let mut p = emberzap_core::LinkPreview {
        url: "https://go.promozone.ai/x".into(),
        title: Some("3 camisas".into()),
        description: Some("Toque para ver".into()),
        thumbnail: Some(vec![0xFF, 0xD8]),
        hq: vec![1, 2, 3],
        hq_path: None,
    };
    store.set_link_preview(&k, &p).unwrap();
    store
        .set_link_preview_path(&k, Path::new(r"C:\m\link-l1.jpg"))
        .unwrap();
    // O histórico regrava a mesma prévia (sem caminho): o arquivo baixado continua.
    p.title = Some("3 camisas térmicas".into());
    store.set_link_preview(&k, &p).unwrap();
    let got = store.link_preview(&k).unwrap().unwrap();
    assert_eq!(got.title.as_deref(), Some("3 camisas térmicas"));
    assert_eq!(got.hq_path.as_deref(), Some(Path::new(r"C:\m\link-l1.jpg")));
    assert_eq!(got.hq, vec![1, 2, 3]);
    let all = store.link_previews(DIRECT).unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].0, k);
    assert!(store.link_previews(GROUP).unwrap().is_empty());
}

#[test]
fn pinned_messages_expire_unpin_and_keep_three() {
    let store = store();
    for (i, id) in ["p1", "p2", "p3", "p4"].iter().enumerate() {
        store
            .set_pin(&key(GROUP, id, false), 100 + i as i64, Some(1_000))
            .unwrap();
    }
    // Só as três mais recentes ficam, da mais nova para a mais antiga.
    let ids: Vec<String> = store
        .pinned_messages(GROUP, 500)
        .unwrap()
        .into_iter()
        .map(|(k, _)| k.id)
        .collect();
    assert_eq!(ids, ["p4", "p3", "p2"]);
    // Desafixar tira; passado o prazo, some da lista.
    store.set_pin(&key(GROUP, "p3", false), 200, None).unwrap();
    assert_eq!(store.pinned_messages(GROUP, 500).unwrap().len(), 2);
    assert!(store.pinned_messages(GROUP, 1_000).unwrap().is_empty());
    assert!(store.pinned_messages(DIRECT, 500).unwrap().is_empty());
}

#[test]
fn quote_from_another_chat_keeps_its_chat() {
    let store = store();
    let mut reply = message(DIRECT, "r1", 10, MessageContent::Text("Enviado".into()));
    reply.quoted = Some(Quoted {
        id: "g1".into(),
        sender: DIRECT.into(),
        preview: "alguém tem o .env?".into(),
        chat: Some(GROUP.into()),
    });
    store.upsert_message(&reply).unwrap();
    let got = store.get_message(&reply.key).unwrap().unwrap();
    assert_eq!(got.quoted.unwrap().chat.as_deref(), Some(GROUP));
}
