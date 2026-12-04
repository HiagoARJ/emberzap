//! Status da demonstração: contatos fictícios com status de texto, foto e vídeo (alguns já
//! vistos, um contato silenciado), publicar/apagar os próprios, responder e reagir — tudo no
//! store, como o backend real, sem servidor.

use std::path::PathBuf;

use emberzap_core::status::MAX_STATUS_TEXT;
use emberzap_core::{
    Event, Media, MediaKind, MessageContent, MessageKey, Quoted, Reply, STATUS_BROADCAST,
    StatusCommand, StatusContent, StatusItem,
};

use super::{Demo, HOUR, ME, MIN, contact_jid, gradient_image, hash, mime_for, now, thumbnail};

/// Um status de exemplo: contato, há quanto tempo, já visto, e o conteúdo.
struct Seed {
    contact: usize,
    ago: i64,
    viewed: bool,
    kind: SeedKind,
}

enum SeedKind {
    Text(&'static str, u32, u8),
    Photo(Option<&'static str>),
    Video(Option<&'static str>, u32),
}

const fn text(
    contact: usize,
    ago: i64,
    viewed: bool,
    body: &'static str,
    argb: u32,
    font: u8,
) -> Seed {
    Seed {
        contact,
        ago,
        viewed,
        kind: SeedKind::Text(body, argb, font),
    }
}

const SEEDS: &[Seed] = &[
    Seed {
        contact: 1,
        ago: 9 * HOUR,
        viewed: true,
        kind: SeedKind::Photo(Some("Primeiro mergulho do ano 🌊")),
    },
    text(
        1,
        3 * HOUR,
        false,
        "Alguém indica um livro bom pra viagem?",
        0xFF5C6BC0,
        1,
    ),
    Seed {
        contact: 1,
        ago: 22 * MIN,
        viewed: false,
        kind: SeedKind::Photo(Some("Esse céu de hoje 🧡")),
    },
    text(
        2,
        47 * MIN,
        false,
        "Bom dia! ☀️ Bora que hoje é sexta",
        0xFFF9A825,
        5,
    ),
    Seed {
        contact: 4,
        ago: HOUR + 10 * MIN,
        viewed: false,
        kind: SeedKind::Video(Some("A cidade à noite"), 12),
    },
    Seed {
        contact: 5,
        ago: 13 * HOUR,
        viewed: true,
        kind: SeedKind::Photo(None),
    },
    text(5, 8 * HOUR, true, "passei!!!! 🎉🎉", 0xFF43A047, 2),
    Seed {
        contact: 5,
        ago: 2 * HOUR,
        viewed: false,
        kind: SeedKind::Photo(Some("Comemorando 🌌")),
    },
    text(
        7,
        19 * HOUR,
        true,
        "Quem vai no show sábado?",
        0xFF8E24AA,
        4,
    ),
    Seed {
        contact: 7,
        ago: 18 * HOUR,
        viewed: true,
        kind: SeedKind::Photo(Some("Jardim da vó")),
    },
    text(
        12,
        4 * HOUR,
        false,
        "Ensaio aberto hoje às 20h 🎸",
        0xFFE53935,
        3,
    ),
    text(
        15,
        10 * HOUR,
        false,
        "Dia 3 do desafio de 30 dias de corrida 🏃",
        0xFF00897B,
        0,
    ),
];

/// Contato com os status silenciados desde o início.
const MUTED_CONTACT: usize = 15;

fn status_key(id: &str, from_me: bool) -> MessageKey {
    MessageKey {
        chat: STATUS_BROADCAST.to_owned(),
        id: id.to_owned(),
        from_me,
    }
}

fn media(kind: MediaKind, mime: &str, caption: Option<&str>, seed: u32) -> Media {
    let (width, height) = (1080, 1920);
    Media {
        kind,
        mime: mime.to_owned(),
        file_name: None,
        size: Some(180_000),
        caption: caption.map(str::to_owned),
        duration_secs: None,
        width: Some(width),
        height: Some(height),
        // `thumbnail` multiplica a semente: precisa ser pequena para não estourar.
        thumbnail: thumbnail(width, height, seed % 1000),
        local_path: None,
        opaque: Vec::new(),
    }
}

impl Demo {
    /// Status de exemplo; ids fixos (sincronizar de novo não duplica nem desfaz o "visto").
    pub(super) fn seed_statuses(&mut self) {
        let now = now();
        for (n, seed) in SEEDS.iter().enumerate() {
            let id = format!("DEMOSTATUS{n:04}");
            let content = match seed.kind {
                SeedKind::Text(body, argb, font) => StatusContent::Text {
                    text: body.to_owned(),
                    background_argb: Some(argb),
                    font: Some(font),
                },
                SeedKind::Photo(caption) => {
                    StatusContent::Media(media(MediaKind::Image, "image/jpeg", caption, hash(&id)))
                }
                SeedKind::Video(caption, secs) => StatusContent::Media(Media {
                    duration_secs: Some(secs),
                    ..media(MediaKind::Video, "video/mp4", caption, hash(&id))
                }),
            };
            let item = StatusItem {
                key: status_key(&id, false),
                sender: contact_jid(seed.contact),
                timestamp: now - seed.ago,
                content,
                viewed: seed.viewed,
            };
            self.report(self.store.upsert_status(&item).map(|_| ()));
        }
        self.report(
            self.store
                .set_status_muted(&contact_jid(MUTED_CONTACT), true),
        );
        self.emit(Event::StatusChanged);
    }

    pub(super) fn status_command(&mut self, command: StatusCommand) {
        match command {
            StatusCommand::MarkViewed { key, reply } => {
                let result = self.store.set_status_viewed(&key).map(|changed| {
                    if changed {
                        self.emit(Event::StatusChanged);
                    }
                });
                answer(&reply, result);
            }
            StatusCommand::PostText {
                text,
                background_argb,
                font,
                reply,
            } => {
                if text.trim().is_empty() || text.chars().count() > MAX_STATUS_TEXT {
                    reply.send(Err("Texto de status inválido.".into()));
                    return;
                }
                let content = StatusContent::Text {
                    text,
                    background_argb: Some(background_argb),
                    font: Some(font),
                };
                let result = self.save_mine(content);
                answer(&reply, result);
            }
            StatusCommand::PostMedia {
                path,
                caption,
                reply,
            } => {
                let mime = mime_for(&path);
                let kind = if mime.starts_with("video/") {
                    MediaKind::Video
                } else {
                    MediaKind::Image
                };
                let size = std::fs::metadata(&path).ok().map(|m| m.len());
                let content = StatusContent::Media(Media {
                    kind,
                    mime,
                    file_name: None,
                    size,
                    caption,
                    duration_secs: (kind == MediaKind::Video).then_some(15),
                    width: None,
                    height: None,
                    thumbnail: None,
                    local_path: Some(path),
                    opaque: Vec::new(),
                });
                let result = self.save_mine(content);
                answer(&reply, result);
            }
            StatusCommand::Delete { key, reply } => {
                if !key.from_me {
                    reply.send(Err("Só dá para apagar os próprios status.".into()));
                    return;
                }
                match self.store.delete_status(&key) {
                    Ok(Some(_)) => {
                        reply.send(Ok(()));
                        self.emit(Event::StatusChanged);
                    }
                    Ok(None) => {
                        reply.send(Err("Esse status não existe mais.".into()));
                    }
                    Err(e) => {
                        reply.send(Err(format!("{e:#}")));
                    }
                }
            }
            StatusCommand::Mute { jid, muted, reply } => {
                let result = self.store.set_status_muted(&jid, muted);
                answer(&reply, result);
                self.emit(Event::StatusChanged);
            }
            StatusCommand::Reply { key, text, reply } => {
                let Some(item) = self.live_status(&key) else {
                    reply.send(Err("Esse status expirou.".into()));
                    return;
                };
                if text.trim().is_empty() {
                    reply.send(Err("Digite uma resposta.".into()));
                    return;
                }
                let preview = match &item.content {
                    StatusContent::Text { text, .. } => {
                        MessageContent::Text(text.clone()).preview()
                    }
                    StatusContent::Media(media) => MessageContent::Media(media.clone()).preview(),
                };
                let quoted = Quoted {
                    id: key.id.clone(),
                    sender: item.sender.clone(),
                    preview: format!("Status · {preview}"),
                    chat: None,
                };
                let sent = self.send_own(&item.sender, MessageContent::Text(text), Some(quoted));
                self.simulate_delivery(&sent, Some(MessageContent::Text("Obrigado! 😊".into())));
                reply.send(Ok(()));
            }
            StatusCommand::React { key, emoji, reply } => {
                if self.live_status(&key).is_none() {
                    reply.send(Err("Esse status expirou.".into()));
                    return;
                }
                log::info!(
                    "demo: reação ao status {} ({})",
                    key.id,
                    if emoji.is_empty() {
                        "removida"
                    } else {
                        "enviada"
                    }
                );
                reply.send(Ok(()));
            }
            // O demo não organiza pastas: só marca, para a aba "Salvos" mostrar.
            StatusCommand::Save { key, saved, reply } => {
                let result = self.store.set_status_saved(&key, saved);
                answer(&reply, result);
                self.emit(Event::StatusChanged);
            }
        }
    }

    fn live_status(&self, key: &MessageKey) -> Option<StatusItem> {
        self.store
            .get_status(key)
            .ok()
            .flatten()
            .filter(|item| !item.is_expired(now()))
    }

    fn save_mine(&mut self, content: StatusContent) -> anyhow::Result<()> {
        let id = self.next_id();
        let item = StatusItem {
            key: status_key(&id, true),
            sender: ME.to_owned(),
            timestamp: now(),
            content,
            viewed: true,
        };
        self.store.upsert_status(&item)?;
        self.emit(Event::StatusChanged);
        Ok(())
    }

    /// "Download" da mídia de um status: uma imagem gerada.
    pub(super) fn finish_status_download(&mut self, key: &MessageKey) {
        let Some(item) = self.live_status(key) else {
            self.emit(Event::MediaFailed {
                key: key.clone(),
                message: "Esse status expirou.".into(),
            });
            return;
        };
        let Some(media) = item.media() else {
            return;
        };
        let dir = self.files_dir.join("media");
        let path: PathBuf = dir.join(format!("status-{}.png", key.id));
        let (w, h) = (
            media.width.unwrap_or(720).clamp(16, 1080),
            media.height.unwrap_or(1280).clamp(16, 1920),
        );
        let result = std::fs::create_dir_all(&dir)
            .map_err(anyhow::Error::from)
            .and_then(|()| {
                gradient_image(w / 2, h / 2, hash(&key.id))
                    .save(&path)
                    .map_err(anyhow::Error::from)
            });
        match result {
            Ok(()) => {
                self.report(self.store.set_status_media_path(key, &path));
                self.emit(Event::MediaDownloaded {
                    key: key.clone(),
                    path,
                });
                self.emit(Event::StatusChanged);
            }
            Err(err) => self.emit(Event::MediaFailed {
                key: key.clone(),
                message: format!("{err:#}"),
            }),
        }
    }
}

fn answer(reply: &Reply<()>, result: anyhow::Result<()>) {
    reply.send(result.map_err(|e| format!("{e:#}")));
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Arc;

    use emberzap_core::status::build_feed;
    use emberzap_core::{ChatStore, EventSink, STATUS_TTL_SECS};

    use super::*;

    #[test]
    fn seeded_statuses_build_a_feed() {
        assert!(SEEDS.iter().all(|seed| seed.ago < STATUS_TTL_SECS));
        let store: Arc<dyn ChatStore> =
            Arc::new(emberzap_store::SqliteChatStore::open_in_memory().unwrap());
        let sink: EventSink = Arc::new(|_| {});
        let dir = std::env::temp_dir().join(format!("emberzap-demo-status-{}", std::process::id()));
        let mut demo = Demo::new(store.clone(), sink, dir.clone());
        demo.seed_statuses();
        demo.seed_statuses();

        let muted: HashSet<String> = store.muted_statuses().unwrap().into_iter().collect();
        let feed = build_feed(store.list_statuses(0).unwrap(), &muted, now());
        assert_eq!(feed.muted.len(), 1);
        assert_eq!(feed.muted[0].jid, contact_jid(MUTED_CONTACT));
        assert!(feed.recent.iter().any(|c| c.jid == contact_jid(1)));
        assert!(feed.viewed.iter().any(|c| c.jid == contact_jid(7)));
        assert!(feed.mine.is_empty());

        let (reply, mut rx) = Reply::channel();
        demo.status_command(StatusCommand::PostText {
            text: "olá".into(),
            background_argb: 0xFF7E57C2,
            font: 1,
            reply,
        });
        assert_eq!(rx.try_recv().ok(), Some(Ok(())));
        let mine: Vec<StatusItem> = store
            .list_statuses(0)
            .unwrap()
            .into_iter()
            .filter(|i| i.key.from_me)
            .collect();
        assert_eq!(mine.len(), 1);

        let photo = status_key("DEMOSTATUS0000", false);
        demo.finish_status_download(&photo);
        let path = store
            .get_status(&photo)
            .unwrap()
            .and_then(|i| i.media().and_then(|m| m.local_path.clone()))
            .unwrap();
        assert!(path.is_file());
        let _ = std::fs::remove_dir_all(dir);
    }
}
