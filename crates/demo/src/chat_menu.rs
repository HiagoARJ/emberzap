//! Menu da conversa na demonstração: denunciar, encaminhar, estrela, listas e o download
//! das mídias de uma exportação, com as mesmas regras do backend real e sem servidor.

use anyhow::{Result, anyhow, bail};
use emberzap_core::chat_menu::{
    LIST_COLORS, LIST_TYPE_CUSTOM, MAX_LIST_NAME, list_color_index, next_forward_score,
    next_list_id,
};
use emberzap_core::{
    ChatKind, ChatList, ChatListRecord, ChatMenuCommand, Event, FetchReport, MediaKind, Message,
    MessageContent, MessageKey, Reply,
};

use super::{Demo, contact_jid, group_jid};

fn answer<T>(reply: &Reply<T>, result: Result<T>) {
    reply.send(result.map_err(|e| format!("{e:#}")));
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        bail!("o nome da lista não pode ficar vazio");
    }
    if name.chars().count() > MAX_LIST_NAME {
        bail!("o nome da lista pode ter até {MAX_LIST_NAME} caracteres");
    }
    Ok(name.to_owned())
}

impl Demo {
    pub(super) fn chat_menu_command(&mut self, command: ChatMenuCommand) {
        match command {
            ChatMenuCommand::Report { chat, block, reply } => {
                let result = self.report_chat(&chat, block);
                answer(&reply, result);
            }
            ChatMenuCommand::Forward { keys, to, reply } => {
                let result = self.forward(&keys, &to);
                answer(&reply, result);
            }
            ChatMenuCommand::Star {
                keys,
                starred,
                reply,
            } => {
                let result = self.star(&keys, starred);
                answer(&reply, result);
            }
            ChatMenuCommand::CreateList { name, color, reply } => {
                let result = self.create_list(&name, color.as_deref());
                answer(&reply, result);
            }
            ChatMenuCommand::RenameList { id, name, reply } => {
                let result = self.edit_list(&id, |record| {
                    record.name = clean_name(&name)?;
                    Ok(())
                });
                answer(&reply, result);
            }
            ChatMenuCommand::DeleteList { id, reply } => {
                let result = self.edit_list(&id, |record| {
                    record.deleted = true;
                    Ok(())
                });
                answer(&reply, result);
            }
            ChatMenuCommand::SetChatInList {
                chat,
                list_id,
                in_list,
                reply,
            } => {
                let result = self.known_list(&list_id).and_then(|_| {
                    self.store.set_chat_in_list(&list_id, &chat, in_list)?;
                    self.emit(Event::ChatsChanged);
                    Ok(())
                });
                answer(&reply, result);
            }
            ChatMenuCommand::FetchMedia { keys, reply } => {
                let report = self.fetch_media(&keys);
                reply.send(Ok(report));
            }
            ChatMenuCommand::GroupMembers { chat, reply } => {
                let groups: Vec<String> = match chat {
                    Some(chat) => vec![chat],
                    None => self
                        .store
                        .list_chats()
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|c| c.kind == ChatKind::Group)
                        .map(|c| c.jid)
                        .collect(),
                };
                let members = groups
                    .into_iter()
                    .map(|g| {
                        let m = self.group_members_of(&g);
                        (g, m)
                    })
                    .collect();
                reply.send(Ok(members));
            }
        }
    }

    fn report_chat(&mut self, chat: &str, block: bool) -> Result<()> {
        let kind = ChatKind::from_jid(chat);
        if !matches!(kind, ChatKind::Direct | ChatKind::Group) {
            bail!("só é possível denunciar conversas e grupos");
        }
        let has_received = self
            .store
            .list_messages(chat, None, 50)?
            .iter()
            .any(|m| !m.key.from_me && !matches!(m.content, MessageContent::System(_)));
        if !has_received {
            bail!("não há mensagem recebida nesta conversa para enviar com a denúncia");
        }
        log::info!("demo: denúncia simulada");
        if block {
            if kind == ChatKind::Group {
                let notice = Message {
                    key: MessageKey {
                        chat: chat.to_owned(),
                        id: self.next_id(),
                        from_me: true,
                    },
                    sender: super::ME.to_owned(),
                    sender_name: None,
                    timestamp: super::now(),
                    content: MessageContent::System("Você saiu".into()),
                    status: emberzap_core::MessageStatus::Read,
                    quoted: None,
                    reactions: Vec::new(),
                    edited: false,
                };
                self.store.upsert_message(&notice)?;
                self.emit(Event::MessagesChanged {
                    chat: chat.to_owned(),
                });
                self.emit(Event::ChatsChanged);
            } else if !self.account.blocked.iter().any(|j| j == chat) {
                self.account.blocked.push(chat.to_owned());
            }
        }
        Ok(())
    }

    fn forward(&mut self, keys: &[MessageKey], to: &[String]) -> Result<()> {
        let mut originals = Vec::new();
        for key in keys {
            let message = self
                .store
                .get_message(key)?
                .ok_or_else(|| anyhow!("uma das mensagens não está mais neste computador"))?;
            if matches!(
                message.content,
                MessageContent::Revoked
                    | MessageContent::System(_)
                    | MessageContent::Unsupported(_)
            ) {
                bail!("essa mensagem não pode ser encaminhada");
            }
            let previous = self
                .store
                .message_marks(&key.chat)?
                .into_iter()
                .find(|(k, _)| k == key)
                .and_then(|(_, m)| m.forward_score);
            originals.push((message, previous));
        }
        originals.sort_by(|(a, _), (b, _)| (a.timestamp, &a.key.id).cmp(&(b.timestamp, &b.key.id)));
        for target in to {
            for (message, previous) in &originals {
                let key = MessageKey {
                    chat: target.clone(),
                    id: self.next_id(),
                    from_me: true,
                };
                self.store
                    .set_message_forwarded(&key, Some(next_forward_score(*previous)))?;
                let sent = self.send_own_with_key(key, message.content.clone());
                self.simulate_delivery(&sent, None);
            }
        }
        Ok(())
    }

    /// Como `send_own`, com a chave já escolhida (a marca de encaminhada vem antes).
    fn send_own_with_key(&mut self, key: MessageKey, content: MessageContent) -> MessageKey {
        let message = Message {
            key: key.clone(),
            sender: super::ME.to_owned(),
            sender_name: None,
            timestamp: super::now(),
            content,
            status: emberzap_core::MessageStatus::Pending,
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        };
        if let Err(err) = self.store.upsert_message(&message) {
            self.report(Err(err));
        }
        self.emit(Event::MessagesChanged {
            chat: key.chat.clone(),
        });
        self.emit(Event::ChatsChanged);
        key
    }

    fn star(&mut self, keys: &[MessageKey], starred: bool) -> Result<()> {
        let mut chats = std::collections::BTreeSet::new();
        for key in keys {
            if self.store.get_message(key)?.is_none() {
                bail!("a mensagem não está mais neste computador");
            }
            self.store.set_message_starred(key, starred)?;
            chats.insert(key.chat.clone());
        }
        for chat in chats {
            self.emit(Event::MessagesChanged { chat });
        }
        Ok(())
    }

    fn known_list(&self, id: &str) -> Result<ChatListRecord> {
        self.store
            .list_chat_lists()?
            .into_iter()
            .find(|l| l.id == id && !l.deleted)
            .ok_or_else(|| anyhow!("a lista não existe mais"))
    }

    fn create_list(&mut self, name: &str, color: Option<&str>) -> Result<ChatList> {
        let name = clean_name(name)?;
        let all = self.store.list_chat_lists()?;
        if all
            .iter()
            .any(|l| l.is_user_list() && l.name.eq_ignore_ascii_case(&name))
        {
            bail!("já existe uma lista com esse nome");
        }
        let color = match color {
            Some(hex) => list_color_index(hex).ok_or_else(|| anyhow!("cor inválida: {hex}"))?,
            None => i32::try_from(all.len() % LIST_COLORS.len()).unwrap_or(0),
        };
        let record = ChatListRecord {
            id: next_list_id(all.iter().map(|l| l.id.as_str())),
            name,
            color: Some(color),
            list_type: LIST_TYPE_CUSTOM,
            deleted: false,
        };
        self.store.upsert_chat_list(&record)?;
        self.emit(Event::ChatsChanged);
        Ok(ChatList::from_record(&record, 0))
    }

    fn edit_list(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut ChatListRecord) -> Result<()>,
    ) -> Result<()> {
        let mut record = self.known_list(id)?;
        change(&mut record)?;
        self.store.upsert_chat_list(&record)?;
        self.emit(Event::ChatsChanged);
        Ok(())
    }

    fn fetch_media(&mut self, keys: &[MessageKey]) -> FetchReport {
        let mut report = FetchReport::default();
        for key in keys {
            self.finish_download(key);
            let path = match self.store.get_message(key) {
                Ok(Some(Message {
                    content: MessageContent::Media(media),
                    ..
                })) => media.local_path.filter(|p| p.is_file()),
                _ => None,
            };
            match path {
                Some(path) => report.downloaded.push((key.clone(), path)),
                None => report.failed += 1,
            }
        }
        report
    }

    /// Estrelas, encaminhadas e listas de exemplo, depois da semente de conversas.
    pub(super) fn seed_chat_menu(&mut self) -> Result<()> {
        let find = |chat: &str, pred: &dyn Fn(&Message) -> bool| -> Result<Option<MessageKey>> {
            Ok(self
                .store
                .list_messages(chat, None, 200)?
                .into_iter()
                .find(|m| pred(m))
                .map(|m| m.key))
        };
        let report = find(
            &contact_jid(1),
            &|m| matches!(&m.content, MessageContent::Media(media) if media.kind == MediaKind::Document),
        )?;
        let party = find(
            &group_jid(1),
            &|m| matches!(&m.content, MessageContent::Media(media) if media.kind == MediaKind::Image),
        )?;
        let umbrella = find(
            &contact_jid(3),
            &|m| matches!(&m.content, MessageContent::Text(t) if t.contains("guarda-chuva")),
        )?;
        let place = find(&group_jid(5), &|m| {
            matches!(m.content, MessageContent::Location { .. })
        })?;
        for key in [&report, &place].into_iter().flatten() {
            self.store.set_message_starred(key, true)?;
        }
        if let Some(key) = &party {
            self.store.set_message_forwarded(key, Some(0))?;
        }
        if let Some(key) = &umbrella {
            self.store.set_message_forwarded(key, Some(127))?;
            self.store.set_message_starred(key, true)?;
        }
        if self.store.list_chat_lists()?.is_empty() {
            for (id, name, color, chats) in [
                (
                    "1",
                    "Trabalho",
                    1,
                    vec![group_jid(3), contact_jid(1), contact_jid(4)],
                ),
                (
                    "2",
                    "Família",
                    13,
                    vec![group_jid(1), contact_jid(3), contact_jid(20)],
                ),
            ] {
                self.store.upsert_chat_list(&ChatListRecord {
                    id: id.into(),
                    name: name.into(),
                    color: Some(color),
                    list_type: LIST_TYPE_CUSTOM,
                    deleted: false,
                })?;
                for chat in chats {
                    self.store.set_chat_in_list(id, &chat, true)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use emberzap_core::{ChatStore, EventSink, Forwarded};

    use super::*;

    fn demo() -> (Demo, Arc<dyn ChatStore>, PathBuf) {
        let store: Arc<dyn ChatStore> =
            Arc::new(emberzap_store::SqliteChatStore::open_in_memory().unwrap());
        let sink: EventSink = Arc::new(|_| {});
        let files = std::env::temp_dir().join(format!(
            "emberzap-demo-menu-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let mut demo = Demo::new(store.clone(), sink, files.clone());
        demo.populate().unwrap();
        demo.seed_chat_menu().unwrap();
        (demo, store, files)
    }

    #[test]
    fn seed_has_stars_forwards_and_lists() {
        let (_demo, store, files) = demo();
        assert_eq!(store.list_starred(None).unwrap().len(), 3);
        let marks = store.message_marks(&contact_jid(3)).unwrap();
        assert!(marks.iter().any(|(_, m)| m.forwarded() == Forwarded::Many));
        let lists = store.list_chat_lists().unwrap();
        assert_eq!(lists.len(), 2);
        assert_eq!(store.chat_list_members().unwrap().len(), 6);
        let _ = std::fs::remove_dir_all(files);
    }

    #[test]
    fn forward_star_and_lists_follow_the_rules() {
        let (mut demo, store, files) = demo();
        let source = store
            .list_messages(&contact_jid(3), None, 200)
            .unwrap()
            .into_iter()
            .find(|m| matches!(&m.content, MessageContent::Text(t) if t.contains("guarda-chuva")))
            .unwrap();
        demo.forward(std::slice::from_ref(&source.key), &[contact_jid(2)])
            .unwrap();
        let copy = store
            .list_messages(&contact_jid(2), None, 1)
            .unwrap()
            .remove(0);
        assert!(copy.key.from_me);
        assert_eq!(copy.content, source.content);
        let marks = store.message_marks(&contact_jid(2)).unwrap();
        let (_, mark) = marks.iter().find(|(k, _)| *k == copy.key).unwrap();
        assert_eq!(mark.forwarded(), Forwarded::Many);

        demo.star(std::slice::from_ref(&copy.key), true).unwrap();
        assert!(
            store
                .list_starred(Some(&contact_jid(2)))
                .unwrap()
                .iter()
                .any(|m| m.key == copy.key)
        );

        let list = demo.create_list("  Amigos ", Some("#64c4ff")).unwrap();
        assert_eq!(list.name, "Amigos");
        assert_eq!(list.color.as_deref(), Some("#64c4ff"));
        assert_eq!(list.id, "3");
        assert!(demo.create_list("amigos", None).is_err());
        assert!(demo.create_list("   ", None).is_err());
        demo.edit_list(&list.id, |r| {
            r.deleted = true;
            Ok(())
        })
        .unwrap();
        assert!(demo.known_list(&list.id).is_err());
        let _ = std::fs::remove_dir_all(files);
    }

    #[test]
    fn report_needs_a_received_message_and_blocks() {
        let (mut demo, _store, files) = demo();
        demo.report_chat(&contact_jid(2), true).unwrap();
        assert!(demo.account.blocked.contains(&contact_jid(2)));
        assert!(
            demo.report_chat("120363999999999999@newsletter", false)
                .is_err()
        );
        let _ = std::fs::remove_dir_all(files);
    }
}
