//! Backend falso para rodar a interface sem conta do WhatsApp.
//!
//! Popula o store com conversas variadas, simula o pareamento e responde aos
//! comandos como um servidor bem-comportado. Variáveis de ambiente:
//! `EMBERZAP_DEMO_CHATS=N` acrescenta N conversas extras (para testar listas
//! longas) e `EMBERZAP_DEMO_PAIRING=1` para na tela de pareamento.
//!
//! Não depende de nenhuma interface: o app Tauri (`--demo`) usa o mesmo backend.

mod calls;
mod channels;
mod chat_menu;
mod status;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use emberzap_core::{
    ChatActivity, ChatKind, ChatPatch, ChatStore, Command, CommandSender, ConnectionState, Contact,
    Event, EventSink, Jid, MAX_PINNED, Media, MediaKind, Message, MessageContent, MessageKey,
    MessageStatus, PIN_LIMIT_MESSAGE, PrivacySetting, PrivacySettings, Profile, Quoted,
};

/// Backend falso para rodar sem conta: popula o store com conversas/mensagens
/// variadas (diretas e grupos, mídia com miniatura, citações, reações, não
/// lidas), emite `Connection(WaitingForQr)` por ~2 s e depois `Online`,
/// responde a `SendText` com eco simulando Pending→Sent→Delivered→Read e
/// "digitando...". Ao ficar `Online` emite `Event::Account` com uma conta
/// fictícia. Mídias "baixadas" e avatares vão para `%TEMP%\emberzap-demo`.
pub fn spawn(store: Arc<dyn ChatStore>, sink: EventSink) -> CommandSender {
    spawn_in(store, sink, std::env::temp_dir().join("emberzap-demo"))
}

/// Como [`spawn`], gravando as mídias em `files_dir/media` e os avatares em
/// `files_dir/avatars`.
///
/// A thread do backend é a única dona do `sink`: quando ela termina (depois de
/// `Command::Shutdown`), o `sink` é solto — quem precisa esperar o fim pode
/// observar isso.
pub fn spawn_in(store: Arc<dyn ChatStore>, sink: EventSink, files_dir: PathBuf) -> CommandSender {
    let (commands, mut receiver) = CommandSender::channel();
    let (inbox_tx, inbox) = mpsc::channel();

    let forwarder = thread::Builder::new()
        .name("demo-commands".into())
        .spawn(move || {
            while let Some(command) = receiver.blocking_recv() {
                if inbox_tx.send(command).is_err() {
                    break;
                }
            }
        });
    if let Err(err) = forwarder {
        log::error!("demo: não foi possível iniciar a thread de comandos: {err}");
    }

    let backend = thread::Builder::new()
        .name("demo-backend".into())
        .spawn(move || Demo::new(store, sink, files_dir).run(inbox));
    if let Err(err) = backend {
        log::error!("demo: não foi possível iniciar o backend: {err}");
    }
    commands
}

/// JID da conta fictícia da demonstração.
pub const ME: &str = "5511900000000@s.whatsapp.net";
/// Nome de perfil da conta fictícia.
pub const ME_PUSH_NAME: &str = "Conta de demonstração";
const MIN: i64 = 60;
const HOUR: i64 = 60 * MIN;
const DAY: i64 = 24 * HOUR;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Pairing,
    Connected,
    Closed,
}

enum Action {
    ShowQr,
    Connect,
    Sync,
    GoOnline,
    Status(MessageKey, MessageStatus),
    Activity {
        chat: Jid,
        participant: Jid,
        activity: ChatActivity,
    },
    Incoming {
        chat: Jid,
        sender: Jid,
        content: MessageContent,
    },
    RandomIncoming,
    Download(MessageKey),
    /// O contato "reage" à mensagem enviada.
    React(MessageKey, Jid),
    /// Simula a troca do código de segurança de um contato.
    IdentityChange(Jid),
    /// Ligação simulada (`calls.rs`).
    Call(calls::Step),
}

/// Perfil, privacidade e bloqueios da conta fictícia (só em memória).
struct Account {
    push_name: String,
    about: Option<String>,
    avatar: Option<PathBuf>,
    privacy: PrivacySettings,
    blocked: Vec<Jid>,
}

struct Demo {
    store: Arc<dyn ChatStore>,
    sink: EventSink,
    schedule: Vec<(Instant, Action)>,
    phase: Phase,
    rng: u64,
    counter: u64,
    stay_on_pairing: bool,
    extra_chats: usize,
    avatars_requested: HashSet<Jid>,
    files_dir: PathBuf,
    account: Account,
    identity_scheduled: bool,
    calls: calls::DemoCalls,
    channels: channels::DemoChannels,
}

impl Demo {
    fn new(store: Arc<dyn ChatStore>, sink: EventSink, files_dir: PathBuf) -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0x2545_f491, |d| d.as_nanos() as u64)
            | 1;
        Self {
            store,
            sink,
            schedule: Vec::new(),
            phase: Phase::Pairing,
            rng: seed,
            counter: 0,
            stay_on_pairing: std::env::var("EMBERZAP_DEMO_PAIRING").is_ok_and(|v| v == "1"),
            extra_chats: std::env::var("EMBERZAP_DEMO_CHATS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(40),
            avatars_requested: HashSet::new(),
            files_dir,
            account: Account {
                push_name: ME_PUSH_NAME.to_owned(),
                about: Some("Disponível".to_owned()),
                avatar: None,
                privacy: PrivacySettings::default(),
                blocked: vec![contact_jid(19)],
            },
            identity_scheduled: false,
            calls: calls::DemoCalls::default(),
            channels: channels::DemoChannels::default(),
        }
    }

    fn run(mut self, inbox: Receiver<Command>) {
        self.emit(Event::Connection(ConnectionState::Starting));
        self.after(Duration::from_millis(400), Action::ShowQr);

        while self.phase != Phase::Closed {
            let now = Instant::now();
            let wait = self
                .schedule
                .iter()
                .map(|(at, _)| at.saturating_duration_since(now))
                .min()
                .unwrap_or(Duration::from_secs(3600));
            match inbox.recv_timeout(wait) {
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.run_due();
        }
    }

    fn run_due(&mut self) {
        loop {
            let now = Instant::now();
            let Some(index) = self.schedule.iter().position(|(at, _)| *at <= now) else {
                return;
            };
            let (_, action) = self.schedule.remove(index);
            self.perform(action);
        }
    }

    fn after(&mut self, delay: Duration, action: Action) {
        self.schedule.push((Instant::now() + delay, action));
    }

    fn emit(&self, event: Event) {
        (self.sink)(event);
    }

    fn random(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        let index = (self.random() % items.len() as u64) as usize;
        &items[index]
    }

    fn next_id(&mut self) -> String {
        self.counter += 1;
        format!("3EB0DEMO{:08X}", self.counter)
    }

    fn perform(&mut self, action: Action) {
        match action {
            Action::ShowQr => {
                if self.phase != Phase::Pairing {
                    return;
                }
                let code = self.qr_payload();
                self.emit(Event::Connection(ConnectionState::WaitingForQr {
                    code,
                    expires_in_secs: 60,
                }));
                if !self.stay_on_pairing {
                    self.after(Duration::from_secs(2), Action::Connect);
                }
            }
            Action::Connect => {
                if self.phase != Phase::Pairing {
                    return;
                }
                self.phase = Phase::Connected;
                self.emit(Event::Connection(ConnectionState::Connecting));
                self.after(Duration::from_millis(500), Action::Sync);
            }
            Action::Sync => {
                self.emit(Event::Connection(ConnectionState::Syncing));
                if let Err(err) = self.populate() {
                    self.emit(Event::Error {
                        context: "Demonstração".into(),
                        message: format!("falha ao popular o armazenamento: {err:#}"),
                    });
                }
                if let Err(err) = self.seed_chat_menu() {
                    log::warn!("demo: estrelas e listas de exemplo não gravadas: {err:#}");
                }
                self.emit(Event::ContactsChanged);
                self.emit(Event::ChatsChanged);
                self.seed_calls();
                self.seed_statuses();
                self.seed_channels();
                self.after(Duration::from_millis(1500), Action::GoOnline);
            }
            Action::GoOnline => {
                if self.phase != Phase::Connected {
                    return;
                }
                self.emit(Event::Connection(ConnectionState::Online));
                self.emit(Event::Account {
                    jid: ME.to_owned(),
                    push_name: Some(self.account.push_name.clone()),
                });
                if !self.identity_scheduled {
                    self.identity_scheduled = true;
                    self.after(
                        Duration::from_secs(45),
                        Action::IdentityChange(contact_jid(5)),
                    );
                }
                // Um reconectar não pode criar um segundo ciclo de mensagens aleatórias.
                let cycling = self
                    .schedule
                    .iter()
                    .any(|(_, action)| matches!(action, Action::RandomIncoming));
                if !cycling {
                    self.after(Duration::from_secs(25), Action::RandomIncoming);
                }
                self.schedule_demo_call();
            }
            Action::Status(key, status) => {
                // Recibos por destinatário para "Dados da mensagem": no grupo, todos recebem
                // e só a primeira metade lê, para sobrar gente em "restantes".
                let group = ChatKind::from_jid(&key.chat) == ChatKind::Group;
                let members = if group {
                    self.group_members_of(&key.chat)
                } else {
                    vec![key.chat.clone()]
                };
                let recipients = match status {
                    MessageStatus::Read | MessageStatus::Played if group => {
                        members[..members.len().div_ceil(2)].to_vec()
                    }
                    _ => members.clone(),
                };
                for who in &recipients {
                    self.report(self.store.record_receipt(&key, who, status, now()));
                }
                // Como o backend real: em grupo, azul só quando todos leram.
                let status = if group {
                    self.store
                        .message_receipts(&key)
                        .ok()
                        .and_then(|r| emberzap_core::chat_menu::group_status(&r, members.len()))
                        .unwrap_or(MessageStatus::Sent)
                } else {
                    status
                };
                self.report(self.store.set_message_status(&key, status));
                self.emit(Event::MessagesChanged { chat: key.chat });
            }
            Action::Activity {
                chat,
                participant,
                activity,
            } => self.emit(Event::Activity {
                chat,
                participant,
                activity,
            }),
            Action::Incoming {
                chat,
                sender,
                content,
            } => self.receive(&chat, &sender, content),
            Action::RandomIncoming => self.random_incoming(),
            Action::Download(key) => self.finish_download(&key),
            Action::React(key, sender) => {
                if matches!(self.store.get_message(&key), Ok(Some(_))) {
                    self.report(self.store.set_reaction(&key, &sender, Some("👍"), now()));
                    self.emit(Event::MessagesChanged {
                        chat: key.chat.clone(),
                    });
                    self.emit(Event::ReactionReceived {
                        key,
                        sender,
                        emoji: "👍".into(),
                    });
                }
            }
            Action::IdentityChange(jid) => self.emit(Event::IdentityChanged { jid }),
            Action::Call(step) => self.call_step(step),
        }
    }

    /// Ações de conversa: as mesmas regras do backend real, sem servidor.
    fn chat_action(&mut self, command: Command) {
        let changed = |demo: &Self, chat: &str| {
            demo.emit(Event::MessagesChanged {
                chat: chat.to_owned(),
            });
            demo.emit(Event::ChatsChanged);
        };
        match command {
            Command::MarkUnread { chat } => {
                let unread = self
                    .store
                    .get_chat(&chat)
                    .ok()
                    .flatten()
                    .map_or(1, |c| c.unread.max(1));
                self.patch(
                    &chat,
                    ChatPatch {
                        unread: Some(unread),
                        ..Default::default()
                    },
                );
            }
            Command::SetPinned { chat, pinned } => {
                let others = self
                    .store
                    .list_chats()
                    .map(|chats| chats.iter().filter(|c| c.pinned && c.jid != chat).count())
                    .unwrap_or(0);
                if pinned && others >= MAX_PINNED {
                    self.emit(Event::Error {
                        context: "Fixar conversa".into(),
                        message: PIN_LIMIT_MESSAGE.into(),
                    });
                    return;
                }
                self.patch(
                    &chat,
                    ChatPatch {
                        pinned: Some(pinned),
                        ..Default::default()
                    },
                );
            }
            Command::SetArchived { chat, archived } => {
                self.patch(
                    &chat,
                    ChatPatch {
                        archived: Some(archived),
                        pinned: archived.then_some(false),
                        ..Default::default()
                    },
                );
            }
            Command::SetMuted { chat, until } => {
                self.patch(
                    &chat,
                    ChatPatch {
                        muted_until: Some(until),
                        ..Default::default()
                    },
                );
            }
            Command::DeleteChat { chat } => {
                self.report(self.store.delete_chat(&chat));
                changed(self, &chat);
            }
            Command::ClearChat { chat } => {
                self.report(self.store.clear_chat(&chat, None));
                changed(self, &chat);
            }
            Command::DeleteForMe { keys } => {
                let mut chats = HashSet::new();
                for key in keys {
                    self.report(self.store.delete_message(&key));
                    chats.insert(key.chat);
                }
                for chat in chats {
                    changed(self, &chat);
                }
            }
            Command::SetChatDisappearing { chat, secs, reply } => {
                let notice = Message {
                    key: MessageKey {
                        chat: chat.clone(),
                        id: self.next_id(),
                        from_me: true,
                    },
                    sender: ME.to_owned(),
                    sender_name: None,
                    timestamp: now(),
                    content: MessageContent::System(match secs {
                        Some(s) => format!(
                            "Você ativou as mensagens temporárias ({} dias)",
                            (s / 86_400).max(1)
                        ),
                        None => "Você desativou as mensagens temporárias".to_owned(),
                    }),
                    status: MessageStatus::Read,
                    quoted: None,
                    reactions: Vec::new(),
                    edited: false,
                };
                let result = self
                    .store
                    .set_chat_ephemeral(&chat, secs)
                    .and_then(|()| self.store.upsert_message(&notice).map(|_| ()));
                reply.send(result.map_err(|e| format!("{e:#}")));
                changed(self, &chat);
            }
            _ => {}
        }
    }

    fn patch(&self, chat: &str, patch: ChatPatch) {
        self.report(self.store.patch_chat(chat, &patch));
        self.emit(Event::ChatsChanged);
    }

    /// Perfil, privacidade e bloqueios (respondem pelo `Reply`).
    fn account_command(&mut self, command: Command) {
        match command {
            Command::GetProfile { reply } => {
                reply.send(Ok(Profile {
                    jid: ME.to_owned(),
                    push_name: Some(self.account.push_name.clone()),
                    about: self.account.about.clone(),
                    avatar_path: self.account.avatar.clone(),
                }));
            }
            Command::SetPushName { name, reply } => {
                self.account.push_name = name.clone();
                reply.send(Ok(()));
                self.emit(Event::Account {
                    jid: ME.to_owned(),
                    push_name: Some(name),
                });
            }
            Command::SetAbout { text, reply } => {
                self.account.about = Some(text).filter(|t| !t.is_empty());
                reply.send(Ok(()));
            }
            Command::SetProfilePicture { jpeg, reply } => {
                self.counter += 1;
                let dir = self.files_dir.join("avatars");
                let path = dir.join(format!("me-{}.jpg", self.counter));
                let result = std::fs::create_dir_all(&dir)
                    .and_then(|()| std::fs::write(&path, &jpeg))
                    .map_err(|e| format!("Não deu para gravar a foto: {e}"));
                if result.is_ok() {
                    if let Some(old) = self.account.avatar.replace(path.clone()) {
                        let _ = std::fs::remove_file(old);
                    }
                    self.report(self.store.upsert_contact(&Contact {
                        jid: ME.to_owned(),
                        name: None,
                        push_name: None,
                        avatar_path: Some(path),
                    }));
                    self.emit(Event::ContactsChanged);
                }
                reply.send(result);
            }
            Command::RemoveProfilePicture { reply } => {
                if let Some(old) = self.account.avatar.take() {
                    let _ = std::fs::remove_file(old);
                }
                self.report(self.store.clear_avatar(ME));
                self.emit(Event::ContactsChanged);
                reply.send(Ok(()));
            }
            Command::GetPrivacy { reply } => {
                reply.send(Ok(self.account.privacy.clone()));
            }
            Command::SetPrivacy {
                setting,
                value,
                reply,
            } => {
                if !setting.accepts(value) {
                    reply.send(Err("Essa opção não vale para esta configuração.".into()));
                    return;
                }
                let privacy = &mut self.account.privacy;
                let slot = match setting {
                    PrivacySetting::LastSeen => &mut privacy.last_seen,
                    PrivacySetting::Online => &mut privacy.online,
                    PrivacySetting::ProfilePhoto => &mut privacy.profile_photo,
                    PrivacySetting::About => &mut privacy.about,
                    PrivacySetting::Groups => &mut privacy.groups,
                    PrivacySetting::ReadReceipts => &mut privacy.read_receipts,
                };
                *slot = value;
                reply.send(Ok(()));
            }
            Command::SetDefaultDisappearing { secs, reply } => {
                self.account.privacy.default_disappearing_secs = secs.filter(|&s| s > 0);
                reply.send(Ok(()));
            }
            Command::GetBlocklist { reply } => {
                reply.send(Ok(self.account.blocked.clone()));
            }
            Command::Block { jid, reply } => {
                if !self.account.blocked.contains(&jid) {
                    self.account.blocked.push(jid);
                }
                reply.send(Ok(()));
            }
            Command::Unblock { jid, reply } => {
                self.account.blocked.retain(|j| *j != jid);
                reply.send(Ok(()));
            }
            _ => {}
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Shutdown => self.phase = Phase::Closed,
            Command::Reconnect => {
                // Pareando, não há sessão para retomar: o QR continua valendo.
                if self.phase == Phase::Connected {
                    self.schedule
                        .retain(|(_, action)| !matches!(action, Action::GoOnline));
                    self.emit(Event::Connection(ConnectionState::Connecting));
                    self.after(Duration::from_millis(700), Action::GoOnline);
                }
            }
            Command::SendText { chat, text, quoted } => {
                let quoted = quoted.and_then(|key| self.quote(&key));
                let reply = MessageContent::Text(format!("Eco: {text}"));
                let key = self.send_own(&chat, MessageContent::Text(text), quoted);
                self.simulate_delivery(&key, Some(reply));
            }
            Command::SendMedia {
                chat,
                path,
                kind,
                caption,
            } => {
                let size = std::fs::metadata(&path).ok().map(|m| m.len());
                let media = Media {
                    kind,
                    mime: mime_for(&path),
                    file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()),
                    size,
                    caption,
                    duration_secs: None,
                    width: None,
                    height: None,
                    thumbnail: None,
                    local_path: Some(path),
                    opaque: Vec::new(),
                };
                let key = self.send_own(&chat, MessageContent::Media(media), None);
                self.simulate_delivery(&key, None);
            }
            // Sem servidor não há como montar o som no protocolo: vai a figurinha.
            Command::SendSoundSticker { chat, sticker, .. } => {
                let media = Media {
                    kind: MediaKind::Sticker,
                    mime: "image/webp".to_owned(),
                    file_name: None,
                    size: std::fs::metadata(&sticker).ok().map(|m| m.len()),
                    caption: None,
                    duration_secs: None,
                    width: None,
                    height: None,
                    thumbnail: None,
                    local_path: Some(sticker),
                    opaque: Vec::new(),
                };
                let key = self.send_own(&chat, MessageContent::Media(media), None);
                self.simulate_delivery(&key, None);
            }
            Command::MarkRead { chat } => {
                let patch = ChatPatch {
                    unread: Some(0),
                    ..Default::default()
                };
                self.report(self.store.patch_chat(&chat, &patch));
                self.emit(Event::ChatsChanged);
            }
            Command::DownloadMedia { key } => {
                self.after(Duration::from_millis(800), Action::Download(key));
            }
            Command::MarkPlayed { key } => {
                if !key.from_me {
                    self.report(self.store.set_message_status(&key, MessageStatus::Played));
                    self.emit(Event::MessagesChanged { chat: key.chat });
                }
            }
            Command::React { key, emoji } => {
                let emoji = (!emoji.is_empty()).then_some(emoji.as_str());
                self.report(self.store.set_reaction(&key, ME, emoji, now()));
                self.emit(Event::MessagesChanged { chat: key.chat });
            }
            Command::Pin {
                key,
                pinned,
                duration_secs,
            } => {
                let at = now();
                let until = pinned.then(|| at + i64::from(duration_secs));
                self.report(self.store.set_pin(&key, at, until));
                self.emit(Event::MessagesChanged { chat: key.chat });
            }
            Command::Revoke { key } => {
                self.report(
                    self.store
                        .set_message_content(&key, &MessageContent::Revoked, false),
                );
                self.emit(Event::MessagesChanged {
                    chat: key.chat.clone(),
                });
                self.emit(Event::ChatsChanged);
            }
            Command::Edit { key, text } => {
                self.report(self.store.set_message_content(
                    &key,
                    &MessageContent::Text(text),
                    true,
                ));
                self.emit(Event::MessagesChanged {
                    chat: key.chat.clone(),
                });
                self.emit(Event::ChatsChanged);
            }
            Command::SetTyping { .. } => {}
            Command::SubscribePresence { jid } => {
                if ChatKind::from_jid(&jid) == ChatKind::Direct {
                    let online = self.random().is_multiple_of(2);
                    let last_seen = Some(now() - (self.random() % (6 * HOUR as u64)) as i64);
                    self.emit(Event::Presence {
                        jid,
                        online,
                        last_seen,
                    });
                }
            }
            Command::FetchAvatar { jid, .. } => self.fetch_avatar(jid),
            // O demo só tem as fotos pequenas que ele mesmo desenha: devolve a mesma.
            Command::FetchFullAvatar { jid, reply, .. } => {
                self.fetch_avatar(jid.clone());
                reply.send(Ok(self
                    .store
                    .get_contact(&jid)
                    .ok()
                    .flatten()
                    .and_then(|c| c.avatar_path)));
            }
            Command::RequestPairingCode { phone } => {
                if self.phase != Phase::Pairing {
                    return;
                }
                log::info!("demo: código de pareamento pedido para {phone}");
                const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTVWXYZ23456789";
                let code: String = (0..8).map(|_| char::from(*self.pick(ALPHABET))).collect();
                self.schedule
                    .retain(|(_, action)| !matches!(action, Action::Connect | Action::ShowQr));
                self.emit(Event::Connection(ConnectionState::PairingCode {
                    code,
                    expires_in_secs: 60,
                }));
                if !self.stay_on_pairing {
                    self.after(Duration::from_secs(5), Action::Connect);
                }
            }
            Command::Logout => {
                self.schedule.clear();
                if let Ok(chats) = self.store.list_chats() {
                    for chat in chats {
                        self.report(self.store.delete_chat(&chat.jid));
                    }
                }
                self.phase = Phase::Pairing;
                self.emit(Event::ChatsChanged);
                self.emit(Event::Connection(ConnectionState::LoggedOut));
                self.after(Duration::from_millis(1500), Action::ShowQr);
            }
            command @ (Command::MarkUnread { .. }
            | Command::SetPinned { .. }
            | Command::SetArchived { .. }
            | Command::SetMuted { .. }
            | Command::DeleteChat { .. }
            | Command::ClearChat { .. }
            | Command::DeleteForMe { .. }
            | Command::SetChatDisappearing { .. }) => self.chat_action(command),
            command @ (Command::GetProfile { .. }
            | Command::SetPushName { .. }
            | Command::SetAbout { .. }
            | Command::SetProfilePicture { .. }
            | Command::RemoveProfilePicture { .. }
            | Command::GetPrivacy { .. }
            | Command::SetPrivacy { .. }
            | Command::SetDefaultDisappearing { .. }
            | Command::GetBlocklist { .. }
            | Command::Block { .. }
            | Command::Unblock { .. }) => self.account_command(command),
            Command::Call(command) => self.call_command(command),
            Command::Status(command) => self.status_command(command),
            Command::Channel(command) => self.channel_command(command),
            Command::ChatMenu(command) => self.chat_menu_command(command),
            Command::Media(command) => self.media_command(command),
        }
    }

    /// Painel de figurinhas: reenvio copia a mídia da mensagem de origem; favoritas e
    /// miniaturas não têm o que sincronizar aqui.
    fn media_command(&mut self, command: emberzap_core::MediaCommand) {
        use emberzap_core::MediaCommand;
        match command {
            MediaCommand::FetchThumbnails { .. } | MediaCommand::FetchLinkImages { .. } => {}
            MediaCommand::FetchStickerAudio { reply, .. } => {
                reply.send(Err("a demonstração não tem figurinhas com som".to_owned()));
            }
            MediaCommand::SetStickerFavorite { reply, .. } => {
                reply.send(Ok(()));
            }
            MediaCommand::SendExisting {
                chat,
                source,
                quoted,
                reply,
            } => match self.store.get_message(&source) {
                Ok(Some(Message {
                    content: MessageContent::Media(mut media),
                    ..
                })) => {
                    media.caption = None;
                    let quoted = quoted.and_then(|key| self.quote(&key));
                    let key = self.send_own(&chat, MessageContent::Media(media), quoted);
                    self.simulate_delivery(&key, None);
                    reply.send(Ok(()));
                }
                _ => {
                    reply.send(Err("A figurinha não está mais no histórico.".into()));
                }
            },
        }
    }

    fn report(&self, result: anyhow::Result<()>) {
        if let Err(err) = result {
            self.emit(Event::Error {
                context: "Demonstração".into(),
                message: format!("{err:#}"),
            });
        }
    }

    fn qr_payload(&mut self) -> String {
        const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut part =
            |len: usize| -> String { (0..len).map(|_| char::from(*self.pick(B64))).collect() };
        let reference = part(26);
        let noise = part(43);
        let identity = part(43);
        let secret = part(43);
        format!("2@{reference},{noise}=,{identity}=,{secret}=")
    }

    fn quote(&self, key: &MessageKey) -> Option<Quoted> {
        let message = self.store.get_message(key).ok().flatten()?;
        Some(Quoted {
            id: message.key.id,
            sender: message.sender,
            preview: message.content.preview(),
            chat: None,
        })
    }

    fn send_own(
        &mut self,
        chat: &str,
        content: MessageContent,
        quoted: Option<Quoted>,
    ) -> MessageKey {
        let key = MessageKey {
            chat: chat.to_owned(),
            id: self.next_id(),
            from_me: true,
        };
        let message = Message {
            key: key.clone(),
            sender: ME.to_owned(),
            sender_name: None,
            timestamp: now(),
            content,
            status: MessageStatus::Pending,
            quoted,
            reactions: Vec::new(),
            edited: false,
        };
        if let Err(err) = self.store.upsert_message(&message) {
            self.report(Err(err));
        }
        self.emit(Event::MessagesChanged {
            chat: chat.to_owned(),
        });
        self.emit(Event::ChatsChanged);
        key
    }

    fn simulate_delivery(&mut self, key: &MessageKey, reply: Option<MessageContent>) {
        let ms = Duration::from_millis;
        self.after(ms(500), Action::Status(key.clone(), MessageStatus::Sent));
        self.after(
            ms(1200),
            Action::Status(key.clone(), MessageStatus::Delivered),
        );
        self.after(ms(2500), Action::Status(key.clone(), MessageStatus::Read));
        let Some(reply) = reply else {
            return;
        };
        let sender = self.reply_sender(&key.chat);
        if self.random().is_multiple_of(3) {
            self.after(ms(4000), Action::React(key.clone(), sender.clone()));
        }
        self.after(
            ms(3000),
            Action::Activity {
                chat: key.chat.clone(),
                participant: sender.clone(),
                activity: ChatActivity::Typing,
            },
        );
        self.after(
            ms(5200),
            Action::Incoming {
                chat: key.chat.clone(),
                sender,
                content: reply,
            },
        );
    }

    /// Participantes de um grupo da demonstração: quem já escreveu nele, em ordem estável.
    pub(crate) fn group_members_of(&self, chat: &str) -> Vec<Jid> {
        let mut members: Vec<Jid> = self
            .store
            .list_messages(chat, None, 200)
            .unwrap_or_default()
            .into_iter()
            .filter(|m| !m.key.from_me && m.sender != chat)
            .map(|m| m.sender)
            .collect();
        members.sort();
        members.dedup();
        if members.is_empty() {
            members.push(contact_jid(2));
        }
        members
    }

    /// Quem responde: o próprio contato numa conversa direta, ou alguém do grupo.
    fn reply_sender(&mut self, chat: &str) -> Jid {
        if ChatKind::from_jid(chat) != ChatKind::Group {
            return chat.to_owned();
        }
        let members: Vec<Jid> = self
            .store
            .list_messages(chat, None, 50)
            .unwrap_or_default()
            .into_iter()
            .filter(|m| !m.key.from_me && m.sender != chat)
            .map(|m| m.sender)
            .collect();
        if members.is_empty() {
            return contact_jid(2);
        }
        self.pick(&members).clone()
    }

    fn receive(&mut self, chat: &str, sender: &str, content: MessageContent) {
        let sender_name = self
            .store
            .get_contact(sender)
            .ok()
            .flatten()
            .and_then(|c| c.push_name.or(c.name));
        let message = Message {
            key: MessageKey {
                chat: chat.to_owned(),
                id: self.next_id(),
                from_me: false,
            },
            sender: sender.to_owned(),
            sender_name,
            timestamp: now(),
            content,
            status: MessageStatus::Delivered,
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        };
        if let Err(err) = self.store.upsert_message(&message) {
            self.report(Err(err));
        }
        self.report(self.store.add_unread(chat, 1));
        self.emit(Event::Activity {
            chat: chat.to_owned(),
            participant: sender.to_owned(),
            activity: ChatActivity::Idle,
        });
        self.emit(Event::MessagesChanged {
            chat: chat.to_owned(),
        });
        self.emit(Event::ChatsChanged);
    }

    fn random_incoming(&mut self) {
        if self.phase != Phase::Connected {
            return;
        }
        let candidates = [1, 2, 4, 5, 7, 8];
        let who = contact_jid(*self.pick(&candidates));
        let texts = [
            "Oi! Você viu minha última mensagem? 😅",
            "Bom dia ☀️",
            "Hahaha não acredito 😂",
            "Me liga quando puder 📞",
            "Já chegou aí?",
            "Valeu! 🙏",
        ];
        let text = (*self.pick(&texts)).to_owned();
        self.emit(Event::Activity {
            chat: who.clone(),
            participant: who.clone(),
            activity: ChatActivity::Typing,
        });
        self.after(
            Duration::from_millis(2500),
            Action::Incoming {
                chat: who.clone(),
                sender: who,
                content: MessageContent::Text(text),
            },
        );
        let next = 30 + self.random() % 30;
        self.after(Duration::from_secs(next), Action::RandomIncoming);
    }

    fn finish_download(&mut self, key: &MessageKey) {
        if key.chat == emberzap_core::STATUS_BROADCAST {
            self.finish_status_download(key);
            return;
        }
        let Ok(Some(message)) = self.store.get_message(key) else {
            return;
        };
        let MessageContent::Media(media) = &message.content else {
            return;
        };
        let dir = self.files_dir.join("media");
        let result = (|| -> anyhow::Result<PathBuf> {
            std::fs::create_dir_all(&dir)?;
            let path = match media.kind {
                MediaKind::Image | MediaKind::Sticker | MediaKind::Gif | MediaKind::Video => {
                    let path = dir.join(format!("{}.png", key.id));
                    let w = media.width.unwrap_or(800).clamp(16, 1280);
                    let h = media.height.unwrap_or(600).clamp(16, 1280);
                    gradient_image(w, h, hash(&key.id)).save(&path)?;
                    path
                }
                // Áudio de verdade (WAV), para o player conseguir tocar na demonstração.
                MediaKind::Voice | MediaKind::Audio => {
                    let path = dir.join(format!("{}.wav", key.id));
                    let secs = media.duration_secs.unwrap_or(8).clamp(1, 120);
                    std::fs::write(&path, demo_wav(secs, hash(&key.id)))?;
                    path
                }
                _ => {
                    let name = media
                        .file_name
                        .clone()
                        .unwrap_or_else(|| format!("{}.bin", key.id));
                    let path = dir.join(name);
                    std::fs::write(&path, b"arquivo de demonstracao do EmberZap\n")?;
                    path
                }
            };
            Ok(path)
        })();
        match result {
            Ok(path) => {
                self.report(self.store.set_media_path(key, &path));
                self.emit(Event::MediaDownloaded {
                    key: key.clone(),
                    path,
                });
                self.emit(Event::MessagesChanged {
                    chat: key.chat.clone(),
                });
            }
            Err(err) => self.emit(Event::Error {
                context: "Download".into(),
                message: format!("{err:#}"),
            }),
        }
    }

    fn fetch_avatar(&mut self, jid: Jid) {
        if !self.avatars_requested.insert(jid.clone()) || !hash(&jid).is_multiple_of(3) {
            return;
        }
        let dir = self.files_dir.join("avatars");
        let path = dir.join(format!("{}.png", jid.replace(['@', '.'], "_")));
        let result = std::fs::create_dir_all(&dir)
            .map_err(anyhow::Error::from)
            .and_then(|()| {
                gradient_image(192, 192, hash(&jid))
                    .save(&path)
                    .map_err(anyhow::Error::from)
            });
        if let Err(err) = result {
            log::warn!("demo: falha ao gerar avatar: {err:#}");
            return;
        }
        let contact = Contact {
            jid,
            name: None,
            push_name: None,
            avatar_path: Some(path),
        };
        self.report(self.store.upsert_contact(&contact));
        self.emit(Event::ContactsChanged);
    }

    fn populate(&mut self) -> anyhow::Result<()> {
        let mut seed = Seed {
            demo_counter: &mut self.counter,
            now: now(),
            messages: Vec::new(),
        };
        for (index, name, push) in CONTACTS {
            self.store.upsert_contact(&Contact {
                jid: contact_jid(*index),
                name: name.map(str::to_owned),
                push_name: push.map(str::to_owned),
                avatar_path: None,
            })?;
        }

        let c = contact_jid;
        let mom = c(3);
        seed.text(
            &mom,
            by(&mom),
            DAY + 2 * HOUR,
            "Filho, você vem almoçar domingo?",
        );
        seed.text(&mom, None, DAY + HOUR, "Vou sim, mãe! Levo a sobremesa 🍰");
        let cake = seed.push(
            &mom,
            by(&mom),
            DAY + 55 * MIN,
            image(Some("Olha o bolo que eu fiz 😍"), 1080, 1350, 7),
        );
        seed.react(&cake, ME, "❤️");
        seed.text(
            &mom,
            None,
            3 * HOUR,
            "Que delícia!! Guarda um pedaço pra mim",
        );
        seed.push(&mom, by(&mom), 40 * MIN, voice(23));
        seed.text(
            &mom,
            by(&mom),
            38 * MIN,
            "Não esquece o guarda-chuva, vai chover ☔",
        );

        let family = group_jid(1);
        seed.push(
            &family,
            by(&family),
            30 * DAY,
            MessageContent::System("Mãe criou o grupo “Família 👨‍👩‍👧‍👦”".into()),
        );
        seed.text(
            &family,
            by(&c(20)),
            2 * DAY + 3 * HOUR,
            "Bom dia, família! 🌻☀️",
        );
        seed.push(
            &family,
            by(&c(2)),
            2 * DAY + 2 * HOUR,
            image(Some("Foto do churrasco de ontem"), 1600, 1200, 3),
        );
        let missing = seed.text(&family, None, 2 * DAY + HOUR, "Que saudade de todo mundo");
        seed.react(&missing, &mom, "❤️");
        seed.react(&missing, &c(20), "😢");
        let lunch = seed.text(
            &family,
            by(&mom),
            5 * HOUR,
            "Domingo almoço aqui em casa, todos confirmados?",
        );
        seed.reply(
            &family,
            by(&c(2)),
            4 * HOUR,
            "Confirmadíssimo! 🙌",
            &lunch,
            "Domingo almoço aqui em casa, todos confirmados?",
        );
        seed.text(&family, by(&c(20)), 3 * HOUR, "Vou fazer a lasanha 😋");
        seed.push(
            &family,
            by(&mom),
            25 * MIN,
            MessageContent::Location {
                latitude: -23.5614,
                longitude: -46.6559,
                name: Some("Casa da Mãe".into()),
            },
        );
        seed.text(&family, by(&c(2)), 12 * MIN, "Alguém pode buscar a vovó?");

        let ana = c(1);
        seed.text(
            &ana,
            by(&ana),
            3 * DAY,
            "Oi! Tudo bem? Terminei o relatório 📊",
        );
        seed.text(
            &ana,
            None,
            3 * DAY - 10 * MIN,
            "Tudo ótimo, e você? Manda aí!",
        );
        let report = seed.push(
            &ana,
            by(&ana),
            3 * DAY - 12 * MIN,
            document("Relatório_Q3_2026.pdf", "application/pdf", 2_457_600),
        );
        seed.reply(
            &ana,
            None,
            3 * DAY - 20 * MIN,
            "Valeu! Vou dar uma olhada hoje à noite",
            &report,
            "📄 Relatório_Q3_2026.pdf",
        );
        let edited = seed.text(
            &ana,
            by(&ana),
            2 * DAY,
            "Me avisa se tiver alguma dúvida 😉",
        );
        seed.edit(&edited);
        seed.push(&ana, by(&ana), 2 * DAY - 5 * MIN, MessageContent::Revoked);
        let praise = seed.text(&ana, None, 10 * MIN, "Li tudo, ficou excelente! 👏👏 Só ajustaria o gráfico da página 4, as cores estão bem parecidas.");
        seed.status(&praise, MessageStatus::Delivered);

        let work = group_jid(3);
        seed.push(
            &work,
            by(&work),
            20 * DAY,
            MessageContent::System("Carlos Eduardo adicionou você".into()),
        );
        let meeting = seed.text(
            &work,
            by(&c(4)),
            DAY + 5 * HOUR,
            "Pessoal, a reunião de amanhã foi remarcada para as 10h",
        );
        seed.react(&meeting, &c(5), "👍");
        seed.react(&meeting, &c(6), "👍");
        seed.text(&work, by(&c(5)), DAY + 4 * HOUR, "Ok, anotado ✅");
        seed.push(
            &work,
            by(&c(6)),
            DAY + 3 * HOUR,
            document(
                "cronograma.xlsx",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                48_200,
            ),
        );
        let pr = seed.text(&work, by(&c(4)), 2 * HOUR, "Alguém revisou o PR #42?");
        seed.reply(
            &work,
            by(&c(5)),
            HOUR,
            "Revisei, deixei uns comentários",
            &pr,
            "Alguém revisou o PR #42?",
        );
        seed.push(
            &work,
            by(&c(6)),
            50 * MIN,
            image(Some("Print do erro no build"), 1920, 1080, 11),
        );
        seed.text(
            &work,
            by(&c(4)),
            15 * MIN,
            "Vamos subir a versão 0.2 hoje à tarde 🚀",
        );

        let joao = c(2);
        seed.text(&joao, by(&joao), DAY + 6 * HOUR, "Bora jogar hoje?");
        seed.text(&joao, None, DAY + 5 * HOUR, "Bora! 20h?");
        seed.push(&joao, by(&joao), DAY + 5 * HOUR - 2 * MIN, sticker());
        seed.text(&joao, None, DAY + 5 * HOUR - 3 * MIN, "👍");

        let soccer = group_jid(2);
        seed.text(
            &soccer,
            by(&c(8)),
            3 * DAY + 4 * HOUR,
            "Quem confirma pra quinta?",
        );
        seed.text(&soccer, by(&c(11)), 3 * DAY + 3 * HOUR, "Eu");
        seed.text(&soccer, by(&c(13)), 3 * DAY + 3 * HOUR, "Tô dentro");
        seed.text(&soccer, None, 3 * DAY + 2 * HOUR, "Confirmado ⚽");
        seed.push(
            &soccer,
            by(&c(15)),
            3 * DAY + HOUR,
            video(Some("Golaço da semana passada"), 42),
        );

        seed.text(
            &c(4),
            by(&c(4)),
            5 * HOUR,
            "Você tem um minuto pra uma call?",
        );

        seed.push(
            &c(5),
            None,
            2 * DAY + HOUR,
            MessageContent::ContactCard {
                display_name: "Dr. Paulo Mendes".into(),
                vcard:
                    "BEGIN:VCARD\nVERSION:3.0\nFN:Dr. Paulo Mendes\nTEL:+5511912345678\nEND:VCARD"
                        .into(),
            },
        );
        seed.text(&c(5), by(&c(5)), 2 * DAY, "Obrigada!! 🙏");

        seed.text(&c(9), by(&c(9)), 6 * DAY, "Oi, aqui é a Bia da academia 💪");
        seed.text(
            &c(10),
            by(&c(10)),
            20 * DAY,
            "Olá! Seu pedido foi enviado. Código de rastreio: BR123456789",
        );

        let trip = group_jid(5);
        seed.text(&trip, by(&c(7)), 2 * DAY, "Já reservei a pousada!");
        seed.text(&trip, by(&c(16)), 2 * DAY - HOUR, "Aaaaah que demais 🤩🤩");
        seed.push(
            &trip,
            by(&c(14)),
            7 * HOUR,
            MessageContent::Location {
                latitude: -27.6297,
                longitude: -48.4486,
                name: Some("Praia da Joaquina".into()),
            },
        );
        seed.push(&trip, by(&c(16)), 6 * HOUR, gif());
        seed.push(
            &trip,
            by(&c(14)),
            2 * HOUR,
            image(Some("olha a vista 😍"), 1200, 900, 5),
        );

        let link = seed.text(&c(7), None, 4 * HOUR, "Te mando o link da pousada depois");
        seed.status(&link, MessageStatus::Sent);

        let news = "120363999999999999@newsletter".to_owned();
        seed.text(
            &news,
            by(&news),
            8 * HOUR,
            "📰 Rust 1.99 é lançado com novidades em closures assíncronas",
        );

        let condo = group_jid(4);
        seed.text(
            &condo,
            by(&c(18)),
            5 * DAY,
            "Aviso: a água será cortada amanhã das 9h às 12h",
        );
        seed.text(&condo, by(&c(17)), 4 * DAY, "Alguém viu um gato cinza? 🐈");

        seed.text(&c(19), by(&c(19)), 40 * DAY, "Valeu pela ajuda!");
        seed.push(&c(20), by(&c(20)), 2 * DAY + 4 * HOUR, voice(65));
        seed.text(&c(20), None, 2 * DAY + 3 * HOUR, "Te amo, vó ❤️");
        seed.push(
            &c(12),
            by(&c(12)),
            9 * DAY,
            MessageContent::Media(Media {
                file_name: Some("ensaio_banda.mp3".into()),
                ..media(MediaKind::Audio, "audio/mpeg", None)
            }),
        );
        let late = seed.text(&c(11), None, DAY + 2 * HOUR, "Chego em 10 minutos");
        seed.status(&late, MessageStatus::Failed);

        let phrases = [
            "Oi! Tudo certo?",
            "Combinado então 👍",
            "Obrigado pelo contato.",
            "Feliz aniversário!! 🎂🎉",
            "Pode deixar.",
            "Até amanhã!",
            "📷 Foto",
            "Kkkkkk",
        ];
        for i in 0..self.extra_chats {
            let jid = format!("55219{:08}@s.whatsapp.net", 10_000 + i);
            let first = FIRST_NAMES[i % FIRST_NAMES.len()];
            let last = LAST_NAMES[(i / FIRST_NAMES.len() + i * 7) % LAST_NAMES.len()];
            self.store.upsert_contact(&Contact {
                jid: jid.clone(),
                name: Some(format!("{first} {last}")),
                push_name: None,
                avatar_path: None,
            })?;
            let ago = 10 * DAY + (i as i64 * 37 % 400) * DAY / 2 + (i as i64 % 24) * HOUR;
            let phrase = phrases[i % phrases.len()];
            let from = if i % 3 == 0 { None } else { by(&jid) };
            seed.text(&jid, from, ago, phrase);
        }

        let messages = std::mem::take(&mut seed.messages);
        self.store.upsert_messages(&messages)?;
        for (key, sender, emoji, ts) in seed_reactions(&messages) {
            self.store
                .set_reaction(&key, &sender, Some(emoji.as_str()), ts)?;
        }

        let chats: [(&str, &str); 5] = [
            ("Família 👨‍👩‍👧‍👦", &family),
            ("Futebol de quinta ⚽", &soccer),
            ("Trabalho — Projeto EmberZap", &work),
            ("Condomínio Bloco B", &condo),
            ("Viagem pra Floripa 🏖️", &trip),
        ];
        for (name, jid) in chats {
            self.store.patch_chat(
                jid,
                &ChatPatch {
                    name: Some(name.into()),
                    ..Default::default()
                },
            )?;
        }
        self.store.patch_chat(
            &news,
            &ChatPatch {
                name: Some("Notícias Tech".into()),
                muted_until: Some(Some(i64::MAX)),
                ..Default::default()
            },
        )?;

        let flags: [(&str, ChatPatch); 9] = [
            (
                &mom,
                ChatPatch {
                    pinned: Some(true),
                    unread: Some(2),
                    ..Default::default()
                },
            ),
            (
                &family,
                ChatPatch {
                    pinned: Some(true),
                    unread: Some(5),
                    ..Default::default()
                },
            ),
            (
                &work,
                ChatPatch {
                    unread: Some(12),
                    ..Default::default()
                },
            ),
            (
                &c(4),
                ChatPatch {
                    unread: Some(1),
                    ..Default::default()
                },
            ),
            (
                &trip,
                ChatPatch {
                    unread: Some(3),
                    muted_until: Some(Some(now() + 8 * HOUR)),
                    ..Default::default()
                },
            ),
            (
                &c(9),
                ChatPatch {
                    unread: Some(1),
                    ..Default::default()
                },
            ),
            (
                &condo,
                ChatPatch {
                    archived: Some(true),
                    muted_until: Some(Some(i64::MAX)),
                    unread: Some(8),
                    ..Default::default()
                },
            ),
            (
                &c(19),
                ChatPatch {
                    archived: Some(true),
                    ..Default::default()
                },
            ),
            (
                &c(10),
                ChatPatch {
                    archived: Some(true),
                    ..Default::default()
                },
            ),
        ];
        for (jid, patch) in flags {
            self.store.patch_chat(jid, &patch)?;
        }
        // Uma conversa com mensagens temporárias, para o relógio no avatar.
        self.store.set_chat_ephemeral(&c(7), Some(604_800))?;
        Ok(())
    }
}

/// Acumula as mensagens iniciais para gravar numa transação só.
struct Seed<'a> {
    demo_counter: &'a mut u64,
    now: i64,
    messages: Vec<Message>,
}

impl Seed<'_> {
    fn push(
        &mut self,
        chat: &str,
        sender: Option<&str>,
        ago: i64,
        content: MessageContent,
    ) -> MessageKey {
        *self.demo_counter += 1;
        let from_me = sender.is_none();
        let key = MessageKey {
            chat: chat.to_owned(),
            id: format!("3EB0SEED{:08X}", *self.demo_counter),
            from_me,
        };
        let sender = sender.unwrap_or(ME).to_owned();
        let sender_name = (!from_me && sender != chat)
            .then(|| {
                CONTACTS
                    .iter()
                    .find(|(index, _, _)| contact_jid(*index) == sender)
                    .and_then(|(_, name, push)| push.or(*name))
                    .map(str::to_owned)
            })
            .flatten();
        self.messages.push(Message {
            key: key.clone(),
            sender,
            sender_name,
            timestamp: self.now - ago,
            content,
            status: if from_me {
                MessageStatus::Read
            } else {
                MessageStatus::Delivered
            },
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        });
        key
    }

    fn text(&mut self, chat: &str, sender: Option<&str>, ago: i64, text: &str) -> MessageKey {
        self.push(chat, sender, ago, MessageContent::Text(text.to_owned()))
    }

    fn reply(
        &mut self,
        chat: &str,
        sender: Option<&str>,
        ago: i64,
        text: &str,
        quoted: &MessageKey,
        quoted_preview: &str,
    ) -> MessageKey {
        let quoted_sender = self
            .find(quoted)
            .map(|m| m.sender.clone())
            .unwrap_or_default();
        let key = self.text(chat, sender, ago, text);
        if let Some(message) = self.messages.last_mut() {
            message.quoted = Some(Quoted {
                id: quoted.id.clone(),
                sender: quoted_sender,
                preview: quoted_preview.to_owned(),
                chat: None,
            });
        }
        key
    }

    fn find(&mut self, key: &MessageKey) -> Option<&mut Message> {
        self.messages.iter_mut().find(|m| m.key == *key)
    }

    fn react(&mut self, key: &MessageKey, sender: &str, emoji: &str) {
        if let Some(message) = self.find(key) {
            let ts = message.timestamp + 60;
            message.reactions.push(emberzap_core::Reaction {
                sender: sender.to_owned(),
                emoji: emoji.to_owned(),
                ts,
            });
        }
    }

    fn edit(&mut self, key: &MessageKey) {
        if let Some(message) = self.find(key) {
            message.edited = true;
        }
    }

    fn status(&mut self, key: &MessageKey, status: MessageStatus) {
        if let Some(message) = self.find(key) {
            message.status = status;
        }
    }
}

/// As reações também vão por `set_reaction`, porque o store pode preservar
/// as já gravadas (e ignorar as do `upsert`) em substituições.
fn seed_reactions(messages: &[Message]) -> Vec<(MessageKey, Jid, String, i64)> {
    messages
        .iter()
        .flat_map(|m| {
            m.reactions
                .iter()
                .map(|r| (m.key.clone(), r.sender.clone(), r.emoji.clone(), r.ts))
        })
        .collect()
}

const CONTACTS: &[(usize, Option<&str>, Option<&str>)] = &[
    (1, Some("Ana Beatriz"), Some("Ana")),
    (2, Some("João Pedro"), Some("JP")),
    (3, Some("Mãe ❤️"), Some("Marta")),
    (4, Some("Carlos Eduardo"), Some("Carlos")),
    (5, Some("Fernanda Lima"), Some("Fê")),
    (6, Some("Lucas Oliveira"), Some("Lucas")),
    (7, Some("Júlia Martins"), Some("Ju")),
    (8, Some("Rafael Souza"), Some("Rafa")),
    (9, None, Some("Bia")),
    (10, None, None),
    (11, Some("Pedro Henrique"), Some("PH")),
    (12, Some("Camila Rocha"), Some("Camila")),
    (13, Some("Gustavo Almeida"), Some("Guga")),
    (14, Some("Larissa Costa"), Some("Lari")),
    (15, Some("Thiago Ribeiro"), Some("Thiago")),
    (16, Some("Marina Duarte"), Some("Mari")),
    (17, Some("Bruno Carvalho"), Some("Bruno")),
    (18, Some("Patrícia Gomes"), Some("Patrícia (síndica)")),
    (19, Some("Diego Fernandes"), Some("Diego")),
    (20, Some("Vovó Lourdes"), Some("Lourdes")),
];

const FIRST_NAMES: &[&str] = &[
    "Alice",
    "Bernardo",
    "Cecília",
    "Davi",
    "Elisa",
    "Felipe",
    "Giovana",
    "Heitor",
    "Isabela",
    "Joaquim",
    "Lívia",
    "Matheus",
    "Natália",
    "Otávio",
    "Paula",
    "Renato",
    "Sofia",
    "Túlio",
    "Valentina",
    "Yuri",
];

const LAST_NAMES: &[&str] = &[
    "Andrade",
    "Barbosa",
    "Cardoso",
    "Dias",
    "Esteves",
    "Freitas",
    "Gonçalves",
    "Holanda",
    "Lopes",
    "Monteiro",
    "Nogueira",
    "Pereira",
    "Queiroz",
    "Siqueira",
    "Teixeira",
    "Vasconcelos",
];

/// Remetente de uma mensagem semeada; `None` é a própria conta.
fn by(jid: &str) -> Option<&str> {
    Some(jid)
}

fn contact_jid(index: usize) -> Jid {
    format!("551198765{index:04}@s.whatsapp.net")
}

fn group_jid(index: usize) -> Jid {
    format!("12036300000000{index:04}@g.us")
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn hash(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

fn media(kind: MediaKind, mime: &str, caption: Option<&str>) -> Media {
    Media {
        kind,
        mime: mime.to_owned(),
        file_name: None,
        size: None,
        caption: caption.map(str::to_owned),
        duration_secs: None,
        width: None,
        height: None,
        thumbnail: None,
        local_path: None,
        opaque: Vec::new(),
    }
}

fn image(caption: Option<&str>, width: u32, height: u32, seed: u32) -> MessageContent {
    MessageContent::Media(Media {
        width: Some(width),
        height: Some(height),
        size: Some(u64::from(width * height / 6)),
        thumbnail: thumbnail(width, height, seed),
        ..media(MediaKind::Image, "image/jpeg", caption)
    })
}

fn video(caption: Option<&str>, secs: u32) -> MessageContent {
    MessageContent::Media(Media {
        width: Some(1280),
        height: Some(720),
        duration_secs: Some(secs),
        size: Some(u64::from(secs) * 400_000),
        thumbnail: thumbnail(1280, 720, 21),
        ..media(MediaKind::Video, "video/mp4", caption)
    })
}

fn gif() -> MessageContent {
    MessageContent::Media(Media {
        width: Some(480),
        height: Some(270),
        duration_secs: Some(3),
        thumbnail: thumbnail(480, 270, 17),
        ..media(MediaKind::Gif, "video/mp4", None)
    })
}

fn sticker() -> MessageContent {
    MessageContent::Media(Media {
        width: Some(512),
        height: Some(512),
        thumbnail: thumbnail(512, 512, 29),
        ..media(MediaKind::Sticker, "image/webp", None)
    })
}

fn voice(secs: u32) -> MessageContent {
    MessageContent::Media(Media {
        duration_secs: Some(secs),
        size: Some(u64::from(secs) * 2_000),
        ..media(MediaKind::Voice, "audio/ogg; codecs=opus", None)
    })
}

fn document(name: &str, mime: &str, size: u64) -> MessageContent {
    MessageContent::Media(Media {
        file_name: Some(name.to_owned()),
        size: Some(size),
        ..media(MediaKind::Document, mime, None)
    })
}

/// Gradiente colorido determinístico, usado em miniaturas, avatares e mídias
/// "baixadas".
fn gradient_image(width: u32, height: u32, seed: u32) -> image::RgbaImage {
    let hue = (seed % 360) as f32;
    let (r1, g1, b1) = hsv(hue, 0.55, 0.95);
    let (r2, g2, b2) = hsv((hue + 70.0) % 360.0, 0.75, 0.55);
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let sun = ((seed >> 3) % 100) as f32 / 100.0;
    image::RgbaImage::from_fn(width, height, |x, y| {
        let t = (x as f32 / w * 0.35 + y as f32 / h * 0.65).clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let (mut r, mut g, mut b) = (mix(r1, r2), mix(g1, g2), mix(b1, b2));
        let dx = x as f32 / w - (0.25 + sun * 0.5);
        let dy = y as f32 / h - 0.32;
        if dx * dx + dy * dy < 0.012 {
            (r, g, b) = (255.0, 244.0, 214.0);
        }
        image::Rgba([r as u8, g as u8, b as u8, 255])
    })
}

fn hsv(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as u32 {
        0..60 => (c, x, 0.0),
        60..120 => (x, c, 0.0),
        120..180 => (0.0, c, x),
        180..240 => (0.0, x, c),
        240..300 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    ((r + m) * 255.0, (g + m) * 255.0, (b + m) * 255.0)
}

/// Miniatura JPEG pequena como as que vêm embutidas nas mensagens.
fn thumbnail(width: u32, height: u32, seed: u32) -> Option<Vec<u8>> {
    let scale = 72.0 / width.max(height).max(1) as f32;
    let w = ((width as f32 * scale) as u32).max(8);
    let h = ((height as f32 * scale) as u32).max(8);
    let rgb = image::DynamicImage::ImageRgba8(gradient_image(w, h, seed * 97)).to_rgb8();
    let mut bytes = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 70);
    match encoder.encode_image(&rgb) {
        Ok(()) => Some(bytes),
        Err(err) => {
            log::warn!("demo: falha ao gerar miniatura: {err}");
            None
        }
    }
}

/// WAV mono 16 kHz de `secs` segundos: um tom que sobe e desce com "sílabas",
/// para a forma de onda e o player terem o que mostrar.
fn demo_wav(secs: u32, seed: u32) -> Vec<u8> {
    const RATE: u32 = 16_000;
    let frames = secs * RATE;
    let data_len = frames * 2;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    let base = 180.0 + (seed % 120) as f32;
    let mut phase = 0.0f32;
    for i in 0..frames {
        let t = i as f32 / RATE as f32;
        let syllable = (t * 3.1 + (seed % 7) as f32).sin().abs();
        let envelope = syllable * (0.55 + 0.45 * (t * 0.7).sin().abs());
        let freq = base * (1.0 + 0.15 * (t * 1.3).sin());
        phase += std::f32::consts::TAU * freq / RATE as f32;
        if phase > std::f32::consts::TAU {
            phase -= std::f32::consts::TAU;
        }
        let sample = (phase.sin() * envelope * 0.35 * f32::from(i16::MAX)) as i16;
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

fn mime_for(path: &Path) -> String {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc::{self, RecvTimeoutError};

    use super::*;

    /// Avisa quando o último clone do `sink` é solto (o backend terminou).
    struct DropSignal(mpsc::Sender<()>);

    impl Drop for DropSignal {
        fn drop(&mut self) {
            let _ = self.0.send(());
        }
    }

    #[test]
    fn goes_online_with_account_reconnects_and_shuts_down() {
        let store: Arc<dyn ChatStore> =
            Arc::new(emberzap_store::SqliteChatStore::open_in_memory().expect("store"));
        let (events_tx, events) = mpsc::channel::<Event>();
        let events_tx = Mutex::new(events_tx);
        let (done_tx, done) = mpsc::channel();
        let signal = DropSignal(done_tx);
        let sink: EventSink = Arc::new(move |event| {
            let _ = &signal;
            let _ = events_tx.lock().map(|tx| tx.send(event));
        });
        let files = std::env::temp_dir().join(format!("emberzap-demo-test-{}", std::process::id()));
        let commands = spawn_in(Arc::clone(&store), sink, files.clone());

        let wait_for = |pred: &dyn Fn(&Event) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                match events.recv_timeout(left) {
                    Ok(event) if pred(&event) => return event,
                    Ok(_) => {}
                    Err(err) => panic!("evento esperado não chegou: {err:?}"),
                }
            }
        };

        wait_for(&|e| matches!(e, Event::Connection(ConnectionState::Online)));
        let Event::Account { jid, push_name } = wait_for(&|e| matches!(e, Event::Account { .. }))
        else {
            unreachable!()
        };
        assert_eq!(jid, ME);
        assert_eq!(push_name.as_deref(), Some(ME_PUSH_NAME));
        assert!(!store.list_chats().expect("chats").is_empty());

        assert!(commands.send(Command::Reconnect));
        wait_for(&|e| matches!(e, Event::Connection(ConnectionState::Connecting)));
        wait_for(&|e| matches!(e, Event::Connection(ConnectionState::Online)));
        wait_for(&|e| matches!(e, Event::Account { .. }));

        assert!(commands.send(Command::Shutdown));
        match done.recv_timeout(Duration::from_secs(3)) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {}
            Err(RecvTimeoutError::Timeout) => panic!("o backend não soltou o sink"),
        }
        let _ = std::fs::remove_dir_all(files);
    }

    #[test]
    fn demo_wav_has_header_and_expected_length() {
        let wav = demo_wav(2, 7);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 2 * 16_000 * 2);
    }
}
