//! Ações do menu da conversa que não cabem em `ChatPatch`: denunciar, encaminhar,
//! favoritar (estrela), listas de conversas e o download das mídias de uma exportação.

use std::path::PathBuf;

use crate::bridge::Reply;
use crate::model::{Jid, MessageKey, MessageStatus};

/// Marcas de uma mensagem guardadas fora da tabela de mensagens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MessageMarks {
    /// Favoritada (estrela), sincronizada pelo app state.
    pub starred: bool,
    /// `forwardingScore` do protocolo quando a mensagem veio (ou foi) encaminhada;
    /// `None` = não encaminhada. A partir de [`FORWARDED_MANY_SCORE`] o WhatsApp mostra
    /// "Encaminhada com frequência".
    pub forward_score: Option<u32>,
}

/// Recibos de um destinatário para uma mensagem enviada pela conta ("Dados da mensagem"):
/// quando foi entregue, lida e (voz) reproduzida, em Unix segundos.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageReceipt {
    /// Em grupo, o participante; em conversa direta, o contato.
    pub participant: Jid,
    pub delivered_at: Option<i64>,
    pub read_at: Option<i64>,
    pub played_at: Option<i64>,
}

/// Status de uma mensagem nossa em grupo, como no WhatsApp: os dois tiques só aparecem quando
/// todos os `members` (sem a conta) receberam, e ficam azuis só quando todos leram. `None` =
/// ninguém ainda chegou à entrega de todos (fica o tique único).
pub fn group_status(receipts: &[MessageReceipt], members: usize) -> Option<MessageStatus> {
    if members == 0 {
        return None;
    }
    let all = |f: fn(&MessageReceipt) -> bool| receipts.iter().filter(|r| f(r)).count() >= members;
    if all(|r| r.played_at.is_some()) {
        Some(MessageStatus::Played)
    } else if all(|r| r.read_at.is_some()) {
        Some(MessageStatus::Read)
    } else if all(|r| r.delivered_at.is_some()) {
        Some(MessageStatus::Delivered)
    } else {
        None
    }
}

/// `forwardingScore` a partir do qual a mensagem conta como "encaminhada com frequência".
pub const FORWARDED_MANY_SCORE: u32 = 5;

/// Para quantas conversas o WhatsApp deixa encaminhar de uma vez.
pub const MAX_FORWARD_CHATS: usize = 5;

/// `forwardingScore` da cópia encaminhada, como o WhatsApp Web (`prepare_for_forward` da
/// `whatsapp-rust`): a primeira vez vale 0, cada novo encaminhamento soma 1 e, ao chegar a 5,
/// salta para o sentinela 127.
pub fn next_forward_score(previous: Option<u32>) -> u32 {
    const FREQUENTLY_FORWARDED_SENTINEL: u32 = 127;
    match previous {
        None => 0,
        Some(score) => {
            let next = score.saturating_add(1);
            if next >= FORWARDED_MANY_SCORE {
                FREQUENTLY_FORWARDED_SENTINEL
            } else {
                next
            }
        }
    }
}

/// Como a interface mostra o encaminhamento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forwarded {
    No,
    Once,
    Many,
}

impl MessageMarks {
    pub fn forwarded(&self) -> Forwarded {
        match self.forward_score {
            None => Forwarded::No,
            Some(score) if score >= FORWARDED_MANY_SCORE => Forwarded::Many,
            Some(_) => Forwarded::Once,
        }
    }
}

/// Tipo de lista do WhatsApp (`LabelEditAction.ListType`): as listas que o usuário cria
/// são `CUSTOM`; etiquetas antigas (sem tipo) também aparecem como lista.
pub const LIST_TYPE_NONE: i32 = 0;
pub const LIST_TYPE_CUSTOM: i32 = 5;

/// Lista como gravada no armazenamento (espelho da etiqueta do app state).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatListRecord {
    /// Id da etiqueta no WhatsApp (número em texto) ou um id local.
    pub id: String,
    pub name: String,
    /// Índice na paleta do WhatsApp ([`LIST_COLORS`]).
    pub color: Option<i32>,
    pub list_type: i32,
    /// Listas apagadas ficam gravadas para o id não ser reaproveitado.
    pub deleted: bool,
}

impl ChatListRecord {
    /// Listas que a interface mostra: as do usuário, não as predefinidas ("Não lidas",
    /// "Grupos"...), que o próprio cliente calcula.
    pub fn is_user_list(&self) -> bool {
        !self.deleted && matches!(self.list_type, LIST_TYPE_NONE | LIST_TYPE_CUSTOM)
    }
}

/// Lista pronta para a interface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatList {
    pub id: String,
    pub name: String,
    /// `#rrggbb`.
    pub color: Option<String>,
    pub chat_count: u32,
}

impl ChatList {
    pub fn from_record(record: &ChatListRecord, chat_count: u32) -> Self {
        Self {
            id: record.id.clone(),
            name: record.name.clone(),
            color: record.color.and_then(list_color_hex),
            chat_count,
        }
    }
}

/// Paleta das etiquetas/listas do WhatsApp, na ordem dos índices do protocolo.
pub const LIST_COLORS: [&str; 20] = [
    "#ff9485", "#64c4ff", "#ffd429", "#dfaef0", "#99b6c1", "#55ccb3", "#ff9dff", "#d3a91d",
    "#6d7cce", "#d7e752", "#00d0e2", "#ffc5c7", "#93ceac", "#f74848", "#00a0f2", "#83e422",
    "#ffaf04", "#b5ebff", "#9ba6ff", "#9368cf",
];

pub fn list_color_hex(index: i32) -> Option<String> {
    usize::try_from(index)
        .ok()
        .and_then(|i| LIST_COLORS.get(i))
        .map(|hex| (*hex).to_owned())
}

/// Índice da cor mais próxima de `#rrggbb` na paleta; `None` se o texto não é uma cor.
pub fn list_color_index(hex: &str) -> Option<i32> {
    let rgb = parse_hex(hex)?;
    let distance = |other: (i32, i32, i32)| {
        let (dr, dg, db) = (rgb.0 - other.0, rgb.1 - other.1, rgb.2 - other.2);
        dr * dr + dg * dg + db * db
    };
    LIST_COLORS
        .iter()
        .enumerate()
        .filter_map(|(i, c)| Some((i, distance(parse_hex(c)?))))
        .min_by_key(|(_, d)| *d)
        .and_then(|(i, _)| i32::try_from(i).ok())
}

fn parse_hex(hex: &str) -> Option<(i32, i32, i32)> {
    let digits = hex.trim().strip_prefix('#')?;
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let part = |range: std::ops::Range<usize>| i32::from_str_radix(&digits[range], 16).ok();
    Some((part(0..2)?, part(2..4)?, part(4..6)?))
}

/// Maior nome de lista que o WhatsApp aceita.
pub const MAX_LIST_NAME: usize = 25;

/// Resultado do download das mídias de uma exportação.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FetchReport {
    /// Mídias baixadas agora, com o caminho gravado.
    pub downloaded: Vec<(MessageKey, PathBuf)>,
    pub failed: usize,
}

#[derive(Clone, Debug)]
pub enum ChatMenuCommand {
    /// Denuncia a conversa ao WhatsApp com as últimas mensagens recebidas; com `block`,
    /// bloqueia também (em grupo, sai do grupo).
    Report {
        chat: Jid,
        block: bool,
        reply: Reply<()>,
    },
    /// Encaminha, na ordem, cada mensagem para cada destino.
    Forward {
        keys: Vec<MessageKey>,
        to: Vec<Jid>,
        reply: Reply<()>,
    },
    Star {
        keys: Vec<MessageKey>,
        starred: bool,
        reply: Reply<()>,
    },
    CreateList {
        name: String,
        /// `#rrggbb`; `None` escolhe a próxima cor da paleta.
        color: Option<String>,
        reply: Reply<ChatList>,
    },
    RenameList {
        id: String,
        name: String,
        reply: Reply<()>,
    },
    DeleteList {
        id: String,
        reply: Reply<()>,
    },
    SetChatInList {
        chat: Jid,
        list_id: String,
        in_list: bool,
        reply: Reply<()>,
    },
    /// Baixa as mídias que faltam (para exportar com mídia).
    FetchMedia {
        keys: Vec<MessageKey>,
        reply: Reply<FetchReport>,
    },
    /// Participantes de grupos (JIDs de telefone quando conhecidos), sem a conta. `chat`
    /// `None` = todos os grupos de que a conta participa, numa consulta só.
    GroupMembers {
        chat: Option<Jid>,
        reply: Reply<Vec<(Jid, Vec<Jid>)>>,
    },
}

impl ChatMenuCommand {
    pub fn reject(&self, message: &str) {
        let message = message.to_owned();
        match self {
            Self::Report { reply, .. }
            | Self::Forward { reply, .. }
            | Self::Star { reply, .. }
            | Self::RenameList { reply, .. }
            | Self::DeleteList { reply, .. }
            | Self::SetChatInList { reply, .. } => {
                reply.send(Err(message));
            }
            Self::CreateList { reply, .. } => {
                reply.send(Err(message));
            }
            Self::FetchMedia { reply, .. } => {
                reply.send(Err(message));
            }
            Self::GroupMembers { reply, .. } => {
                reply.send(Err(message));
            }
        }
    }
}

/// Próximo id de lista: o WhatsApp numera as etiquetas em sequência (texto decimal);
/// ids que não são número (locais) não contam.
pub fn next_list_id<'a>(existing: impl IntoIterator<Item = &'a str>) -> String {
    let max = existing
        .into_iter()
        .filter_map(|id| id.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    (max + 1).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_status_needs_everyone() {
        let r = |d: Option<i64>, rd: Option<i64>| MessageReceipt {
            participant: String::new(),
            delivered_at: d,
            read_at: rd,
            played_at: None,
        };
        assert_eq!(group_status(&[], 3), None);
        assert_eq!(
            group_status(&[r(Some(1), Some(2))], 3),
            None,
            "um leu, faltam dois receberem"
        );
        let delivered = [r(Some(1), Some(2)), r(Some(1), None), r(Some(1), None)];
        assert_eq!(group_status(&delivered, 3), Some(MessageStatus::Delivered));
        let read = [
            r(Some(1), Some(2)),
            r(Some(1), Some(3)),
            r(Some(1), Some(4)),
        ];
        assert_eq!(group_status(&read, 3), Some(MessageStatus::Read));
        assert_eq!(group_status(&read, 0), None);
    }

    #[test]
    fn forwarded_levels() {
        let marks = |score| MessageMarks {
            starred: false,
            forward_score: score,
        };
        assert_eq!(marks(None).forwarded(), Forwarded::No);
        assert_eq!(marks(Some(0)).forwarded(), Forwarded::Once);
        assert_eq!(marks(Some(4)).forwarded(), Forwarded::Once);
        assert_eq!(marks(Some(5)).forwarded(), Forwarded::Many);
        assert_eq!(marks(Some(127)).forwarded(), Forwarded::Many);
    }

    #[test]
    fn forward_score_follows_whatsapp_web() {
        assert_eq!(next_forward_score(None), 0);
        assert_eq!(next_forward_score(Some(0)), 1);
        assert_eq!(next_forward_score(Some(3)), 4);
        assert_eq!(next_forward_score(Some(4)), 127);
        assert_eq!(next_forward_score(Some(127)), 127);
    }

    #[test]
    fn colors_round_trip_and_snap() {
        assert_eq!(list_color_hex(1).as_deref(), Some("#64c4ff"));
        assert_eq!(list_color_hex(20), None);
        assert_eq!(list_color_hex(-1), None);
        assert_eq!(list_color_index("#64c4ff"), Some(1));
        assert_eq!(list_color_index("#F74849"), Some(13));
        assert_eq!(list_color_index("azul"), None);
        assert_eq!(list_color_index("#12345"), None);
    }

    #[test]
    fn list_ids_follow_the_highest_number() {
        assert_eq!(next_list_id(["1", "7", "local-x", "3"]), "8");
        assert_eq!(next_list_id(std::iter::empty()), "1");
    }

    #[test]
    fn only_user_lists_are_shown() {
        let record = |list_type, deleted| ChatListRecord {
            id: "1".into(),
            name: "x".into(),
            color: None,
            list_type,
            deleted,
        };
        assert!(record(LIST_TYPE_CUSTOM, false).is_user_list());
        assert!(record(LIST_TYPE_NONE, false).is_user_list());
        assert!(!record(1, false).is_user_list());
        assert!(!record(LIST_TYPE_CUSTOM, true).is_user_list());
    }
}
