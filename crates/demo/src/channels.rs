//! Canais da demonstração: um diretório fictício em memória (busca, recomendados, link de
//! convite), seguir/deixar de seguir (a conversa do canal aparece/some da lista) e criar.

use emberzap_core::{
    CHANNEL_SEARCH_UNAVAILABLE, ChannelCommand, ChannelInfo, ChannelRole, ChatKind, ChatPatch,
    Contact, Event, Message, MessageContent, MessageKey, MessageStatus,
};

use super::{Demo, HOUR, gradient_image, hash, now};

/// Canal que a semente de conversas já segue (`populate`).
const SEEDED_FOLLOWED: &str = "120363999999999999@newsletter";

const DIRECTORY: &[(&str, &str, &str, u64, bool)] = &[
    (
        "120363999999999999",
        "Rust Brasil",
        "Notícias e dicas da linguagem Rust em português.",
        18_400,
        false,
    ),
    (
        "120363100000000001",
        "Café com Código",
        "Uma dica de programação por dia, sem pressa.",
        232_418,
        true,
    ),
    (
        "120363100000000002",
        "Astronomia Hoje",
        "O céu da semana, eclipses, chuvas de meteoros e fotos do espaço.",
        1_284_000,
        true,
    ),
    (
        "120363100000000003",
        "Receitas da Vó Nena",
        "Comida caseira de verdade, passo a passo.",
        87_950,
        false,
    ),
    (
        "120363100000000004",
        "Trilhas do Sul",
        "Roteiros de trilhas e acampamentos no Sul do Brasil.",
        45_210,
        false,
    ),
    (
        "120363100000000005",
        "Jornal do Bairro Jardim",
        "O que acontece no bairro, de quem mora aqui.",
        3_120,
        false,
    ),
    (
        "120363100000000006",
        "Futebol de Várzea SP",
        "Resultados, tabelas e lances dos campeonatos amadores.",
        512_300,
        true,
    ),
    (
        "120363100000000007",
        "Plantas em Casa",
        "Cuidados com plantas para quem mora em apartamento.",
        164_000,
        false,
    ),
    (
        "120363100000000008",
        "Música Independente BR",
        "Lançamentos de artistas independentes toda sexta.",
        76_480,
        false,
    ),
    (
        "120363100000000009",
        "Ciência Fácil",
        "Ciência explicada sem complicação.",
        2_480_000,
        true,
    ),
    (
        "120363100000000010",
        "Clube do Xadrez",
        "Problemas de xadrez diários e torneios online.",
        11_870,
        false,
    ),
];

#[derive(Default)]
pub(super) struct DemoChannels {
    /// Diretório (semeado na primeira consulta) com os canais criados na sessão.
    directory: Vec<ChannelInfo>,
    created: u32,
}

fn invite_code(user: &str) -> String {
    format!("0029Va{}DEMO", &user[user.len().saturating_sub(10)..])
}

fn normalized(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

impl Demo {
    fn directory(&mut self) -> &mut Vec<ChannelInfo> {
        if self.channels.directory.is_empty() {
            self.channels.directory = DIRECTORY
                .iter()
                .map(
                    |(user, name, description, subscribers, verified)| ChannelInfo {
                        jid: format!("{user}@newsletter"),
                        name: (*name).to_owned(),
                        description: Some((*description).to_owned()),
                        avatar_path: None,
                        subscribers: Some(*subscribers),
                        verified: *verified,
                        role: ChannelRole::Guest,
                        invite_code: Some(invite_code(user)),
                    },
                )
                .collect();
        }
        &mut self.channels.directory
    }

    fn followed(&self, jid: &str) -> bool {
        matches!(self.store.get_chat(jid), Ok(Some(chat)) if chat.kind == ChatKind::Newsletter)
    }

    /// Cópia para a interface com papel e foto atualizados.
    fn channel_view(&mut self, jid: &str) -> Option<ChannelInfo> {
        let followed = self.followed(jid);
        let avatar = self.channel_avatar(jid);
        let info = self.directory().iter_mut().find(|c| c.jid == jid)?;
        info.avatar_path = avatar;
        if info.role != ChannelRole::Owner {
            info.role = if followed {
                ChannelRole::Subscriber
            } else {
                ChannelRole::Guest
            };
        }
        Some(info.clone())
    }

    fn channel_avatar(&self, jid: &str) -> Option<std::path::PathBuf> {
        let dir = self.files_dir.join("avatars");
        let stem = jid.replace(['@', '.'], "_");
        // Foto escolhida ao criar o canal vence a gerada.
        let chosen = dir.join(format!("{stem}.jpg"));
        if chosen.is_file() {
            return Some(chosen);
        }
        let path = dir.join(format!("{stem}.png"));
        if path.is_file() {
            return Some(path);
        }
        let saved = std::fs::create_dir_all(&dir)
            .map_err(anyhow::Error::from)
            .and_then(|()| {
                gradient_image(192, 192, hash(jid))
                    .save(&path)
                    .map_err(anyhow::Error::from)
            });
        match saved {
            Ok(()) => Some(path),
            Err(err) => {
                log::warn!("demo: falha ao gerar a foto do canal: {err:#}");
                None
            }
        }
    }

    /// Conversa do canal seguido: nome, foto (como contato) e, se vazia, uma mensagem.
    fn adopt_channel(&mut self, info: &ChannelInfo) {
        let patch = ChatPatch {
            name: Some(info.name.clone()),
            ..Default::default()
        };
        self.report(self.store.patch_chat(&info.jid, &patch));
        if let Some(path) = self.channel_avatar(&info.jid) {
            self.report(self.store.upsert_contact(&Contact {
                jid: info.jid.clone(),
                name: None,
                push_name: None,
                avatar_path: Some(path),
            }));
        }
        let empty = self
            .store
            .list_messages(&info.jid, None, 1)
            .map(|m| m.is_empty())
            .unwrap_or(false);
        if empty {
            let welcome = Message {
                key: MessageKey {
                    chat: info.jid.clone(),
                    id: format!("DEMOCHANNEL{:08X}", hash(&info.jid)),
                    from_me: false,
                },
                sender: info.jid.clone(),
                sender_name: None,
                timestamp: now() - HOUR,
                content: MessageContent::Text(format!(
                    "Boas-vindas ao canal {}! {}",
                    info.name,
                    info.description.clone().unwrap_or_default()
                )),
                status: MessageStatus::Delivered,
                quoted: None,
                reactions: Vec::new(),
                edited: false,
            };
            self.report(self.store.upsert_message(&welcome).map(|_| ()));
        }
        self.emit(Event::MessagesChanged {
            chat: info.jid.clone(),
        });
        self.emit(Event::ChatsChanged);
        self.emit(Event::ContactsChanged);
    }

    /// Dá nome e foto ao canal que a semente de conversas já segue.
    pub(super) fn seed_channels(&mut self) {
        if let Some(info) = self.channel_view(SEEDED_FOLLOWED) {
            self.adopt_channel(&info);
        }
    }

    pub(super) fn channel_command(&mut self, command: ChannelCommand) {
        match command {
            ChannelCommand::Info { jid, reply } => {
                reply.send(
                    self.channel_view(&jid)
                        .ok_or_else(|| "Canal não encontrado.".to_owned()),
                );
            }
            ChannelCommand::Search { query, reply } => {
                let needle = normalized(query.trim());
                if needle.contains("erro") {
                    reply.send(Err(CHANNEL_SEARCH_UNAVAILABLE.to_owned()));
                    return;
                }
                if needle.chars().count() < 2 {
                    reply.send(Ok(Vec::new()));
                    return;
                }
                let jids: Vec<String> = self
                    .directory()
                    .iter()
                    .filter(|c| {
                        normalized(&c.name).contains(&needle)
                            || c.description
                                .as_deref()
                                .is_some_and(|d| normalized(d).contains(&needle))
                    })
                    .map(|c| c.jid.clone())
                    .collect();
                let mut found: Vec<ChannelInfo> = jids
                    .iter()
                    .filter_map(|jid| self.channel_view(jid))
                    .collect();
                found.sort_by_key(|c| std::cmp::Reverse(c.subscribers));
                reply.send(Ok(found));
            }
            ChannelCommand::Recommended { reply } => {
                let jids: Vec<String> = self.directory().iter().map(|c| c.jid.clone()).collect();
                let mut list: Vec<ChannelInfo> = jids
                    .iter()
                    .filter_map(|jid| self.channel_view(jid))
                    .filter(|c| !c.role.follows())
                    .collect();
                list.sort_by(|a, b| {
                    b.verified
                        .cmp(&a.verified)
                        .then(b.subscribers.cmp(&a.subscribers))
                });
                list.truncate(8);
                reply.send(Ok(list));
            }
            ChannelCommand::Follow { jid, reply } => {
                let Some(info) = self.channel_view(&jid) else {
                    reply.send(Err("Canal não encontrado.".into()));
                    return;
                };
                if !info.role.follows() {
                    if let Some(entry) = self.directory().iter_mut().find(|c| c.jid == jid) {
                        entry.subscribers = entry.subscribers.map(|n| n + 1);
                    }
                    self.adopt_channel(&info);
                }
                reply.send(Ok(()));
            }
            ChannelCommand::Unfollow { jid, reply } => {
                let Some(info) = self.channel_view(&jid) else {
                    reply.send(Err("Canal não encontrado.".into()));
                    return;
                };
                if info.role == ChannelRole::Owner {
                    reply.send(Err(
                        "Você é o dono deste canal: para sair, exclua o canal no celular.".into(),
                    ));
                    return;
                }
                if let Some(entry) = self.directory().iter_mut().find(|c| c.jid == jid) {
                    entry.subscribers = entry.subscribers.map(|n| n.saturating_sub(1));
                }
                self.report(self.store.delete_chat(&jid));
                self.emit(Event::MessagesChanged { chat: jid });
                self.emit(Event::ChatsChanged);
                reply.send(Ok(()));
            }
            ChannelCommand::FromInvite { code, reply } => {
                let jid = self
                    .directory()
                    .iter()
                    .find(|c| c.invite_code.as_deref() == Some(code.as_str()))
                    .map(|c| c.jid.clone());
                reply.send(jid.and_then(|jid| self.channel_view(&jid)).ok_or_else(|| {
                    "Canal não encontrado. O link pode estar errado ou ter expirado.".to_owned()
                }));
            }
            ChannelCommand::Create {
                name,
                description,
                picture_jpeg,
                reply,
            } => {
                self.channels.created += 1;
                let user = format!("12036320000000{:04}", self.channels.created);
                let jid = format!("{user}@newsletter");
                if let Some(jpeg) = picture_jpeg {
                    let dir = self.files_dir.join("avatars");
                    let path = dir.join(format!("{}.jpg", jid.replace(['@', '.'], "_")));
                    if let Err(err) =
                        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &jpeg))
                    {
                        log::warn!("demo: foto do canal não gravada: {err}");
                    }
                }
                let info = ChannelInfo {
                    jid: jid.clone(),
                    name,
                    description,
                    avatar_path: None,
                    subscribers: Some(1),
                    verified: false,
                    role: ChannelRole::Owner,
                    invite_code: Some(invite_code(&user)),
                };
                self.directory().push(info.clone());
                self.adopt_channel(&info);
                reply.send(
                    self.channel_view(&jid)
                        .ok_or_else(|| "Canal não encontrado.".to_owned()),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use emberzap_core::{ChatStore, EventSink, Reply, parse_channel_link};

    use super::*;

    #[test]
    fn follow_link_and_create() {
        let store: Arc<dyn ChatStore> =
            Arc::new(emberzap_store::SqliteChatStore::open_in_memory().unwrap());
        let sink: EventSink = Arc::new(|_| {});
        let dir =
            std::env::temp_dir().join(format!("emberzap-demo-channels-{}", std::process::id()));
        let mut demo = Demo::new(store.clone(), sink, dir.clone());

        let (reply, mut rx) = Reply::channel();
        demo.channel_command(ChannelCommand::Search {
            query: "ciencia".into(),
            reply,
        });
        let found = rx.try_recv().unwrap().unwrap();
        assert_eq!(found.len(), 1);
        let jid = found[0].jid.clone();
        assert_eq!(found[0].role, ChannelRole::Guest);

        let (reply, mut rx) = Reply::channel();
        demo.channel_command(ChannelCommand::Follow {
            jid: jid.clone(),
            reply,
        });
        assert_eq!(rx.try_recv().ok(), Some(Ok(())));
        let chat = store.get_chat(&jid).unwrap().unwrap();
        assert_eq!(chat.kind, ChatKind::Newsletter);
        assert_eq!(chat.name.as_deref(), Some("Ciência Fácil"));

        let code = found[0].invite_code.clone().unwrap();
        let link = format!("https://whatsapp.com/channel/{code}");
        let (reply, mut rx) = Reply::channel();
        demo.channel_command(ChannelCommand::FromInvite {
            code: parse_channel_link(&link).unwrap(),
            reply,
        });
        let by_link = rx.try_recv().unwrap().unwrap();
        assert_eq!(by_link.jid, jid);
        assert_eq!(by_link.role, ChannelRole::Subscriber);

        let (reply, mut rx) = Reply::channel();
        demo.channel_command(ChannelCommand::Create {
            name: "Meu canal".into(),
            description: None,
            picture_jpeg: None,
            reply,
        });
        let created = rx.try_recv().unwrap().unwrap();
        assert_eq!(created.role, ChannelRole::Owner);
        let (reply, mut rx) = Reply::channel();
        demo.channel_command(ChannelCommand::Unfollow {
            jid: created.jid,
            reply,
        });
        assert!(matches!(rx.try_recv(), Ok(Err(_))));

        let (reply, mut rx) = Reply::channel();
        demo.channel_command(ChannelCommand::Unfollow {
            jid: jid.clone(),
            reply,
        });
        assert_eq!(rx.try_recv().ok(), Some(Ok(())));
        assert!(store.get_chat(&jid).unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
