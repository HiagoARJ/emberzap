//! Backend de demonstração: armazenamento em memória, conversas falsas e um
//! "telefone" que ecoa as mensagens enviadas. Nada é gravado em disco.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use ferrozap_core::{
    Chat, ChatActivity, ChatKind, ChatPatch, ChatStore, Command, CommandReceiver, CommandSender,
    ConnectionState, Contact, Event, EventSink, Media, MediaKind, Message, MessageContent,
    MessageKey, MessageStatus, Quoted, Reaction,
};

pub const OWN_JID: &str = "5511900000000@s.whatsapp.net";

#[derive(Default)]
struct Inner {
    chats: HashMap<String, Chat>,
    /// Por chat, ordenadas por (timestamp, id).
    messages: HashMap<String, BTreeMap<(i64, String), Message>>,
    contacts: HashMap<String, Contact>,
}

impl Inner {
    fn find(&self, key: &MessageKey) -> Option<(i64, String)> {
        self.messages.get(&key.chat).and_then(|map| {
            map.iter()
                .find(|(_, m)| m.key.id == key.id)
                .map(|(k, _)| k.clone())
        })
    }

    fn with_message<R>(
        &mut self,
        key: &MessageKey,
        f: impl FnOnce(&mut Message) -> R,
    ) -> Option<R> {
        let slot = self.find(key)?;
        self.messages
            .get_mut(&key.chat)
            .and_then(|map| map.get_mut(&slot))
            .map(f)
    }

    fn ensure_chat(&mut self, jid: &str) -> &mut Chat {
        self.chats.entry(jid.to_owned()).or_insert_with(|| Chat {
            jid: jid.to_owned(),
            kind: ChatKind::from_jid(jid),
            name: None,
            last_ts: 0,
            last_preview: None,
            unread: 0,
            archived: false,
            pinned: false,
            muted_until: None,
        })
    }

    fn refresh_preview(&mut self, jid: &str) {
        let last = self
            .messages
            .get(jid)
            .and_then(|map| map.values().next_back())
            .map(|m| (m.timestamp, m.content.preview()));
        if let Some((ts, preview)) = last {
            let chat = self.ensure_chat(jid);
            chat.last_ts = ts;
            chat.last_preview = Some(preview);
        }
    }

    fn upsert(&mut self, message: &Message) -> bool {
        let mut message = message.clone();
        let existing = self.find(&message.key);
        let is_new = existing.is_none();
        if let Some(slot) = existing
            && let Some(old) = self
                .messages
                .get_mut(&message.key.chat)
                .and_then(|map| map.remove(&slot))
        {
            message.reactions = old.reactions;
            if let (MessageContent::Media(new), MessageContent::Media(old)) =
                (&mut message.content, &old.content)
                && new.local_path.is_none()
            {
                new.local_path.clone_from(&old.local_path);
            }
        }
        let chat = message.key.chat.clone();
        self.ensure_chat(&chat);
        self.messages
            .entry(chat.clone())
            .or_default()
            .insert((message.timestamp, message.key.id.clone()), message);
        self.refresh_preview(&chat);
        is_new
    }
}

/// `ChatStore` em memória com a mesma semântica do armazenamento SQLite.
#[derive(Default)]
pub struct MemoryStore {
    inner: Mutex<Inner>,
}

impl MemoryStore {
    fn lock(&self) -> Result<MutexGuard<'_, Inner>> {
        self.inner
            .lock()
            .map_err(|_| anyhow!("armazenamento em memória envenenado"))
    }
}

impl ChatStore for MemoryStore {
    fn patch_chat(&self, jid: &str, patch: &ChatPatch) -> Result<()> {
        let mut inner = self.lock()?;
        let chat = inner.ensure_chat(jid);
        if let Some(name) = &patch.name {
            chat.name = Some(name.clone());
        }
        if let Some(unread) = patch.unread {
            chat.unread = unread;
        }
        if let Some(archived) = patch.archived {
            chat.archived = archived;
        }
        if let Some(pinned) = patch.pinned {
            chat.pinned = pinned;
        }
        if let Some(muted) = patch.muted_until {
            chat.muted_until = muted;
        }
        Ok(())
    }

    fn get_chat(&self, jid: &str) -> Result<Option<Chat>> {
        Ok(self.lock()?.chats.get(jid).cloned())
    }

    fn list_chats(&self) -> Result<Vec<Chat>> {
        let mut chats: Vec<Chat> = self.lock()?.chats.values().cloned().collect();
        chats.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then(b.last_ts.cmp(&a.last_ts))
                .then(a.jid.cmp(&b.jid))
        });
        Ok(chats)
    }

    fn add_unread(&self, jid: &str, count: u32) -> Result<()> {
        let mut inner = self.lock()?;
        let chat = inner.ensure_chat(jid);
        chat.unread = chat.unread.saturating_add(count);
        Ok(())
    }

    fn delete_chat(&self, jid: &str) -> Result<()> {
        let mut inner = self.lock()?;
        inner.chats.remove(jid);
        inner.messages.remove(jid);
        Ok(())
    }

    fn upsert_message(&self, message: &Message) -> Result<bool> {
        Ok(self.lock()?.upsert(message))
    }

    fn upsert_messages(&self, messages: &[Message]) -> Result<usize> {
        let mut inner = self.lock()?;
        Ok(messages.iter().filter(|m| inner.upsert(m)).count())
    }

    fn get_message(&self, key: &MessageKey) -> Result<Option<Message>> {
        let inner = self.lock()?;
        Ok(inner.find(key).and_then(|slot| {
            inner
                .messages
                .get(&key.chat)
                .and_then(|map| map.get(&slot))
                .cloned()
        }))
    }

    fn list_messages(
        &self,
        chat: &str,
        before: Option<&MessageKey>,
        limit: usize,
    ) -> Result<Vec<Message>> {
        let inner = self.lock()?;
        let Some(map) = inner.messages.get(chat) else {
            return Ok(Vec::new());
        };
        let upper = match before {
            Some(key) => match inner.find(key) {
                Some(slot) => Some(slot),
                None => return Ok(Vec::new()),
            },
            None => None,
        };
        let mut out: Vec<Message> = map
            .iter()
            .rev()
            .filter(|(k, _)| upper.as_ref().is_none_or(|u| *k < u))
            .take(limit)
            .map(|(_, m)| m.clone())
            .collect();
        out.reverse();
        Ok(out)
    }

    fn set_message_status(&self, key: &MessageKey, status: MessageStatus) -> Result<()> {
        self.lock()?.with_message(key, |m| {
            let pending_to_failed =
                m.status == MessageStatus::Pending && status == MessageStatus::Failed;
            if status > m.status || pending_to_failed {
                m.status = status;
            }
        });
        Ok(())
    }

    fn set_message_content(
        &self,
        key: &MessageKey,
        content: &MessageContent,
        edited: bool,
    ) -> Result<()> {
        let mut inner = self.lock()?;
        inner.with_message(key, |m| {
            m.content = content.clone();
            m.edited = edited;
        });
        inner.refresh_preview(&key.chat);
        Ok(())
    }

    fn set_media_path(&self, key: &MessageKey, path: &Path) -> Result<()> {
        self.lock()?.with_message(key, |m| {
            if let MessageContent::Media(media) = &mut m.content {
                media.local_path = Some(path.to_owned());
            }
        });
        Ok(())
    }

    fn set_reaction(
        &self,
        key: &MessageKey,
        sender: &str,
        emoji: Option<&str>,
        ts: i64,
    ) -> Result<()> {
        self.lock()?.with_message(key, |m| {
            m.reactions.retain(|r| r.sender != sender);
            if let Some(emoji) = emoji.filter(|e| !e.is_empty()) {
                m.reactions.push(Reaction {
                    sender: sender.to_owned(),
                    emoji: emoji.to_owned(),
                    ts,
                });
            }
        });
        Ok(())
    }

    fn upsert_contact(&self, contact: &Contact) -> Result<()> {
        let mut inner = self.lock()?;
        let entry = inner
            .contacts
            .entry(contact.jid.clone())
            .or_insert_with(|| Contact {
                jid: contact.jid.clone(),
                name: None,
                push_name: None,
                avatar_path: None,
            });
        if contact.name.is_some() {
            entry.name.clone_from(&contact.name);
        }
        if contact.push_name.is_some() {
            entry.push_name.clone_from(&contact.push_name);
        }
        if contact.avatar_path.is_some() {
            entry.avatar_path.clone_from(&contact.avatar_path);
        }
        Ok(())
    }

    fn get_contact(&self, jid: &str) -> Result<Option<Contact>> {
        Ok(self.lock()?.contacts.get(jid).cloned())
    }

    fn list_contacts(&self) -> Result<Vec<Contact>> {
        Ok(self.lock()?.contacts.values().cloned().collect())
    }
}

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

fn text_message(chat: &str, id: &str, sender: &str, ts: i64, text: &str) -> Message {
    let from_me = sender == OWN_JID;
    Message {
        key: MessageKey {
            chat: chat.to_owned(),
            id: id.to_owned(),
            from_me,
        },
        sender: sender.to_owned(),
        sender_name: None,
        timestamp: ts,
        content: MessageContent::Text(text.to_owned()),
        status: if from_me {
            MessageStatus::Read
        } else {
            MessageStatus::Delivered
        },
        quoted: None,
        reactions: Vec::new(),
        edited: false,
    }
}

fn media(kind: MediaKind, mime: &str, caption: Option<&str>, file: Option<&str>) -> MessageContent {
    MessageContent::Media(Media {
        kind,
        mime: mime.to_owned(),
        file_name: file.map(str::to_owned),
        size: Some(248_000),
        caption: caption.map(str::to_owned),
        duration_secs: matches!(kind, MediaKind::Voice).then_some(14),
        width: None,
        height: None,
        thumbnail: None,
        local_path: None,
        opaque: Vec::new(),
    })
}

const ANA: &str = "5511911111111@s.whatsapp.net";
const BRUNO: &str = "5511922222222@s.whatsapp.net";
const CARLA: &str = "5521933333333@s.whatsapp.net";
const DESCONHECIDO: &str = "5531944444444@s.whatsapp.net";
const FAMILIA: &str = "120363000000000001@g.us";
const TRABALHO: &str = "120363000000000002@g.us";

/// Preenche o armazenamento com conversas de exemplo.
pub fn seed(store: &dyn ChatStore, now: i64) -> Result<()> {
    for (jid, name, push) in [
        (ANA, Some("Ana Souza"), Some("Ana")),
        (BRUNO, Some("Bruno"), None),
        (CARLA, None, Some("Carla 🌻")),
        (DESCONHECIDO, None, None),
    ] {
        store.upsert_contact(&Contact {
            jid: jid.to_owned(),
            name: name.map(str::to_owned),
            push_name: push.map(str::to_owned),
            avatar_path: None,
        })?;
    }
    store.patch_chat(
        FAMILIA,
        &ChatPatch {
            name: Some("Família Conceição 🏡".into()),
            pinned: Some(true),
            ..ChatPatch::default()
        },
    )?;
    store.patch_chat(
        TRABALHO,
        &ChatPatch {
            name: Some("Equipe ferrozap".into()),
            ..ChatPatch::default()
        },
    )?;

    let day = 86_400;
    let mut messages = Vec::new();

    // Conversa com Ana: citação, reação, edição, mídia.
    let mut m = text_message(ANA, "a1", ANA, now - day - 3_600, "Oi! Você vem no sábado?");
    m.reactions.push(Reaction {
        sender: OWN_JID.into(),
        emoji: "❤️".into(),
        ts: now - day,
    });
    messages.push(m);
    let mut m = text_message(
        ANA,
        "a2",
        OWN_JID,
        now - day - 3_000,
        "Vou sim! Levo o bolo 🎂",
    );
    m.quoted = Some(Quoted {
        id: "a1".into(),
        sender: ANA.into(),
        preview: "Oi! Você vem no sábado?".into(),
        chat: None,
    });
    m.edited = true;
    messages.push(m);
    let mut m = text_message(ANA, "a3", ANA, now - 1_800, "");
    m.content = media(MediaKind::Image, "image/jpeg", Some("olha o lugar"), None);
    messages.push(m);
    messages.push(text_message(
        ANA,
        "a4",
        ANA,
        now - 600,
        "Fica a duas quadras do metrô, bem fácil de chegar. Se precisar de carona me avisa que o Bruno passa aí 😉",
    ));

    // Grupo da família: vários remetentes coloridos.
    let mut m = text_message(FAMILIA, "f1", BRUNO, now - 7_200, "Bom dia, família! ☀️");
    m.sender_name = Some("Bruno".into());
    m.reactions = vec![
        Reaction {
            sender: ANA.into(),
            emoji: "👍".into(),
            ts: now - 7_000,
        },
        Reaction {
            sender: CARLA.into(),
            emoji: "👍".into(),
            ts: now - 6_900,
        },
    ];
    messages.push(m);
    let mut m = text_message(FAMILIA, "f2", CARLA, now - 5_000, "");
    m.content = media(MediaKind::Voice, "audio/ogg", None, None);
    messages.push(m);
    let mut m = text_message(
        FAMILIA,
        "f3",
        DESCONHECIDO,
        now - 4_000,
        "Quem leva o refri?",
    );
    m.sender_name = Some("Tio Zé".into());
    messages.push(m);
    let mut m = text_message(FAMILIA, "f4", OWN_JID, now - 3_500, "Eu levo!");
    m.quoted = Some(Quoted {
        id: "f3".into(),
        sender: DESCONHECIDO.into(),
        preview: "Quem leva o refri?".into(),
        chat: None,
    });
    messages.push(m);
    let mut m = text_message(FAMILIA, "f5", ANA, now - 120, "");
    m.content = MessageContent::System("Ana mudou o assunto para \"Família Conceição 🏡\"".into());
    messages.push(m);

    // Trabalho: documento e mensagem apagada.
    let mut m = text_message(TRABALHO, "t1", BRUNO, now - 3 * day, "");
    m.content = media(
        MediaKind::Document,
        "application/pdf",
        None,
        Some("relatorio-q3.pdf"),
    );
    messages.push(m);
    let mut m = text_message(TRABALHO, "t2", CARLA, now - 3 * day + 60, "");
    m.content = MessageContent::Revoked;
    messages.push(m);
    messages.push(text_message(
        TRABALHO,
        "t3",
        OWN_JID,
        now - 2 * day,
        "Revisei o PR, só faltam os testes.",
    ));

    messages.push(text_message(
        BRUNO,
        "b1",
        BRUNO,
        now - 10 * day,
        "Valeu pela ajuda!",
    ));
    messages.push(text_message(
        CARLA,
        "c1",
        CARLA,
        now - 300,
        "Você viu o jogo ontem?",
    ));
    let mut m = text_message(DESCONHECIDO, "d1", DESCONHECIDO, now - 40 * day, "");
    m.content = MessageContent::Location {
        latitude: -23.55,
        longitude: -46.63,
        name: Some("Praça da Sé".into()),
    };
    messages.push(m);

    // Histórico longo para testar PgUp.
    for i in 0..120 {
        messages.push(text_message(
            BRUNO,
            &format!("h{i:03}"),
            if i % 3 == 0 { OWN_JID } else { BRUNO },
            now - 30 * day + i * 600,
            &format!("mensagem antiga nº {i}"),
        ));
    }

    store.upsert_messages(&messages)?;
    store.add_unread(ANA, 2)?;
    store.add_unread(CARLA, 1)?;
    store.add_unread(FAMILIA, 12)?;
    Ok(())
}

enum Job {
    Command(Command),
    Status(MessageKey, MessageStatus),
    Echo { chat: String, text: String },
    Connect(ConnectionState),
}

/// Sobe o backend de demonstração e retorna o armazenamento usado.
/// Com `pairing`, começa pela tela de pareamento antes de "conectar".
pub fn spawn(sink: EventSink, pairing: bool) -> Result<(Arc<dyn ChatStore>, CommandSender)> {
    let store = Arc::new(MemoryStore::default());
    seed(store.as_ref(), now_secs())?;
    let (commands, mut receiver): (CommandSender, CommandReceiver) = CommandSender::channel();
    let (jobs_tx, jobs_rx) = mpsc::channel::<(Instant, Job)>();

    let forward = jobs_tx.clone();
    thread::Builder::new()
        .name("demo-commands".into())
        .spawn(move || {
            while let Some(command) = receiver.blocking_recv() {
                if forward
                    .send((Instant::now(), Job::Command(command)))
                    .is_err()
                {
                    break;
                }
            }
        })?;

    let start = Instant::now();
    let script = if pairing {
        vec![
            (0, ConnectionState::Starting),
            (
                300,
                ConnectionState::WaitingForQr {
                    code:
                        "2@ferrozap-demo,QmFzZTY0RmFrZVB1YmxpY0tleQ==,U2Vjb25kRmFrZUtleQ==,ZGV2aWNl"
                            .into(),
                    expires_in_secs: 60,
                },
            ),
        ]
    } else {
        vec![
            (0, ConnectionState::Starting),
            (200, ConnectionState::Connecting),
            (600, ConnectionState::Syncing),
            (1_200, ConnectionState::Online),
        ]
    };
    for (ms, state) in script {
        jobs_tx.send((start + Duration::from_millis(ms), Job::Connect(state)))?;
    }

    let backend_store: Arc<dyn ChatStore> = store.clone();
    thread::Builder::new()
        .name("demo-backend".into())
        .spawn(move || run(backend_store, sink, jobs_tx, jobs_rx))?;
    Ok((store, commands))
}

fn run(
    store: Arc<dyn ChatStore>,
    sink: EventSink,
    jobs_tx: mpsc::Sender<(Instant, Job)>,
    jobs_rx: mpsc::Receiver<(Instant, Job)>,
) {
    let mut queue: Vec<(Instant, Job)> = Vec::new();
    let mut seq = 0u64;
    loop {
        let timeout = queue
            .iter()
            .map(|(at, _)| at.saturating_duration_since(Instant::now()))
            .min()
            .unwrap_or(Duration::from_secs(3600));
        match jobs_rx.recv_timeout(timeout) {
            Ok(job) => queue.push(job),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        let now = Instant::now();
        let (due, rest): (Vec<_>, Vec<_>) = queue.drain(..).partition(|(at, _)| *at <= now);
        queue = rest;
        for (_, job) in due {
            let schedule = |ms: u64, job: Job| {
                let _ = jobs_tx.send((Instant::now() + Duration::from_millis(ms), job));
            };
            match job {
                Job::Connect(state) => sink(Event::Connection(state)),
                Job::Status(key, status) => {
                    if let Err(err) = store.set_message_status(&key, status) {
                        log::warn!("demo: status: {err:#}");
                    }
                    sink(Event::MessagesChanged {
                        chat: key.chat.clone(),
                    });
                }
                Job::Echo { chat, text } => {
                    seq += 1;
                    let mut m = text_message(
                        &chat,
                        &format!("echo{seq}"),
                        &chat_sender(&chat),
                        now_secs(),
                        &format!("Eco: {text}"),
                    );
                    m.status = MessageStatus::Delivered;
                    let _ = store.upsert_message(&m);
                    let _ = store.add_unread(&chat, 1);
                    sink(Event::Activity {
                        chat: chat.clone(),
                        participant: m.sender.clone(),
                        activity: ChatActivity::Idle,
                    });
                    sink(Event::MessagesChanged { chat });
                    sink(Event::ChatsChanged);
                }
                Job::Command(command) => {
                    if matches!(command, Command::Shutdown) {
                        return;
                    }
                    seq += 1;
                    handle(store.as_ref(), &sink, command, seq, schedule);
                }
            }
        }
    }
}

fn chat_sender(chat: &str) -> String {
    if ChatKind::from_jid(chat) == ChatKind::Group {
        ANA.to_owned()
    } else {
        chat.to_owned()
    }
}

fn handle(
    store: &dyn ChatStore,
    sink: &EventSink,
    command: Command,
    seq: u64,
    schedule: impl Fn(u64, Job),
) {
    let changed = |chat: &str| {
        sink(Event::MessagesChanged {
            chat: chat.to_owned(),
        });
        sink(Event::ChatsChanged);
    };
    let result: Result<()> = (|| {
        match command {
            Command::SendText { chat, text, quoted } => {
                let mut m = text_message(&chat, &format!("out{seq}"), OWN_JID, now_secs(), &text);
                m.status = MessageStatus::Pending;
                if let Some(q) = quoted
                    && let Some(original) = store.get_message(&q)?
                {
                    m.quoted = Some(Quoted {
                        id: q.id,
                        sender: original.sender,
                        preview: original.content.preview(),
                        chat: None,
                    });
                }
                store.upsert_message(&m)?;
                changed(&chat);
                schedule(400, Job::Status(m.key.clone(), MessageStatus::Sent));
                schedule(1_000, Job::Status(m.key.clone(), MessageStatus::Delivered));
                schedule(2_000, Job::Status(m.key.clone(), MessageStatus::Read));
                sink(Event::Activity {
                    chat: chat.clone(),
                    participant: chat_sender(&chat),
                    activity: ChatActivity::Typing,
                });
                schedule(3_500, Job::Echo { chat, text });
            }
            Command::MarkRead { chat } => {
                store.patch_chat(
                    &chat,
                    &ChatPatch {
                        unread: Some(0),
                        ..ChatPatch::default()
                    },
                )?;
                sink(Event::ChatsChanged);
            }
            Command::React { key, emoji } => {
                let emoji = Some(emoji.as_str()).filter(|e| !e.is_empty());
                store.set_reaction(&key, OWN_JID, emoji, now_secs())?;
                changed(&key.chat);
            }
            Command::Revoke { key } => {
                store.set_message_content(&key, &MessageContent::Revoked, false)?;
                changed(&key.chat);
            }
            Command::Edit { key, text } => {
                store.set_message_content(&key, &MessageContent::Text(text), true)?;
                changed(&key.chat);
            }
            Command::DownloadMedia { .. } | Command::SendMedia { .. } => {
                sink(Event::Error {
                    context: "mídia".into(),
                    message: "indisponível no modo demonstração".into(),
                });
            }
            Command::RequestPairingCode { phone } => {
                log::info!("demo: código de pareamento para {phone}");
                sink(Event::Connection(ConnectionState::PairingCode {
                    code: "FZAP-2026".into(),
                    expires_in_secs: 60,
                }));
                schedule(4_000, Job::Connect(ConnectionState::Connecting));
                schedule(5_000, Job::Connect(ConnectionState::Syncing));
                schedule(6_000, Job::Connect(ConnectionState::Online));
            }
            Command::Logout => sink(Event::Connection(ConnectionState::LoggedOut)),
            Command::Reconnect => sink(Event::Connection(ConnectionState::Online)),
            Command::SetTyping { .. }
            | Command::SubscribePresence { .. }
            | Command::FetchAvatar { .. }
            | Command::Shutdown => {}
            // Ações de conversa, perfil e privacidade: a TUI não as usa.
            other => {
                other.reject("indisponível no modo demonstração do terminal");
            }
        }
        Ok(())
    })();
    if let Err(err) = result {
        sink(Event::Error {
            context: "demonstração".into(),
            message: format!("{err:#}"),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(chat: &str, id: &str) -> MessageKey {
        MessageKey {
            chat: chat.into(),
            id: id.into(),
            from_me: false,
        }
    }

    #[test]
    fn store_orders_and_pages() -> Result<()> {
        let store = MemoryStore::default();
        seed(&store, 1_800_000_000)?;
        let chats = store.list_chats()?;
        assert_eq!(chats[0].jid, FAMILIA, "fixado vem primeiro");
        let latest = store.list_messages(BRUNO, None, 10)?;
        assert_eq!(latest.len(), 10);
        let older = store.list_messages(BRUNO, Some(&latest[0].key), 10)?;
        assert_eq!(older.len(), 10);
        assert!(older[9].timestamp < latest[0].timestamp);
        Ok(())
    }

    #[test]
    fn status_never_regresses() -> Result<()> {
        let store = MemoryStore::default();
        let mut m = text_message(ANA, "x", OWN_JID, 10, "oi");
        m.status = MessageStatus::Pending;
        store.upsert_message(&m)?;
        store.set_message_status(&m.key, MessageStatus::Read)?;
        store.set_message_status(&m.key, MessageStatus::Delivered)?;
        let got = store.get_message(&m.key)?.map(|m| m.status);
        assert_eq!(got, Some(MessageStatus::Read));
        Ok(())
    }

    #[test]
    fn reactions_survive_upsert() -> Result<()> {
        let store = MemoryStore::default();
        let m = text_message(ANA, "r", ANA, 10, "oi");
        store.upsert_message(&m)?;
        store.set_reaction(&key(ANA, "r"), OWN_JID, Some("👍"), 11)?;
        assert!(!store.upsert_message(&m)?);
        let got = store.get_message(&m.key)?.map(|m| m.reactions.len());
        assert_eq!(got, Some(1));
        Ok(())
    }
}
