//! Linhas da lista: separadores de dia e mensagens agrupadas por remetente.

use chrono::NaiveDate;
use emberzap_core::{Message, MessageContent};

use super::labels;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Day(String),
    Message {
        index: usize,
        /// Primeira de uma sequência do mesmo remetente: ganha o "rabinho",
        /// mais espaço acima e, em grupos, o nome de quem enviou.
        first_of_run: bool,
    },
}

pub fn build<'a>(messages: impl IntoIterator<Item = &'a Message>, today: NaiveDate) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut last_day: Option<NaiveDate> = None;
    let mut previous: Option<&Message> = None;

    for (index, message) in messages.into_iter().enumerate() {
        let day = labels::local_day(message.timestamp);
        let new_day = day.is_some() && day != last_day;
        if new_day && let Some(day) = day {
            rows.push(Row::Day(labels::day_label(day, today)));
            last_day = Some(day);
        }
        let first_of_run = new_day
            || previous.is_none_or(|prev| {
                is_system(prev)
                    || prev.key.from_me != message.key.from_me
                    || (!message.key.from_me && prev.sender != message.sender)
            });
        rows.push(Row::Message {
            index,
            first_of_run,
        });
        previous = Some(message);
    }
    rows
}

pub fn is_system(message: &Message) -> bool {
    matches!(message.content, MessageContent::System(_))
}

#[cfg(test)]
mod tests {
    use chrono::{Local, TimeZone};
    use emberzap_core::{MessageKey, MessageStatus};

    use super::*;

    fn msg(id: &str, sender: &str, from_me: bool, day: u32, content: MessageContent) -> Message {
        Message {
            key: MessageKey {
                chat: "g@g.us".into(),
                id: id.into(),
                from_me,
            },
            sender: sender.into(),
            sender_name: None,
            timestamp: Local
                .with_ymd_and_hms(2026, 11, day, 12, 0, 0)
                .unwrap()
                .timestamp(),
            content,
            status: MessageStatus::Sent,
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        }
    }

    fn text(t: &str) -> MessageContent {
        MessageContent::Text(t.into())
    }

    #[test]
    fn days_and_runs() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let messages = vec![
            msg("1", "a", false, 17, text("oi")),
            msg("2", "a", false, 17, text("tudo bem?")),
            msg("3", "b", false, 17, text("opa")),
            msg("4", "me", true, 18, text("bom dia")),
            msg("5", "me", true, 18, text("…")),
            msg(
                "6",
                "x",
                false,
                18,
                MessageContent::System("Ana entrou".into()),
            ),
            msg("7", "me", true, 18, text("oi Ana")),
        ];
        let rows = build(&messages, today);
        let m = |index, first_of_run| Row::Message {
            index,
            first_of_run,
        };
        assert_eq!(
            rows,
            vec![
                Row::Day("Ontem".into()),
                m(0, true),
                m(1, false),
                m(2, true),
                Row::Day("Hoje".into()),
                m(3, true),
                m(4, false),
                m(5, true),
                m(6, true),
            ]
        );
    }
}
