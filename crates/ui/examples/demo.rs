//! Abre a interface com o backend de demonstração e um store em memória.
//!
//! `cargo run -p emberzap-ui --example demo [-- --light]`

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::{Result, anyhow};
use emberzap_core::{
    Chat, ChatKind, ChatPatch, ChatStore, Contact, Message, MessageContent, MessageKey,
    MessageStatus, Notification,
};
use emberzap_ui::{UiOptions, demo};

#[derive(Default)]
struct Data {
    chats: HashMap<String, Chat>,
    /// Por chat, em ordem cronológica.
    messages: HashMap<String, Vec<Message>>,
    contacts: HashMap<String, Contact>,
}

#[derive(Default)]
struct MemoryStore(Mutex<Data>);

impl MemoryStore {
    fn data(&self) -> Result<MutexGuard<'_, Data>> {
        self.0.lock().map_err(|_| anyhow!("store envenenado"))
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

fn upsert_locked(data: &mut Data, message: &Message) -> bool {
    let chat_jid = message.key.chat.clone();
    let list = data.messages.entry(chat_jid.clone()).or_default();
    let is_new = match list.iter_mut().find(|m| m.key == message.key) {
        Some(existing) => {
            let reactions = std::mem::take(&mut existing.reactions);
            let local_path = match &existing.content {
                MessageContent::Media(media) => media.local_path.clone(),
                _ => None,
            };
            *existing = message.clone();
            if !reactions.is_empty() {
                existing.reactions = reactions;
            }
            if let (MessageContent::Media(media), Some(path)) = (&mut existing.content, local_path)
            {
                media.local_path.get_or_insert(path);
            }
            false
        }
        None => {
            list.push(message.clone());
            list.sort_by_key(|m| m.timestamp);
            true
        }
    };
    let chat = data
        .chats
        .entry(chat_jid.clone())
        .or_insert_with(|| new_chat(&chat_jid));
    if message.timestamp >= chat.last_ts {
        chat.last_ts = message.timestamp;
        chat.last_preview = Some(message.content.preview());
    }
    is_new
}

fn refresh_preview(data: &mut Data, chat: &str) {
    let last = data
        .messages
        .get(chat)
        .and_then(|list| list.last())
        .map(|m| m.content.preview());
    if let (Some(chat), Some(preview)) = (data.chats.get_mut(chat), last) {
        chat.last_preview = Some(preview);
    }
}

impl ChatStore for MemoryStore {
    fn patch_chat(&self, jid: &str, patch: &ChatPatch) -> Result<()> {
        let mut data = self.data()?;
        let chat = data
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
        Ok(self.data()?.chats.get(jid).cloned())
    }

    fn list_chats(&self) -> Result<Vec<Chat>> {
        let mut chats: Vec<Chat> = self.data()?.chats.values().cloned().collect();
        chats.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.last_ts.cmp(&a.last_ts)));
        Ok(chats)
    }

    fn add_unread(&self, jid: &str, count: u32) -> Result<()> {
        let mut data = self.data()?;
        let chat = data
            .chats
            .entry(jid.to_owned())
            .or_insert_with(|| new_chat(jid));
        chat.unread = chat.unread.saturating_add(count);
        Ok(())
    }

    fn delete_chat(&self, jid: &str) -> Result<()> {
        let mut data = self.data()?;
        data.chats.remove(jid);
        data.messages.remove(jid);
        Ok(())
    }

    fn upsert_message(&self, message: &Message) -> Result<bool> {
        Ok(upsert_locked(&mut *self.data()?, message))
    }

    fn upsert_messages(&self, messages: &[Message]) -> Result<usize> {
        let mut data = self.data()?;
        Ok(messages
            .iter()
            .filter(|m| upsert_locked(&mut data, m))
            .count())
    }

    fn get_message(&self, key: &MessageKey) -> Result<Option<Message>> {
        Ok(self
            .data()?
            .messages
            .get(&key.chat)
            .and_then(|list| list.iter().find(|m| m.key == *key))
            .cloned())
    }

    fn list_messages(
        &self,
        chat: &str,
        before: Option<&MessageKey>,
        limit: usize,
    ) -> Result<Vec<Message>> {
        let data = self.data()?;
        let Some(list) = data.messages.get(chat) else {
            return Ok(Vec::new());
        };
        let end = match before {
            Some(key) => list
                .iter()
                .position(|m| m.key == *key)
                .unwrap_or(list.len()),
            None => list.len(),
        };
        let start = end.saturating_sub(limit);
        Ok(list[start..end].to_vec())
    }

    fn set_message_status(&self, key: &MessageKey, status: MessageStatus) -> Result<()> {
        let mut data = self.data()?;
        if let Some(message) = data
            .messages
            .get_mut(&key.chat)
            .and_then(|list| list.iter_mut().find(|m| m.key == *key))
        {
            let allowed = status > message.status
                || (message.status == MessageStatus::Pending && status == MessageStatus::Failed);
            if allowed {
                message.status = status;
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
        let mut data = self.data()?;
        if let Some(message) = data
            .messages
            .get_mut(&key.chat)
            .and_then(|list| list.iter_mut().find(|m| m.key == *key))
        {
            message.content = content.clone();
            message.edited |= edited;
        }
        refresh_preview(&mut data, &key.chat);
        Ok(())
    }

    fn set_media_path(&self, key: &MessageKey, path: &Path) -> Result<()> {
        let mut data = self.data()?;
        if let Some(message) = data
            .messages
            .get_mut(&key.chat)
            .and_then(|list| list.iter_mut().find(|m| m.key == *key))
            && let MessageContent::Media(media) = &mut message.content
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
        let mut data = self.data()?;
        if let Some(message) = data
            .messages
            .get_mut(&key.chat)
            .and_then(|list| list.iter_mut().find(|m| m.key == *key))
        {
            message.reactions.retain(|r| r.sender != sender);
            if let Some(emoji) = emoji {
                message.reactions.push(emberzap_core::Reaction {
                    sender: sender.to_owned(),
                    emoji: emoji.to_owned(),
                    ts,
                });
            }
        }
        Ok(())
    }

    fn upsert_contact(&self, contact: &Contact) -> Result<()> {
        let mut data = self.data()?;
        let entry = data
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
        Ok(self.data()?.contacts.get(jid).cloned())
    }

    fn list_contacts(&self) -> Result<Vec<Contact>> {
        Ok(self.data()?.contacts.values().cloned().collect())
    }
}

fn main() -> Result<()> {
    let dark = !std::env::args().any(|arg| arg == "--light");
    let store: Arc<dyn ChatStore> = Arc::new(MemoryStore::default());
    let backend_store = Arc::clone(&store);
    let options = UiOptions {
        title: "emberzap (demonstração)".into(),
        dark,
        notify: Some(Arc::new(|n: Notification| {
            println!("[notificação] {} — {}", n.title, n.body);
        })),
    };
    emberzap_ui::run(
        options,
        store,
        Box::new(move |sink| Ok(demo::spawn(backend_store, sink))),
    )
}
