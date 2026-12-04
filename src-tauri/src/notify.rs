//! Quando mostrar notificação de mensagem recebida. O backend decide (a interface só informa
//! a conversa ativa e o foco vem da janela).
//!
//! Regra, para não notificar o histórico nem o que já foi visto:
//!
//! - só com a conexão `Online` (o history sync inicial chega em `Syncing`);
//! - o `unread` do chat SUBIU em relação ao último valor visto aqui (mapa jid → unread,
//!   preenchido com todos os chats ao ficar Online e atualizado a cada checagem);
//! - a mensagem mais recente do chat é de outra pessoa, nunca foi notificada e não é
//!   aviso do sistema/apagada;
//! - o chat não é canal nem lista de transmissão;
//! - o chat não está silenciado, `settings.notifications` está ligado (e, em grupo,
//!   `group_notifications`) e a janela está sem foco ou a conversa não é a ativa.
//!
//! Com o toast vai um som curto gerado pelo `emberzap-media` (`message_sound` /
//! `group_sound`), no máximo um por lote. Reações às mensagens da conta chegam por
//! `Signal::Reaction` e seguem as mesmas regras, com `reaction_notifications`.
//!
//! A checagem lê o store, então roda numa thread própria; os eventos chegam por um canal e
//! são agrupados por ~150 ms.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use emberzap_core::{ChatKind, ChatStore, MessageContent, MessageKey};
use emberzap_media::Tone;
use tauri::{AppHandle, Manager};

use crate::convert::Resolver;
use crate::dto;
use crate::state::{AppState, lock};
use crate::toast::{Toast, Toaster};

const DEBOUNCE: Duration = Duration::from_millis(150);

pub enum Signal {
    Online,
    Chats,
    Messages(String),
    Reaction {
        key: MessageKey,
        sender: String,
        emoji: String,
    },
}

#[derive(Clone)]
pub struct Watcher(mpsc::Sender<Signal>);

impl Watcher {
    pub fn spawn(app: AppHandle) -> Self {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("emberzap-notify".into())
            .spawn(move || run(&app, &rx));
        if let Err(err) = spawned {
            log::warn!("sem thread de notificações: {err}");
        }
        Self(tx)
    }

    pub fn signal(&self, signal: Signal) {
        let _ = self.0.send(signal);
    }
}

#[derive(Default)]
struct Seen {
    unread: HashMap<String, u32>,
    notified: HashSet<(String, String)>,
}

fn run(app: &AppHandle, rx: &mpsc::Receiver<Signal>) {
    let toaster = Toaster::spawn(app.clone());
    let mut seen = Seen::default();
    loop {
        let Ok(first) = rx.recv() else {
            return;
        };
        let mut online = false;
        let mut all = false;
        let mut chats = HashSet::new();
        let mut reactions = Vec::new();
        let mut take = |signal: Signal| match signal {
            Signal::Online => online = true,
            Signal::Chats => all = true,
            Signal::Messages(chat) => {
                chats.insert(chat);
            }
            Signal::Reaction { key, sender, emoji } => reactions.push((key, sender, emoji)),
        };
        take(first);
        loop {
            match rx.recv_timeout(DEBOUNCE) {
                Ok(signal) => take(signal),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let state = app.state::<AppState>();
        if state.quitting.load(Ordering::SeqCst) {
            return;
        }
        if online {
            // Linha de base: o que já está não lido ao conectar não vira notificação.
            snapshot(state.store.as_ref(), &mut seen);
            continue;
        }
        let is_online = matches!(*lock(&state.connection), dto::ConnectionState::Online);
        let candidates: Vec<emberzap_core::Chat> = if all {
            state.store.list_chats().unwrap_or_default()
        } else {
            chats
                .iter()
                .filter_map(|jid| state.store.get_chat(jid).ok().flatten())
                .collect()
        };
        let mut tone = None;
        for chat in candidates {
            let previous = seen.unread.insert(chat.jid.clone(), chat.unread);
            if !is_online || chat.unread <= previous.unwrap_or(0) {
                continue;
            }
            if let Some(toast) = decide(app, &state, &chat, &mut seen) {
                toaster.show(toast);
                tone = tone.or(sound_for(&state, chat.kind));
            }
        }
        if is_online {
            for (key, sender, emoji) in reactions {
                if let Some((toast, kind)) = decide_reaction(app, &state, &key, &sender, &emoji) {
                    toaster.show(toast);
                    tone = tone.or(sound_for(&state, kind));
                }
            }
        }
        if let Some(tone) = tone {
            let device = state.settings().output_device;
            if let Err(e) = emberzap_media::play_tone(device.as_deref(), tone) {
                log::debug!("som da notificação não tocou: {e:#}");
            }
        }
    }
}

/// Som do toast, conforme as configurações.
fn sound_for(state: &AppState, kind: ChatKind) -> Option<Tone> {
    let settings = state.settings();
    if kind == ChatKind::Group {
        settings.group_sound.then_some(Tone::Group)
    } else {
        settings.message_sound.then_some(Tone::Message)
    }
}

/// Conversa que pode notificar agora: notificações ligadas, grupo permitido, sem silêncio e
/// fora da conversa que está sendo lida (aberta, com a janela em foco, visível e não
/// minimizada). Minimizar ou trocar de janela conta como sair da conversa.
fn may_notify(app: &AppHandle, state: &AppState, chat: &emberzap_core::Chat) -> bool {
    // Atualizações de canal não notificam, como no WhatsApp (só contam como não lidas).
    if matches!(chat.kind, ChatKind::Newsletter | ChatKind::Broadcast) {
        return false;
    }
    let settings = state.settings();
    if !settings.notifications || (chat.kind == ChatKind::Group && !settings.group_notifications) {
        return false;
    }
    if chat.muted_until.is_some_and(|until| until > now()) {
        return false;
    }
    let active = lock(&state.active_chat).as_deref() == Some(chat.jid.as_str());
    !(active && window_in_use(app, state))
}

fn decide_reaction(
    app: &AppHandle,
    state: &AppState,
    key: &MessageKey,
    sender: &str,
    emoji: &str,
) -> Option<(Toast, ChatKind)> {
    let settings = state.settings();
    if !settings.reaction_notifications {
        return None;
    }
    let chat = state.store.get_chat(&key.chat).ok().flatten()?;
    if !may_notify(app, state, &chat) {
        return None;
    }
    let message = state.store.get_message(key).ok().flatten()?;
    let mut resolver = Resolver::new(app, state);
    // Em grupo, igual às mensagens: o grupo no título e "Pessoa reagiu…" embaixo.
    let reacted = match group_sender(&mut resolver, &chat, sender, None) {
        Some(who) => format!("{who} reagiu"),
        None => "Reagiu".to_owned(),
    };
    let body = if settings.notification_preview {
        let preview = resolver.plain_mentions(message.content.preview());
        format!("{reacted} com {emoji} a: {preview}")
    } else {
        format!("{reacted} com {emoji} à sua mensagem")
    };
    Some((
        Toast {
            chat: chat.jid.clone(),
            title: state.store.display_name(&chat.jid),
            body,
            image: crate::toast_avatar::for_chat(state, &chat.jid, chat.kind),
        },
        chat.kind,
    ))
}

/// A janela está em uso: em foco, visível e não minimizada.
fn window_in_use(app: &AppHandle, state: &AppState) -> bool {
    state.focused.load(Ordering::SeqCst)
        && crate::window::main_window(app)
            .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(true))
}

fn snapshot(store: &dyn ChatStore, seen: &mut Seen) {
    seen.unread = store
        .list_chats()
        .unwrap_or_default()
        .into_iter()
        .map(|chat| (chat.jid, chat.unread))
        .collect();
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn decide(
    app: &AppHandle,
    state: &AppState,
    chat: &emberzap_core::Chat,
    seen: &mut Seen,
) -> Option<Toast> {
    let settings = state.settings();
    if !may_notify(app, state, chat) {
        return None;
    }
    let message = state.store.list_messages(&chat.jid, None, 1).ok()?.pop()?;
    if message.key.from_me
        || matches!(
            message.content,
            MessageContent::System(_) | MessageContent::Revoked
        )
    {
        return None;
    }
    if !seen
        .notified
        .insert((message.key.chat.clone(), message.key.id.clone()))
    {
        return None;
    }

    let mut resolver = Resolver::new(app, state);
    let body = if settings.notification_preview {
        resolver.plain_mentions(message.content.preview())
    } else {
        "Nova mensagem".to_owned()
    };
    // Grupo como no WhatsApp: o grupo no título e "Pessoa: mensagem" embaixo.
    let body = match group_sender(
        &mut resolver,
        chat,
        &message.sender,
        message.sender_name.as_deref(),
    ) {
        Some(sender) => format!("{sender}: {body}"),
        None => body,
    };
    Some(Toast {
        chat: chat.jid.clone(),
        title: state.store.display_name(&chat.jid),
        body,
        image: crate::toast_avatar::for_chat(state, &chat.jid, chat.kind),
    })
}

/// Nome de quem escreveu no grupo, para a linha de baixo do toast. `None` fora de grupo ou
/// quando a mensagem é do próprio grupo (avisos de comunidade chegam com o jid do grupo).
fn group_sender(
    resolver: &mut Resolver,
    chat: &emberzap_core::Chat,
    sender: &str,
    push_name: Option<&str>,
) -> Option<String> {
    if chat.kind != ChatKind::Group || sender.is_empty() || sender == chat.jid {
        return None;
    }
    let name = resolver.sender_name(sender, false, push_name);
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}
