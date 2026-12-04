//! Peças falsas para os testes: armazenamento em memória e backend roteirizado.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use anyhow::{Result, bail};
use chrono::FixedOffset;
use ferrozap_core::{
    Chat, ChatKind, ChatPatch, ChatStore, Command, CommandSender, ConnectionState, Contact, Event,
    EventSink, Message, MessageContent, MessageKey, MessageStatus,
};

use crate::Backend;
use crate::render::Zone;

pub fn brt() -> Zone {
    Zone::Fixed(FixedOffset::west_opt(3 * 3600).unwrap())
}

#[derive(Default)]
struct State {
    chats: HashMap<String, Chat>,
    /// Em ordem de inserção; a ordenação por horário é feita na leitura.
    messages: Vec<Message>,
    contacts: HashMap<String, Contact>,
}

#[derive(Default)]
pub struct MemStore {
    state: Mutex<State>,
}

impl MemStore {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn add_chat(&self, jid: &str, name: Option<&str>) {
        self.patch_chat(
            jid,
            &ChatPatch {
                name: name.map(str::to_owned),
                ..Default::default()
            },
        )
        .unwrap();
    }
}

fn new_chat(jid: &str) -> Chat {
    Chat {
        jid: jid.to_owned(),
        kind: ChatKind::from_jid(jid),
        name: None,
        last_ts: 0,
        last_preview: None,
        unread: 0,
        archived: false,
        pinned: false,
        muted_until: None,
    }
}

impl ChatStore for MemStore {
    fn patch_chat(&self, jid: &str, patch: &ChatPatch) -> Result<()> {
        let mut state = self.lock();
        let chat = state
            .chats
            .entry(jid.to_owned())
            .or_insert_with(|| new_chat(jid));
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
        Ok(self.lock().chats.get(jid).cloned())
    }

    fn list_chats(&self) -> Result<Vec<Chat>> {
        let mut chats: Vec<Chat> = self.lock().chats.values().cloned().collect();
        chats.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then(b.last_ts.cmp(&a.last_ts))
                .then(a.jid.cmp(&b.jid))
        });
        Ok(chats)
    }

    fn add_unread(&self, jid: &str, count: u32) -> Result<()> {
        let mut state = self.lock();
        let chat = state
            .chats
            .entry(jid.to_owned())
            .or_insert_with(|| new_chat(jid));
        chat.unread += count;
        Ok(())
    }

    fn delete_chat(&self, jid: &str) -> Result<()> {
        let mut state = self.lock();
        state.chats.remove(jid);
        state.messages.retain(|m| m.key.chat != jid);
        Ok(())
    }

    fn upsert_message(&self, message: &Message) -> Result<bool> {
        let mut state = self.lock();
        let chat = state
            .chats
            .entry(message.key.chat.clone())
            .or_insert_with(|| new_chat(&message.key.chat));
        if message.timestamp >= chat.last_ts {
            chat.last_ts = message.timestamp;
            chat.last_preview = Some(message.content.preview());
        }
        if let Some(old) = state.messages.iter_mut().find(|m| m.key == message.key) {
            let mut new = message.clone();
            new.reactions = std::mem::take(&mut old.reactions);
            if let (MessageContent::Media(old_media), MessageContent::Media(new_media)) =
                (&old.content, &mut new.content)
                && new_media.local_path.is_none()
            {
                new_media.local_path = old_media.local_path.clone();
            }
            *old = new;
            Ok(false)
        } else {
            state.messages.push(message.clone());
            Ok(true)
        }
    }

    fn upsert_messages(&self, messages: &[Message]) -> Result<usize> {
        let mut new = 0;
        for message in messages {
            new += usize::from(self.upsert_message(message)?);
        }
        Ok(new)
    }

    fn get_message(&self, key: &MessageKey) -> Result<Option<Message>> {
        Ok(self.lock().messages.iter().find(|m| m.key == *key).cloned())
    }

    fn list_messages(
        &self,
        chat: &str,
        before: Option<&MessageKey>,
        limit: usize,
    ) -> Result<Vec<Message>> {
        let state = self.lock();
        let mut all: Vec<(usize, &Message)> = state
            .messages
            .iter()
            .enumerate()
            .filter(|(_, m)| m.key.chat == chat)
            .collect();
        all.sort_by_key(|(i, m)| (m.timestamp, *i));
        let end = match before {
            Some(key) => match all.iter().position(|(_, m)| m.key == *key) {
                Some(pos) => pos,
                None => bail!("mensagem de referência não existe"),
            },
            None => all.len(),
        };
        let start = end.saturating_sub(limit);
        Ok(all[start..end].iter().map(|(_, m)| (*m).clone()).collect())
    }

    fn set_message_status(&self, key: &MessageKey, status: MessageStatus) -> Result<()> {
        let mut state = self.lock();
        if let Some(m) = state.messages.iter_mut().find(|m| m.key == *key) {
            let pending_to_failed =
                m.status == MessageStatus::Pending && status == MessageStatus::Failed;
            if status > m.status || pending_to_failed {
                m.status = status;
            }
        }
        Ok(())
    }

    fn set_message_content(
        &self,
        key: &MessageKey,
        content: &MessageContent,
        edited: bool,
    ) -> Result<()> {
        let mut state = self.lock();
        if let Some(m) = state.messages.iter_mut().find(|m| m.key == *key) {
            m.content = content.clone();
            m.edited = edited;
        }
        Ok(())
    }

    fn set_media_path(&self, key: &MessageKey, path: &Path) -> Result<()> {
        let mut state = self.lock();
        if let Some(m) = state.messages.iter_mut().find(|m| m.key == *key)
            && let MessageContent::Media(media) = &mut m.content
        {
            media.local_path = Some(path.to_owned());
        }
        Ok(())
    }

    fn set_reaction(
        &self,
        key: &MessageKey,
        sender: &str,
        emoji: Option<&str>,
        ts: i64,
    ) -> Result<()> {
        let mut state = self.lock();
        if let Some(m) = state.messages.iter_mut().find(|m| m.key == *key) {
            m.reactions.retain(|r| r.sender != sender);
            if let Some(emoji) = emoji {
                m.reactions.push(ferrozap_core::Reaction {
                    sender: sender.to_owned(),
                    emoji: emoji.to_owned(),
                    ts,
                });
            }
        }
        Ok(())
    }

    fn upsert_contact(&self, contact: &Contact) -> Result<()> {
        let mut state = self.lock();
        let entry = state
            .contacts
            .entry(contact.jid.clone())
            .or_insert_with(|| Contact {
                jid: contact.jid.clone(),
                name: None,
                push_name: None,
                avatar_path: None,
            });
        if contact.name.is_some() {
            entry.name = contact.name.clone();
        }
        if contact.push_name.is_some() {
            entry.push_name = contact.push_name.clone();
        }
        if contact.avatar_path.is_some() {
            entry.avatar_path = contact.avatar_path.clone();
        }
        Ok(())
    }

    fn get_contact(&self, jid: &str) -> Result<Option<Contact>> {
        Ok(self.lock().contacts.get(jid).cloned())
    }

    fn list_contacts(&self) -> Result<Vec<Contact>> {
        let mut contacts: Vec<Contact> = self.lock().contacts.values().cloned().collect();
        contacts.sort_by(|a, b| a.jid.cmp(&b.jid));
        Ok(contacts)
    }
}

pub fn contact(jid: &str, name: Option<&str>, push_name: Option<&str>) -> Contact {
    Contact {
        jid: jid.to_owned(),
        name: name.map(str::to_owned),
        push_name: push_name.map(str::to_owned),
        avatar_path: None,
    }
}

pub fn message(chat: &str, id: &str, from_me: bool, ts: i64, content: MessageContent) -> Message {
    Message {
        key: MessageKey {
            chat: chat.to_owned(),
            id: id.to_owned(),
            from_me,
        },
        sender: if from_me {
            "5511900000000@s.whatsapp.net".to_owned()
        } else {
            chat.to_owned()
        },
        sender_name: None,
        timestamp: ts,
        content,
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

pub fn text_message(chat: &str, id: &str, from_me: bool, ts: i64, text: &str) -> Message {
    message(chat, id, from_me, ts, MessageContent::Text(text.to_owned()))
}

/// O que o backend falso tem à mão ao reagir a um comando.
pub struct World {
    pub store: Arc<dyn ChatStore>,
    pub sink: EventSink,
}

impl World {
    pub fn emit(&self, event: Event) {
        (self.sink)(event);
    }
}

type Behavior = Arc<dyn Fn(&Command, &World) + Send + Sync>;
type Startup = Arc<dyn Fn(&World) + Send + Sync>;

/// Backend que emite estados de conexão roteirizados e reage aos comandos
/// com `behavior`; termina (largando o `EventSink`) ao receber `Shutdown`.
#[derive(Clone)]
pub struct FakeBackend {
    pub store: Arc<MemStore>,
    pub states: Vec<ConnectionState>,
    behavior: Behavior,
    startup: Startup,
    /// Encerra logo depois de `startup`, como um backend que caiu.
    exit_after_startup: bool,
    pub received: Arc<Mutex<Vec<Command>>>,
    pub connects: Arc<Mutex<usize>>,
}

impl FakeBackend {
    pub fn new(store: Arc<MemStore>) -> Self {
        Self {
            store,
            states: vec![ConnectionState::Connecting, ConnectionState::Online],
            behavior: Arc::new(|_, _| {}),
            startup: Arc::new(|_| {}),
            exit_after_startup: false,
            received: Arc::default(),
            connects: Arc::default(),
        }
    }

    pub fn with_states(mut self, states: Vec<ConnectionState>) -> Self {
        self.states = states;
        self
    }

    pub fn on_command(mut self, f: impl Fn(&Command, &World) + Send + Sync + 'static) -> Self {
        self.behavior = Arc::new(f);
        self
    }

    pub fn on_startup(mut self, f: impl Fn(&World) + Send + Sync + 'static) -> Self {
        self.startup = Arc::new(f);
        self
    }

    pub fn exit_after_startup(mut self) -> Self {
        self.exit_after_startup = true;
        self
    }

    pub fn received(&self) -> Vec<Command> {
        self.received.lock().unwrap().clone()
    }

    pub fn connect_count(&self) -> usize {
        *self.connects.lock().unwrap()
    }
}

impl Backend for FakeBackend {
    fn data_dir(&self) -> &Path {
        Path::new("dados-de-teste")
    }

    fn open_store(&self, _create: bool) -> Result<Arc<dyn ChatStore>> {
        Ok(self.store.clone())
    }

    fn connect(&self, store: Arc<dyn ChatStore>, sink: EventSink) -> Result<CommandSender> {
        *self.connects.lock().unwrap() += 1;
        let (tx, mut rx) = CommandSender::channel();
        let me = self.clone();
        thread::spawn(move || {
            let world = World { store, sink };
            for state in &me.states {
                world.emit(Event::Connection(state.clone()));
            }
            (me.startup)(&world);
            if me.exit_after_startup {
                return;
            }
            while let Some(command) = rx.blocking_recv() {
                me.received.lock().unwrap().push(command.clone());
                if matches!(command, Command::Shutdown) {
                    break;
                }
                (me.behavior)(&command, &world);
            }
        });
        Ok(tx)
    }
}

#[allow(dead_code)]
pub fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("ferrozap-cli-test-{}-{name}", std::process::id()))
}
