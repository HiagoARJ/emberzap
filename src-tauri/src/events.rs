//! `EventSink` do backend: converte `emberzap_core::Event` em `BackendEvent` e emite
//! `wa://event`; guarda conexão e conta para `get_connection`/`get_account`; repassa o que
//! interessa às notificações.

use std::sync::Arc;
use std::sync::mpsc;

use emberzap_core::{ConnectionState, Event, EventSink};
use tauri::{AppHandle, Emitter, Manager};

use crate::convert;
use crate::dto::{Account, BackendEvent};
use crate::notify::{Signal, Watcher};
use crate::state::{AppState, lock};

pub const WA_EVENT: &str = "wa://event";

/// Dispara quando o último clone do `EventSink` é solto: o backend terminou.
struct DropSignal(mpsc::Sender<()>);

impl Drop for DropSignal {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

/// Cria o sink e o receptor que avisa o fim do backend.
pub fn sink(app: &AppHandle) -> (EventSink, mpsc::Receiver<()>) {
    let (done_tx, done_rx) = mpsc::channel();
    let signal = DropSignal(done_tx);
    let watcher = Watcher::spawn(app.clone());
    let app = app.clone();
    let sink: EventSink = Arc::new(move |event| {
        let _keep = &signal;
        handle(&app, &watcher, event);
    });
    (sink, done_rx)
}

fn handle(app: &AppHandle, watcher: &Watcher, event: Event) {
    let state = app.state::<AppState>();
    let out = match event {
        Event::Connection(connection) => {
            let dto = convert::connection(&connection);
            *lock(&state.connection) = dto.clone();
            if connection == ConnectionState::Online {
                watcher.signal(Signal::Online);
            }
            BackendEvent::Connection { state: dto }
        }
        Event::ChatsChanged => {
            watcher.signal(Signal::Chats);
            BackendEvent::ChatsChanged
        }
        Event::MessagesChanged { chat } => {
            watcher.signal(Signal::Messages(chat.clone()));
            BackendEvent::MessagesChanged { chat }
        }
        Event::ContactsChanged => BackendEvent::ContactsChanged,
        Event::Activity {
            chat,
            participant,
            activity,
        } => BackendEvent::Activity {
            chat,
            participant,
            activity: convert::activity(activity),
        },
        Event::Presence {
            jid,
            online,
            last_seen,
        } => BackendEvent::Presence {
            jid,
            online,
            last_seen,
        },
        Event::MediaDownloaded { key, path } => {
            let local_url = state
                .assets
                .url_for_sent(app, &path)
                .unwrap_or_else(|| crate::assets::asset_url(&path));
            if !state.assets.in_allowed_dir(&path) {
                log::warn!("mídia baixada fora das pastas de mídia: {}", path.display());
            }
            let local_path = path.to_string_lossy().into_owned();
            // Figurinha pedida pelo painel: o mesmo aviso também com a chave do item.
            if let Some(picker) =
                crate::stickers::on_media_downloaded(&key, &local_path, &local_url)
                && let Err(err) = app.emit(WA_EVENT, picker)
            {
                log::warn!("não deu para emitir {WA_EVENT}: {err}");
            }
            BackendEvent::MediaDownloaded {
                key: convert::key(&key),
                local_path,
                local_url,
            }
        }
        Event::MediaFailed { key, message } => BackendEvent::MediaFailed {
            key: convert::key(&key),
            message,
        },
        Event::Account { jid, push_name } => {
            let account = Account { jid, push_name };
            *lock(&state.account) = Some(account.clone());
            crate::accounts::refresh_titles(app);
            BackendEvent::Account { account }
        }
        Event::Error { context, message } => {
            log::warn!("backend: {context}: {message}");
            BackendEvent::Error { context, message }
        }
        Event::ReactionReceived { key, sender, emoji } => {
            watcher.signal(Signal::Reaction { key, sender, emoji });
            return;
        }
        Event::CallsChanged => BackendEvent::CallsChanged,
        Event::StatusChanged => BackendEvent::StatusChanged,
        Event::Call(call) => BackendEvent::Call {
            call: crate::calls::on_event(app, call),
        },
        Event::IdentityChanged { jid } => {
            if state.settings().security_notifications {
                let app = app.clone();
                // O sink roda nas threads do backend; gravar no SQLite fica fora delas.
                let _ = std::thread::Builder::new()
                    .name("emberzap-security".into())
                    .spawn(move || security_notice(&app, &jid));
            }
            return;
        }
    };
    if let Err(err) = app.emit(WA_EVENT, out) {
        log::warn!("não deu para emitir {WA_EVENT}: {err}");
    }
}

/// Aviso "O código de segurança de X mudou" na conversa direta, se ela existe.
fn security_notice(app: &AppHandle, jid: &str) {
    let state = app.state::<AppState>();
    if !matches!(state.store.get_chat(jid), Ok(Some(_))) {
        return;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let name = state.store.display_name(jid);
    let message = emberzap_core::Message {
        key: emberzap_core::MessageKey {
            chat: jid.to_owned(),
            id: format!("emberzap-security-{now}"),
            from_me: false,
        },
        sender: jid.to_owned(),
        sender_name: None,
        timestamp: now,
        content: emberzap_core::MessageContent::System(format!(
            "O código de segurança de {name} mudou."
        )),
        status: emberzap_core::MessageStatus::Delivered,
        quoted: None,
        reactions: Vec::new(),
        edited: false,
    };
    if let Err(e) = state.store.upsert_message(&message) {
        log::warn!("aviso de código de segurança não gravado: {e:#}");
        return;
    }
    for event in [
        BackendEvent::MessagesChanged {
            chat: jid.to_owned(),
        },
        BackendEvent::ChatsChanged,
    ] {
        if let Err(err) = app.emit(WA_EVENT, event) {
            log::warn!("não deu para emitir {WA_EVENT}: {err}");
        }
    }
}
