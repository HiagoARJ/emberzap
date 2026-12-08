//! Comandos IPC de Status (`listStatuses`, `markStatusViewed`, publicar, apagar, silenciar,
//! responder e reagir) e os DTOs `StatusItem`/`StatusContact`/`StatusFeed` de `types.ts`.
//!
//! A lista sai direto do store (como `list_chats`); o resto vai ao backend com `Reply`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use emberzap_core::status::{
    MAX_STATUS_TEXT, STATUS_FONTS, build_feed, hex_color, parse_hex_color,
};
use emberzap_core::{
    self as core, Command, Reply, ReplyReceiver, STATUS_BROADCAST, STATUS_TTL_SECS, StatusCommand,
};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::convert::{self, Resolver};
use crate::dto::{Jid, Media, MessageKey};
use crate::state::{AppState, lock};

pub(crate) type Res<T> = Result<T, String>;

/// Prazo das consultas comuns ao servidor.
pub(crate) const REPLY_TIMEOUT: Duration = Duration::from_secs(30);
/// Publicar com mídia inclui o upload, que pode demorar em vídeos grandes.
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Manda um comando com [`Reply`] e espera a resposta por até `timeout`.
pub(crate) async fn ask<T: Send + 'static>(
    app: &AppHandle,
    timeout: Duration,
    command: impl FnOnce(Reply<T>) -> Command,
) -> Res<T> {
    let (reply, rx): (Reply<T>, ReplyReceiver<T>) = Reply::channel();
    app.state::<AppState>().send(command(reply))?;
    match tokio::time::timeout(timeout, rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err("O backend do WhatsApp não respondeu (sem conexão?).".into()),
        Err(_) => Err("O WhatsApp demorou demais para responder. Tente de novo.".into()),
    }
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Res<T> + Send + 'static,
) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|err| format!("Tarefa interrompida: {err}"))?
}

fn unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn status_key(key: MessageKey) -> Res<core::MessageKey> {
    if key.chat != STATUS_BROADCAST || key.id.is_empty() {
        return Err("Status inválido.".into());
    }
    Ok(convert::core_key(key))
}

// ───────────────────────────── DTOs ─────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StatusContent {
    Text {
        text: String,
        background_color: Option<String>,
        font: Option<u8>,
    },
    Media {
        media: Media,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusItem {
    pub key: MessageKey,
    pub sender: Jid,
    pub timestamp: i64,
    pub content: StatusContent,
    pub viewed: bool,
    /// Salvo pelo usuário: fica depois das 24 h (aba "Salvos").
    pub saved: bool,
}

/// Chaves (id, from_me) dos status salvos, para marcar `saved` nos DTOs.
type SavedKeys = HashSet<(String, bool)>;

fn saved_keys(store: &dyn core::ChatStore) -> anyhow::Result<SavedKeys> {
    Ok(store
        .saved_statuses()?
        .into_iter()
        .map(|item| (item.key.id, item.key.from_me))
        .collect())
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusContact {
    pub jid: Jid,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub items: Vec<StatusItem>,
    pub all_viewed: bool,
    pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusFeed {
    pub mine: Vec<StatusItem>,
    pub recent: Vec<StatusContact>,
    pub viewed: Vec<StatusContact>,
    pub muted: Vec<StatusContact>,
}

fn item_dto(resolver: &Resolver<'_>, saved: &SavedKeys, item: core::StatusItem) -> StatusItem {
    let from_me = item.key.from_me;
    let is_saved = saved.contains(&(item.key.id.clone(), from_me));
    let content = match item.content {
        core::StatusContent::Text {
            text,
            background_argb,
            font,
        } => StatusContent::Text {
            text,
            background_color: background_argb.map(hex_color),
            font,
        },
        core::StatusContent::Media(media) => StatusContent::Media {
            media: resolver.media(media, from_me),
        },
    };
    StatusItem {
        key: convert::key(&item.key),
        sender: item.sender,
        timestamp: item.timestamp,
        content,
        viewed: item.viewed,
        saved: is_saved,
    }
}

/// Pessoas cuja foto já foi pedida nesta execução (o backend baixa e grava no contato).
static AVATARS_REQUESTED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn contact_dto(
    app: &AppHandle,
    resolver: &mut Resolver<'_>,
    avatars: &HashMap<String, PathBuf>,
    saved: &SavedKeys,
    contact: core::StatusContactFeed,
) -> StatusContact {
    let avatar = avatars.get(&contact.jid);
    if avatar.is_none() {
        let first = lock(&AVATARS_REQUESTED)
            .get_or_insert_with(HashSet::new)
            .insert(contact.jid.clone());
        if first {
            let _ = app.state::<AppState>().send(Command::FetchAvatar {
                jid: contact.jid.clone(),
                group: None,
            });
        }
    }
    StatusContact {
        display_name: resolver.sender_name(&contact.jid, false, None),
        avatar_url: resolver.avatar_url(avatar.map(PathBuf::as_path)),
        items: contact
            .items
            .into_iter()
            .map(|item| item_dto(resolver, saved, item))
            .collect(),
        jid: contact.jid,
        all_viewed: contact.all_viewed,
        muted: contact.muted,
    }
}

// ───────────────────────────── Comandos ─────────────────────────────

// Status expirados saem com o arquivo (`emberzap-wa`, `status.rs` e `storage.rs`), menos os
// que o usuário salvou: esses ficam em `list_saved_statuses` ("Salvos").

#[tauri::command]
pub async fn list_statuses(app: AppHandle) -> Res<StatusFeed> {
    blocking(move || {
        let state = app.state::<AppState>();
        let now = unix_secs();
        let err = |e: anyhow::Error| format!("{e:#}");
        let items = state
            .store
            .list_statuses(now - STATUS_TTL_SECS)
            .map_err(err)?;
        let muted: HashSet<String> = state
            .store
            .muted_statuses()
            .map_err(err)?
            .into_iter()
            .collect();
        let feed = build_feed(items, &muted, now);
        let saved = saved_keys(&*state.store).map_err(err)?;
        let contacts = state.store.list_contacts().map_err(err)?;
        let avatars: HashMap<String, PathBuf> = contacts
            .iter()
            .filter_map(|c| Some((c.jid.clone(), c.avatar_path.clone()?)))
            .collect();
        let mut resolver = Resolver::with_contacts(&app, &state, contacts);
        let mut contacts = |list: Vec<core::StatusContactFeed>| -> Vec<StatusContact> {
            list.into_iter()
                .map(|contact| contact_dto(&app, &mut resolver, &avatars, &saved, contact))
                .collect()
        };
        let (recent, viewed, muted) = (
            contacts(feed.recent),
            contacts(feed.viewed),
            contacts(feed.muted),
        );
        let resolver = Resolver::new(&app, &state);
        let out = StatusFeed {
            mine: feed
                .mine
                .into_iter()
                .map(|item| item_dto(&resolver, &saved, item))
                .collect(),
            recent,
            viewed,
            muted,
        };
        log::debug!(
            "list_statuses: {} meus, {} recentes, {} vistos, {} silenciados",
            out.mine.len(),
            out.recent.len(),
            out.viewed.len(),
            out.muted.len()
        );
        Ok(out)
    })
    .await
}

/// Os status que o usuário salvou (de qualquer data), agrupados por pessoa, a pessoa com o
/// status mais novo primeiro. Os próprios vêm como um grupo da conta ("Você").
#[tauri::command]
pub async fn list_saved_statuses(app: AppHandle) -> Res<Vec<StatusContact>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let err = |e: anyhow::Error| format!("{e:#}");
        let items = state.store.saved_statuses().map_err(err)?;
        let saved = saved_keys(&*state.store).map_err(err)?;
        let mut by_sender: HashMap<String, Vec<core::StatusItem>> = HashMap::new();
        for item in items {
            by_sender.entry(item.sender.clone()).or_default().push(item);
        }
        let mut groups: Vec<core::StatusContactFeed> = by_sender
            .into_iter()
            .map(|(jid, mut items)| {
                items.sort_by(|a, b| (a.timestamp, &a.key.id).cmp(&(b.timestamp, &b.key.id)));
                core::StatusContactFeed {
                    jid,
                    items,
                    all_viewed: true,
                    muted: false,
                }
            })
            .collect();
        let newest = |g: &core::StatusContactFeed| g.items.last().map_or(0, |i| i.timestamp);
        groups.sort_by_key(|g| std::cmp::Reverse(newest(g)));
        let contacts = state.store.list_contacts().map_err(err)?;
        let avatars: HashMap<String, PathBuf> = contacts
            .iter()
            .filter_map(|c| Some((c.jid.clone(), c.avatar_path.clone()?)))
            .collect();
        let mut resolver = Resolver::with_contacts(&app, &state, contacts);
        Ok(groups
            .into_iter()
            .map(|g| contact_dto(&app, &mut resolver, &avatars, &saved, g))
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn mark_status_viewed(app: AppHandle, key: MessageKey) -> Res<()> {
    let key = status_key(key)?;
    ask(&app, REPLY_TIMEOUT, |reply| {
        Command::Status(StatusCommand::MarkViewed { key, reply })
    })
    .await
}

/// Texto do status já validado (não vazio, até 700 caracteres).
fn status_text(text: &str) -> Res<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Digite um texto para o status.".into());
    }
    if text.chars().count() > MAX_STATUS_TEXT {
        return Err(format!(
            "O status de texto aceita até {MAX_STATUS_TEXT} caracteres."
        ));
    }
    Ok(text.to_owned())
}

#[tauri::command]
pub async fn post_text_status(
    app: AppHandle,
    text: String,
    background_color: String,
    font: u8,
) -> Res<()> {
    let text = status_text(&text)?;
    let background_argb =
        parse_hex_color(&background_color).ok_or("Cor de fundo inválida (use #rrggbb).")?;
    if font >= STATUS_FONTS {
        return Err("Fonte inválida.".into());
    }
    ask(&app, REPLY_TIMEOUT * 2, |reply| {
        Command::Status(StatusCommand::PostText {
            text,
            background_argb,
            font,
            reply,
        })
    })
    .await
}

/// Só foto e vídeo vão para o status.
fn status_media_ok(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "mp4" | "m4v" | "mov" | "3gp" | "webm"
    )
}

#[tauri::command]
pub async fn post_media_status(app: AppHandle, path: String, caption: Option<String>) -> Res<()> {
    let path = PathBuf::from(path);
    let probe = path.clone();
    if !blocking(move || Ok(probe.is_file())).await? {
        return Err(format!("Arquivo não encontrado: {}", path.display()));
    }
    if !status_media_ok(&path) {
        return Err("Esse tipo de arquivo não pode ser publicado no status.".into());
    }
    let caption = caption
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty());
    ask(&app, UPLOAD_TIMEOUT, |reply| {
        Command::Status(StatusCommand::PostMedia {
            path,
            caption,
            reply,
        })
    })
    .await
}

#[tauri::command]
pub async fn delete_status(app: AppHandle, key: MessageKey) -> Res<()> {
    let key = status_key(key)?;
    ask(&app, REPLY_TIMEOUT * 2, |reply| {
        Command::Status(StatusCommand::Delete { key, reply })
    })
    .await
}

#[tauri::command]
pub async fn mute_status(app: AppHandle, jid: String, muted: bool) -> Res<()> {
    if jid.trim().is_empty() {
        return Err("Contato sem status.".into());
    }
    ask(&app, REPLY_TIMEOUT, |reply| {
        Command::Status(StatusCommand::Mute { jid, muted, reply })
    })
    .await
}

/// Salvar: o status fica depois das 24 h, em `media\status\salvos\<pessoa>`. Pode baixar a
/// mídia antes, então o prazo é o de um download.
#[tauri::command]
pub async fn save_status(app: AppHandle, key: MessageKey, saved: bool) -> Res<()> {
    let key = status_key(key)?;
    ask(&app, REPLY_TIMEOUT * 10, |reply| {
        Command::Status(StatusCommand::Save { key, saved, reply })
    })
    .await
}

#[tauri::command]
pub async fn reply_status(app: AppHandle, key: MessageKey, text: String) -> Res<()> {
    let key = status_key(key)?;
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Err("Digite uma resposta.".into());
    }
    ask(&app, REPLY_TIMEOUT, |reply| {
        Command::Status(StatusCommand::Reply { key, text, reply })
    })
    .await
}

#[tauri::command]
pub async fn react_status(app: AppHandle, key: MessageKey, emoji: String) -> Res<()> {
    let key = status_key(key)?;
    ask(&app, REPLY_TIMEOUT, |reply| {
        Command::Status(StatusCommand::React { key, emoji, reply })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn status_dtos_match_the_contract() {
        let item = StatusItem {
            key: MessageKey {
                chat: STATUS_BROADCAST.into(),
                id: "X".into(),
                from_me: false,
            },
            sender: "5511@s.whatsapp.net".into(),
            timestamp: 10,
            content: StatusContent::Text {
                text: "oi".into(),
                background_color: Some("#7e57c2".into()),
                font: Some(2),
            },
            viewed: false,
            saved: false,
        };
        let feed = StatusFeed {
            recent: vec![StatusContact {
                jid: "5511@s.whatsapp.net".into(),
                display_name: "Ana".into(),
                avatar_url: None,
                items: vec![item],
                all_viewed: false,
                muted: false,
            }],
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(&feed).unwrap(),
            json!({
                "mine": [],
                "recent": [{
                    "jid": "5511@s.whatsapp.net",
                    "displayName": "Ana",
                    "avatarUrl": null,
                    "items": [{
                        "key": { "chat": "status@broadcast", "id": "X", "fromMe": false },
                        "sender": "5511@s.whatsapp.net",
                        "timestamp": 10,
                        "content": { "type": "text", "text": "oi", "backgroundColor": "#7e57c2", "font": 2 },
                        "viewed": false,
                        "saved": false
                    }],
                    "allViewed": false,
                    "muted": false
                }],
                "viewed": [],
                "muted": []
            })
        );
    }

    #[test]
    fn inputs_are_validated() {
        assert_eq!(status_text("  oi  "), Ok("oi".to_owned()));
        assert!(status_text("   ").is_err());
        assert!(status_text(&"a".repeat(701)).is_err());
        assert!(status_text(&"😀".repeat(700)).is_ok());
        assert!(status_media_ok(Path::new(r"C:\x\foto.JPG")));
        assert!(status_media_ok(Path::new("video.mp4")));
        assert!(!status_media_ok(Path::new("doc.pdf")));
        assert!(
            status_key(MessageKey {
                chat: "5511@s.whatsapp.net".into(),
                id: "X".into(),
                from_me: false
            })
            .is_err()
        );
    }
}
