use std::time::{Duration, SystemTime};

use emberzap_core::{
    ChatPatch, ChatStore, Contact, Media, MediaKind, Message, MessageContent, MessageKey,
    MessageStatus, STATUS_BROADCAST, StatusContent, StatusItem,
};
use emberzap_store::SqliteChatStore;

use super::*;

/// Pasta temporária apagada no fim do teste.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("emberzap-storage-{name}-{nanos}"));
        std::fs::create_dir_all(dir.join("media")).unwrap();
        Self(dir)
    }

    fn media(&self) -> PathBuf {
        self.0.join("media")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const GROUP: &str = "120363000000000001@g.us";
const OTHER_GROUP: &str = "120363000000000002@g.us";
const FRIEND: &str = "5511988887777@s.whatsapp.net";
const CHANNEL: &str = "120363999999999999@newsletter";

fn message(chat: &str, id: &str, kind: MediaKind, path: Option<PathBuf>) -> Message {
    Message {
        key: MessageKey {
            chat: chat.into(),
            id: id.into(),
            from_me: false,
        },
        sender: FRIEND.into(),
        sender_name: None,
        timestamp: 10,
        content: MessageContent::Media(Media {
            kind,
            mime: String::new(),
            file_name: None,
            size: None,
            caption: None,
            duration_secs: None,
            width: None,
            height: None,
            thumbnail: None,
            local_path: path,
            opaque: vec![1],
        }),
        status: MessageStatus::Delivered,
        quoted: None,
        reactions: Vec::new(),
        edited: false,
    }
}

fn write(path: &Path, bytes: &[u8]) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    path.to_owned()
}

fn local_path(store: &dyn ChatStore, chat: &str, id: &str) -> Option<PathBuf> {
    let key = MessageKey {
        chat: chat.into(),
        id: id.into(),
        from_me: false,
    };
    match store.get_message(&key).unwrap().unwrap().content {
        MessageContent::Media(media) => media.local_path,
        _ => None,
    }
}

/// Longe o bastante no futuro para nada contar como recém-baixado.
fn later() -> SystemTime {
    SystemTime::now() + Duration::from_secs(3 * 24 * 60 * 60)
}

#[test]
fn folder_names_are_safe_on_windows() {
    assert_eq!(folder_name(Some("Família 👨‍👩‍👧"), GROUP), "Família 👨‍👩‍👧");
    assert_eq!(folder_name(Some("  a/b:c*?  "), GROUP), "a b c");
    assert_eq!(folder_name(Some("fim. "), GROUP), "fim");
    assert_eq!(folder_name(Some("CON"), GROUP), "CON_");
    assert_eq!(folder_name(Some("com1.txt"), GROUP), "com1.txt_");
    assert_eq!(folder_name(None, FRIEND), "5511988887777");
    assert_eq!(folder_name(Some("   "), FRIEND), "5511988887777");
    assert_eq!(
        folder_name(Some(&"x".repeat(90)), GROUP).chars().count(),
        60
    );
}

#[test]
fn old_flat_folder_is_organized_and_duplicates_join() {
    let tmp = TempDir::new("organize");
    let media_dir = tmp.media();
    let store = SqliteChatStore::open_in_memory().unwrap();
    store
        .patch_chat(
            GROUP,
            &ChatPatch {
                name: Some("Família".into()),
                ..ChatPatch::default()
            },
        )
        .unwrap();
    store
        .upsert_contact(&Contact {
            jid: FRIEND.into(),
            name: Some("Ana".into()),
            push_name: None,
            avatar_path: None,
        })
        .unwrap();

    // A mesma figurinha em dois grupos, a mesma foto num grupo e na conversa, e um arquivo
    // que nada usa.
    let s1 = write(&media_dir.join("S1.webp"), b"figurinha");
    let s2 = write(&media_dir.join("S2.webp"), b"figurinha");
    let p1 = write(&media_dir.join("P1.jpg"), b"foto");
    let p2 = write(&media_dir.join("P2.jpg"), b"foto");
    let orphan = write(&media_dir.join("velho.mp4"), b"sobra");
    let sound = write(&media_dir.join("stkaudio-S1.ogg"), b"som");
    store
        .upsert_messages(&[
            message(GROUP, "S1", MediaKind::Sticker, Some(s1.clone())),
            message(OTHER_GROUP, "S2", MediaKind::Sticker, Some(s2.clone())),
            message(GROUP, "P1", MediaKind::Image, Some(p1.clone())),
            message(FRIEND, "P2", MediaKind::Image, Some(p2.clone())),
        ])
        .unwrap();
    let status_file = write(&media_dir.join("status-X.jpg"), b"status");
    store
        .upsert_status(&StatusItem {
            key: MessageKey {
                chat: STATUS_BROADCAST.into(),
                id: "X".into(),
                from_me: false,
            },
            sender: FRIEND.into(),
            // Ainda vale (a limpeza abaixo usa um "agora" de três dias à frente).
            timestamp: i64::MAX / 2,
            content: StatusContent::Media(Media {
                local_path: Some(status_file.clone()),
                ..match message(FRIEND, "_", MediaKind::Image, None).content {
                    MessageContent::Media(m) => m,
                    _ => unreachable!(),
                }
            }),
            viewed: false,
        })
        .unwrap();

    let done = reorganize(&store, &media_dir)
        .unwrap()
        .expect("primeira vez");
    assert_eq!(done.deduplicated, 2, "{done:?}");

    let sticker = sticker_path(&media_dir, &Sha256::digest(b"figurinha"), "webp");
    assert_eq!(local_path(&store, GROUP, "S1").as_deref(), Some(&*sticker));
    assert_eq!(
        local_path(&store, OTHER_GROUP, "S2").as_deref(),
        Some(&*sticker)
    );
    assert!(sticker.is_file() && !s1.exists() && !s2.exists());

    let in_group = media_dir.join("groups").join("Família").join("P1.jpg");
    let in_chat = media_dir.join("chats").join("Ana").join("P2.jpg");
    assert_eq!(local_path(&store, GROUP, "P1").as_deref(), Some(&*in_group));
    assert_eq!(local_path(&store, FRIEND, "P2").as_deref(), Some(&*in_chat));
    assert_eq!(std::fs::read(&in_chat).unwrap(), b"foto");
    assert!(
        store
            .media_by_sha256(&hex(&Sha256::digest(b"foto")))
            .unwrap()
            .is_some()
    );

    let status_target = media_dir.join("status").join("Ana").join("status-X.jpg");
    assert!(status_target.is_file());
    assert_eq!(
        store.list_statuses(0).unwrap()[0]
            .media()
            .unwrap()
            .local_path
            .as_deref(),
        Some(&*status_target)
    );
    assert!(
        media_dir
            .join("stickers")
            .join("som")
            .join("S1.ogg")
            .is_file()
    );
    assert!(!sound.exists());

    // Uma vez só; a sobra sai na limpeza.
    assert_eq!(reorganize(&store, &media_dir).unwrap(), None);
    let report = sweep(&store, &media_dir, None, later()).unwrap();
    assert_eq!(report.files_removed, 1, "{report:?}");
    assert!(!orphan.exists());
    assert!(in_group.is_file() && in_chat.is_file() && sticker.is_file());
}

#[test]
fn files_the_database_names_elsewhere_are_not_orphans() {
    let tmp = TempDir::new("elsewhere");
    let media_dir = tmp.media();
    let store = SqliteChatStore::open_in_memory().unwrap();
    // O banco aponta para a pasta antiga (pasta de dados movida sem reescrever os caminhos).
    let file = write(&media_dir.join("P1.jpg"), b"foto");
    let stale = PathBuf::from(r"C:\outra\pasta\media\P1.jpg");
    store
        .upsert_message(&message(GROUP, "P1", MediaKind::Image, Some(stale)))
        .unwrap();
    let report = sweep(&store, &media_dir, None, later()).unwrap();
    assert_eq!(report.files_removed, 0, "{report:?}");
    assert!(file.is_file());
}

#[test]
fn community_media_expires_but_favorite_stickers_stay() {
    let tmp = TempDir::new("ttl");
    let media_dir = tmp.media();
    let store = SqliteChatStore::open_in_memory().unwrap();
    store.patch_chat(CHANNEL, &ChatPatch::default()).unwrap();
    store.patch_chat(GROUP, &ChatPatch::default()).unwrap();
    store
        .set_chat_community(GROUP, Some("120363000000000009@g.us"))
        .unwrap();

    let photo = write(
        &media_dir.join("community").join("Canal").join("A.jpg"),
        b"a",
    );
    let video = write(
        &media_dir.join("community").join("Avisos").join("B.mp4"),
        b"b",
    );
    let favorite = sticker_path(&media_dir, &Sha256::digest(b"fav"), "webp");
    write(&favorite, b"fav");
    let other = sticker_path(&media_dir, &Sha256::digest(b"outra"), "webp");
    write(&other, b"outra");
    let normal = write(&media_dir.join("groups").join("Amigos").join("C.jpg"), b"c");
    store
        .upsert_messages(&[
            message(CHANNEL, "A", MediaKind::Image, Some(photo.clone())),
            message(GROUP, "B", MediaKind::Video, Some(video.clone())),
            message(CHANNEL, "F", MediaKind::Sticker, Some(favorite.clone())),
            message(CHANNEL, "O", MediaKind::Sticker, Some(other.clone())),
            message(OTHER_GROUP, "C", MediaKind::Image, Some(normal.clone())),
        ])
        .unwrap();
    let favorites = format!(
        r#"{{"favorites":[{{"id":"{}","addedAt":1}}]}}"#,
        hex(&Sha256::digest(b"fav"))
    );
    write(
        &tmp.0.join("stickers").join("favorites.json"),
        favorites.as_bytes(),
    );

    // Dentro do prazo, nada muda.
    let ttl = Some(Duration::from_secs(6 * 60 * 60));
    let fresh = sweep(&store, &media_dir, ttl, SystemTime::now()).unwrap();
    assert!(fresh.expired_chats.is_empty(), "{fresh:?}");

    let report = sweep(&store, &media_dir, ttl, later()).unwrap();
    let mut expired = report.expired_chats.clone();
    expired.sort();
    assert_eq!(expired, [GROUP, CHANNEL]);
    assert_eq!(local_path(&store, CHANNEL, "A"), None);
    assert_eq!(local_path(&store, GROUP, "B"), None);
    assert_eq!(local_path(&store, CHANNEL, "O"), None);
    assert_eq!(
        local_path(&store, CHANNEL, "F").as_deref(),
        Some(&*favorite)
    );
    assert_eq!(
        local_path(&store, OTHER_GROUP, "C").as_deref(),
        Some(&*normal)
    );
    assert!(!photo.exists() && !video.exists() && !other.exists());
    assert!(favorite.is_file() && normal.is_file());
}

#[test]
fn place_reuses_stickers_and_links_the_same_photo() {
    let tmp = TempDir::new("place");
    let media_dir = tmp.media();
    let store = SqliteChatStore::open_in_memory().unwrap();
    let sha = Sha256::digest(b"foto").to_vec();

    let (sticker, ready) = place(
        &store,
        &media_dir,
        GROUP,
        MediaKind::Sticker,
        "S.webp",
        Some(&sha),
    )
    .unwrap();
    assert!(!ready);
    write(&sticker, b"foto");
    let (again, ready) = place(
        &store,
        &media_dir,
        OTHER_GROUP,
        MediaKind::Sticker,
        "T.webp",
        Some(&sha),
    )
    .unwrap();
    assert_eq!((again, ready), (sticker, true));

    let first = write(&media_dir.join("groups").join("x").join("P.jpg"), b"foto");
    store
        .upsert_message(&message(GROUP, "P", MediaKind::Image, Some(first.clone())))
        .unwrap();
    let key = MessageKey {
        chat: GROUP.into(),
        id: "P".into(),
        from_me: false,
    };
    store.set_media_path(&key, &first).unwrap();
    store.set_media_sha256(&key, &hex(&sha)).unwrap();
    let (linked, ready) = place(
        &store,
        &media_dir,
        FRIEND,
        MediaKind::Image,
        "Q.jpg",
        Some(&sha),
    )
    .unwrap();
    assert!(ready);
    assert_eq!(
        linked,
        media_dir.join("chats").join("5511988887777").join("Q.jpg")
    );
    assert_eq!(std::fs::read(&linked).unwrap(), b"foto");
}

#[test]
fn saved_status_moves_to_its_folder() {
    let tmp = TempDir::new("save");
    let media_dir = tmp.media();
    let store = SqliteChatStore::open_in_memory().unwrap();
    let file = write(
        &media_dir.join("status").join("5511988887777").join("s.jpg"),
        b"s",
    );
    let item = StatusItem {
        key: MessageKey {
            chat: STATUS_BROADCAST.into(),
            id: "S".into(),
            from_me: false,
        },
        sender: FRIEND.into(),
        timestamp: 10,
        content: StatusContent::Media(Media {
            local_path: Some(file.clone()),
            ..match message(FRIEND, "_", MediaKind::Image, None).content {
                MessageContent::Media(m) => m,
                _ => unreachable!(),
            }
        }),
        viewed: true,
    };
    store.upsert_status(&item).unwrap();
    save_status(&store, &media_dir, &item, true).unwrap();
    let target = media_dir
        .join("status")
        .join("salvos")
        .join("5511988887777")
        .join("s.jpg");
    assert!(target.is_file() && !file.exists());
    assert!(store.status_saved(&item.key).unwrap());
    // Expirado há muito tempo, mas salvo: a limpeza não leva.
    let report = sweep(&store, &media_dir, None, later()).unwrap();
    assert_eq!((report.statuses_removed, report.files_removed), (0, 0));
    assert!(target.is_file());
}
