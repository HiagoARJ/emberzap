//! Status (atualizações de 24 h) e canais: modelo, montagem do feed e comandos.
//!
//! Os status ficam numa tabela própria do armazenamento (não são conversas): a chave é a
//! mesma `MessageKey` das mensagens, com `chat = STATUS_BROADCAST`, para `DownloadMedia`
//! e a interface tratarem a mídia de um status como a de uma mensagem.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use crate::bridge::Reply;
use crate::model::{Jid, Media, MessageKey};

/// Chat do protocolo por onde os status chegam.
pub const STATUS_BROADCAST: &str = "status@broadcast";

/// Um status vale por 24 horas a partir da publicação.
pub const STATUS_TTL_SECS: i64 = 24 * 60 * 60;

/// Limite do WhatsApp para status de texto.
pub const MAX_STATUS_TEXT: usize = 700;

/// Fontes dos status de texto que a interface conhece (`0..STATUS_FONTS`).
pub const STATUS_FONTS: u8 = 6;

#[derive(Clone, Debug, PartialEq)]
pub enum StatusContent {
    /// `background_argb` como 0xAARRGGBB; `font` no índice da interface (0–5).
    Text {
        text: String,
        background_argb: Option<u32>,
        font: Option<u8>,
    },
    Media(Media),
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatusItem {
    /// `chat` é sempre [`STATUS_BROADCAST`].
    pub key: MessageKey,
    /// Quem publicou (o JID da conta quando `key.from_me`).
    pub sender: Jid,
    /// Unix em segundos.
    pub timestamp: i64,
    pub content: StatusContent,
    /// Os próprios status contam como vistos.
    pub viewed: bool,
}

impl StatusItem {
    pub fn is_expired(&self, now: i64) -> bool {
        is_expired(self.timestamp, now)
    }

    pub fn media(&self) -> Option<&Media> {
        match &self.content {
            StatusContent::Media(media) => Some(media),
            StatusContent::Text { .. } => None,
        }
    }
}

/// `true` quando o status publicado em `timestamp` já passou das 24 h.
pub fn is_expired(timestamp: i64, now: i64) -> bool {
    timestamp <= now.saturating_sub(STATUS_TTL_SECS)
}

/// Os status ainda válidos de uma pessoa, em ordem cronológica.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusContactFeed {
    pub jid: Jid,
    pub items: Vec<StatusItem>,
    pub all_viewed: bool,
    pub muted: bool,
}

impl StatusContactFeed {
    fn newest(&self) -> i64 {
        self.items.last().map_or(0, |item| item.timestamp)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusFeed {
    /// Os da própria conta, em ordem cronológica.
    pub mine: Vec<StatusItem>,
    /// Contatos com algum status não visto, o mais novo primeiro.
    pub recent: Vec<StatusContactFeed>,
    /// Contatos com tudo visto, o mais novo primeiro.
    pub viewed: Vec<StatusContactFeed>,
    /// Contatos silenciados (vistos ou não), o mais novo primeiro.
    pub muted: Vec<StatusContactFeed>,
}

/// Monta o feed: descarta os expirados, separa os próprios e agrupa os demais por pessoa.
pub fn build_feed(items: Vec<StatusItem>, muted: &HashSet<Jid>, now: i64) -> StatusFeed {
    let mut feed = StatusFeed::default();
    let mut by_sender: BTreeMap<Jid, Vec<StatusItem>> = BTreeMap::new();
    for item in items.into_iter().filter(|item| !item.is_expired(now)) {
        if item.key.from_me {
            feed.mine.push(item);
        } else {
            by_sender.entry(item.sender.clone()).or_default().push(item);
        }
    }
    let chronological =
        |a: &StatusItem, b: &StatusItem| (a.timestamp, &a.key.id).cmp(&(b.timestamp, &b.key.id));
    feed.mine.sort_by(chronological);
    for (jid, mut items) in by_sender {
        items.sort_by(chronological);
        let contact = StatusContactFeed {
            all_viewed: items.iter().all(|item| item.viewed),
            muted: muted.contains(&jid),
            jid,
            items,
        };
        if contact.muted {
            feed.muted.push(contact);
        } else if contact.all_viewed {
            feed.viewed.push(contact);
        } else {
            feed.recent.push(contact);
        }
    }
    for list in [&mut feed.recent, &mut feed.viewed, &mut feed.muted] {
        list.sort_by(|a, b| b.newest().cmp(&a.newest()).then_with(|| a.jid.cmp(&b.jid)));
    }
    feed
}

/// `#rrggbb` (ou `rrggbb`) → 0xFFRRGGBB.
pub fn parse_hex_color(color: &str) -> Option<u32> {
    let hex = color.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16)
        .ok()
        .map(|rgb| 0xFF00_0000 | rgb)
}

/// 0xAARRGGBB → `#rrggbb` (o alfa é ignorado: os fundos são opacos).
pub fn hex_color(argb: u32) -> String {
    format!("#{:06x}", argb & 0x00FF_FFFF)
}

/// Comandos de status. Todos respondem pelo `Reply` (o erro aparece na tela de status).
#[derive(Clone, Debug)]
pub enum StatusCommand {
    /// Grava como visto e envia o recibo (se a confirmação de leitura estiver ligada).
    MarkViewed { key: MessageKey, reply: Reply<()> },
    PostText {
        text: String,
        background_argb: u32,
        font: u8,
        reply: Reply<()>,
    },
    /// Foto ou vídeo.
    PostMedia {
        path: PathBuf,
        caption: Option<String>,
        reply: Reply<()>,
    },
    /// Apaga um status próprio para todos.
    Delete { key: MessageKey, reply: Reply<()> },
    Mute {
        jid: Jid,
        muted: bool,
        reply: Reply<()>,
    },
    /// Resposta na conversa com quem publicou, citando o status.
    Reply {
        key: MessageKey,
        text: String,
        reply: Reply<()>,
    },
    /// `emoji` vazio remove a reação.
    React {
        key: MessageKey,
        emoji: String,
        reply: Reply<()>,
    },
    /// Salvo, o status fica depois das 24 h (baixa a mídia antes, se preciso).
    Save {
        key: MessageKey,
        saved: bool,
        reply: Reply<()>,
    },
}

impl StatusCommand {
    pub fn reject(&self, message: &str) {
        let reply = match self {
            Self::MarkViewed { reply, .. }
            | Self::PostText { reply, .. }
            | Self::PostMedia { reply, .. }
            | Self::Delete { reply, .. }
            | Self::Mute { reply, .. }
            | Self::Reply { reply, .. }
            | Self::React { reply, .. }
            | Self::Save { reply, .. } => reply,
        };
        reply.send(Err(message.to_owned()));
    }
}

// ---------------------------------------------------------------------------
// Canais

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChannelRole {
    Owner,
    Admin,
    Subscriber,
    Guest,
}

impl ChannelRole {
    /// Dono, administrador e seguidor recebem as atualizações.
    pub fn follows(self) -> bool {
        self != Self::Guest
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChannelInfo {
    /// `…@newsletter`.
    pub jid: Jid,
    pub name: String,
    pub description: Option<String>,
    /// Foto já baixada para a pasta de avatares.
    pub avatar_path: Option<PathBuf>,
    pub subscribers: Option<u64>,
    pub verified: bool,
    pub role: ChannelRole,
    /// Código do link `whatsapp.com/channel/<código>`.
    pub invite_code: Option<String>,
}

/// Erro da busca/recomendação quando o servidor não responde ao diretório de canais.
pub const CHANNEL_SEARCH_UNAVAILABLE: &str =
    "A busca de canais não está disponível no EmberZap; cole o link do canal.";

/// Código do convite de um link de canal (`https://whatsapp.com/channel/<código>`, com ou
/// sem `https://`/`www.`, ou só o código). `None` se não parece um link de canal.
pub fn parse_channel_link(link: &str) -> Option<String> {
    let text = link.trim();
    let lower = text.to_ascii_lowercase();
    let code = match lower.find("whatsapp.com/channel/") {
        Some(at) => {
            let rest = &text[at + "whatsapp.com/channel/".len()..];
            rest.split(['/', '?', '#', ' ']).next().unwrap_or_default()
        }
        None if !text.contains(['/', '.', ':']) => text,
        None => return None,
    };
    let valid = (10..=64).contains(&code.len())
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    valid.then(|| code.to_owned())
}

/// Comandos de canais (consultas ao servidor, com resposta).
#[derive(Clone, Debug)]
pub enum ChannelCommand {
    Info {
        jid: Jid,
        reply: Reply<ChannelInfo>,
    },
    Search {
        query: String,
        reply: Reply<Vec<ChannelInfo>>,
    },
    Recommended {
        reply: Reply<Vec<ChannelInfo>>,
    },
    Follow {
        jid: Jid,
        reply: Reply<()>,
    },
    Unfollow {
        jid: Jid,
        reply: Reply<()>,
    },
    /// `code` já extraído do link por [`parse_channel_link`].
    FromInvite {
        code: String,
        reply: Reply<ChannelInfo>,
    },
    /// `picture_jpeg`: foto já recortada (quadrada) em JPEG.
    Create {
        name: String,
        description: Option<String>,
        picture_jpeg: Option<Vec<u8>>,
        reply: Reply<ChannelInfo>,
    },
}

impl ChannelCommand {
    pub fn reject(&self, message: &str) {
        let message = message.to_owned();
        match self {
            Self::Info { reply, .. }
            | Self::FromInvite { reply, .. }
            | Self::Create { reply, .. } => {
                reply.send(Err(message));
            }
            Self::Search { reply, .. } | Self::Recommended { reply } => {
                reply.send(Err(message));
            }
            Self::Follow { reply, .. } | Self::Unfollow { reply, .. } => {
                reply.send(Err(message));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(sender: &str, id: &str, ts: i64, viewed: bool, from_me: bool) -> StatusItem {
        StatusItem {
            key: MessageKey {
                chat: STATUS_BROADCAST.into(),
                id: id.into(),
                from_me,
            },
            sender: sender.into(),
            timestamp: ts,
            content: StatusContent::Text {
                text: "oi".into(),
                background_argb: Some(0xFF7E57C2),
                font: Some(0),
            },
            viewed,
        }
    }

    #[test]
    fn expiration_is_24_hours() {
        let now = 1_000_000;
        assert!(!is_expired(now - 60, now));
        assert!(!is_expired(now - STATUS_TTL_SECS + 1, now));
        assert!(is_expired(now - STATUS_TTL_SECS, now));
        assert!(is_expired(now - 2 * STATUS_TTL_SECS, now));
    }

    #[test]
    fn feed_groups_sorts_and_splits() {
        let now = 10 * STATUS_TTL_SECS;
        let (ana, bia, caio, duda) = ("ana@s", "bia@s", "caio@s", "duda@s");
        let items = vec![
            item(ana, "a2", now - 100, false, false),
            item(ana, "a1", now - 500, true, false),
            item(bia, "b1", now - 50, true, false),
            item(caio, "c1", now - 10, false, false),
            item(duda, "d1", now - 20, false, false),
            item("me@s", "m2", now - 30, true, true),
            item("me@s", "m1", now - 300, true, true),
            // Expirados somem, inclusive os próprios.
            item(bia, "old", now - STATUS_TTL_SECS - 1, false, false),
            item("me@s", "mold", now - STATUS_TTL_SECS, true, true),
        ];
        let muted: HashSet<Jid> = [duda.to_owned()].into();
        let feed = build_feed(items, &muted, now);

        let ids = |items: &[StatusItem]| items.iter().map(|i| i.key.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&feed.mine), ["m1", "m2"]);
        // Recente: o mais novo primeiro (Caio, depois Ana); itens em ordem cronológica.
        assert_eq!(
            feed.recent
                .iter()
                .map(|c| c.jid.as_str())
                .collect::<Vec<_>>(),
            [caio, ana]
        );
        assert_eq!(ids(&feed.recent[1].items), ["a1", "a2"]);
        assert!(!feed.recent[1].all_viewed);
        // Bia viu tudo (o não visto dela expirou).
        assert_eq!(feed.viewed.len(), 1);
        assert_eq!(feed.viewed[0].jid, bia);
        assert!(feed.viewed[0].all_viewed);
        // Silenciado vai para "muted" mesmo com item não visto.
        assert_eq!(feed.muted.len(), 1);
        assert_eq!(feed.muted[0].jid, duda);
        assert!(feed.muted[0].muted);
        assert!(!feed.muted[0].all_viewed);
    }

    #[test]
    fn colors_round_trip() {
        assert_eq!(parse_hex_color("#7e57c2"), Some(0xFF7E57C2));
        assert_eq!(parse_hex_color("263238"), Some(0xFF263238));
        assert_eq!(parse_hex_color("#fff"), None);
        assert_eq!(parse_hex_color("#zzzzzz"), None);
        assert_eq!(hex_color(0xFF7E57C2), "#7e57c2");
        assert_eq!(hex_color(0x00000001), "#000001");
    }

    #[test]
    fn channel_links_are_parsed() {
        let code = "0029VaABCDEF1234567890XY";
        for link in [
            format!("https://whatsapp.com/channel/{code}"),
            format!("https://www.whatsapp.com/channel/{code}/"),
            format!("whatsapp.com/channel/{code}?utm=x"),
            format!("  HTTPS://WWW.WHATSAPP.COM/channel/{code}  "),
            format!("Siga o canal: https://whatsapp.com/channel/{code} agora"),
            code.to_owned(),
        ] {
            assert_eq!(parse_channel_link(&link).as_deref(), Some(code), "{link}");
        }
        assert_eq!(
            parse_channel_link("https://chat.whatsapp.com/ABCDEFGHIJKL"),
            None
        );
        assert_eq!(parse_channel_link("https://whatsapp.com/channel/"), None);
        assert_eq!(parse_channel_link("curto"), None);
        assert_eq!(parse_channel_link("com espaço no meio"), None);
        assert_eq!(parse_channel_link(""), None);
    }

    #[test]
    fn rejecting_answers_the_reply() {
        let (reply, mut rx) = Reply::<()>::channel();
        StatusCommand::Mute {
            jid: "a@s".into(),
            muted: true,
            reply,
        }
        .reject("sem conexão");
        assert_eq!(rx.try_recv().ok(), Some(Err("sem conexão".to_owned())));

        let (reply, mut rx) = Reply::<Vec<ChannelInfo>>::channel();
        ChannelCommand::Recommended { reply }.reject("x");
        assert_eq!(rx.try_recv().ok(), Some(Err("x".to_owned())));
    }
}
