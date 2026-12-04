//! Rótulos em pt-BR: datas, horas, tamanhos, durações e reações agrupadas.

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone};
use ferrozap_core::{Jid, Reaction};

pub fn local(ts: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(ts, 0).single()
}

pub fn local_day(ts: i64) -> Option<NaiveDate> {
    local(ts).map(|when| when.date_naive())
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// "14:05" no fuso local.
pub fn time_hm(ts: i64) -> String {
    local(ts)
        .map(|when| when.format("%H:%M").to_string())
        .unwrap_or_default()
}

/// Separador de dia da conversa: "Hoje", "Ontem", o dia da semana na última
/// semana e, antes disso, "3 de novembro" (ou com o ano, se for outro).
pub fn day_label(day: NaiveDate, today: NaiveDate) -> String {
    let days_ago = today.signed_duration_since(day).num_days();
    match days_ago {
        ..=-1 => full_date(day, today),
        0 => "Hoje".to_owned(),
        1 => "Ontem".to_owned(),
        2..=6 => capitalize(weekday(day)),
        _ => full_date(day, today),
    }
}

fn full_date(day: NaiveDate, today: NaiveDate) -> String {
    let month = MONTHS[day.month0() as usize];
    if day.year() == today.year() {
        format!("{} de {month}", day.day())
    } else {
        format!("{} de {month} de {}", day.day(), day.year())
    }
}

const MONTHS: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];

fn weekday(day: NaiveDate) -> &'static str {
    match day.weekday() {
        chrono::Weekday::Mon => "segunda-feira",
        chrono::Weekday::Tue => "terça-feira",
        chrono::Weekday::Wed => "quarta-feira",
        chrono::Weekday::Thu => "quinta-feira",
        chrono::Weekday::Fri => "sexta-feira",
        chrono::Weekday::Sat => "sábado",
        chrono::Weekday::Sun => "domingo",
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Subtítulo de presença: "online" ou "visto por último hoje às 14:05".
pub fn presence_label(
    online: bool,
    last_seen: Option<i64>,
    now: DateTime<Local>,
) -> Option<String> {
    if online {
        return Some("online".to_owned());
    }
    let when = local(last_seen?)?;
    let today = now.date_naive();
    let day = when.date_naive();
    let hm = when.format("%H:%M");
    let text = match today.signed_duration_since(day).num_days() {
        0 => format!("visto por último hoje às {hm}"),
        1 => format!("visto por último ontem às {hm}"),
        _ => format!("visto por último em {} às {hm}", day.format("%d/%m/%Y")),
    };
    Some(text)
}

/// "1,5 MB", "820 KB", "12 B" — vírgula decimal como no Brasil.
pub fn file_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let text = if value >= 100.0 || unit == 0 {
        format!("{}", value.round() as u64)
    } else {
        format!("{value:.1}").replace('.', ",")
    };
    format!("{text} {}", UNITS[unit])
}

/// "0:07", "12:30", "1:02:03".
pub fn duration(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReactionGroup {
    pub emoji: String,
    pub senders: Vec<Jid>,
}

/// Agrupa por emoji, do mais usado para o menos; empate fica com quem
/// apareceu primeiro.
pub fn group_reactions(reactions: &[Reaction]) -> Vec<ReactionGroup> {
    let mut sorted: Vec<&Reaction> = reactions.iter().filter(|r| !r.emoji.is_empty()).collect();
    sorted.sort_by_key(|r| r.ts);
    let mut groups: Vec<ReactionGroup> = Vec::new();
    for reaction in sorted {
        match groups.iter_mut().find(|g| g.emoji == reaction.emoji) {
            Some(group) => group.senders.push(reaction.sender.clone()),
            None => groups.push(ReactionGroup {
                emoji: reaction.emoji.clone(),
                senders: vec![reaction.sender.clone()],
            }),
        }
    }
    // A ordenação é estável, então o empate mantém a ordem de chegada.
    groups.sort_by_key(|g| std::cmp::Reverse(g.senders.len()));
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn day_labels() {
        let today = d(2026, 11, 18);
        assert_eq!(day_label(d(2026, 11, 18), today), "Hoje");
        assert_eq!(day_label(d(2026, 11, 17), today), "Ontem");
        assert_eq!(day_label(d(2026, 11, 14), today), "Sábado");
        assert_eq!(day_label(d(2026, 11, 16), today), "Segunda-feira");
        assert_eq!(day_label(d(2026, 11, 3), today), "3 de novembro");
        assert_eq!(day_label(d(2025, 3, 9), today), "9 de março de 2025");
        assert_eq!(day_label(d(2026, 12, 1), today), "1 de dezembro");
    }

    #[test]
    fn presence_labels() {
        let now = Local.with_ymd_and_hms(2026, 11, 18, 15, 0, 0).unwrap();
        let ts = |d, h| {
            Local
                .with_ymd_and_hms(2026, 11, d, h, 5, 0)
                .unwrap()
                .timestamp()
        };
        assert_eq!(presence_label(true, None, now).as_deref(), Some("online"));
        assert_eq!(presence_label(false, None, now), None);
        assert_eq!(
            presence_label(false, Some(ts(18, 9)), now).as_deref(),
            Some("visto por último hoje às 09:05")
        );
        assert_eq!(
            presence_label(false, Some(ts(17, 22)), now).as_deref(),
            Some("visto por último ontem às 22:05")
        );
        assert_eq!(
            presence_label(false, Some(ts(2, 8)), now).as_deref(),
            Some("visto por último em 02/11/2026 às 08:05")
        );
    }

    #[test]
    fn sizes() {
        assert_eq!(file_size(12), "12 B");
        assert_eq!(file_size(2048), "2 KB");
        assert_eq!(file_size(1_572_864), "1,5 MB");
        assert_eq!(file_size(150 * 1024 * 1024), "150 MB");
        assert_eq!(file_size(3 * 1024 * 1024 * 1024), "3,0 GB");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(7), "0:07");
        assert_eq!(duration(750), "12:30");
        assert_eq!(duration(3723), "1:02:03");
    }

    #[test]
    fn reaction_groups() {
        let r = |sender: &str, emoji: &str, ts| Reaction {
            sender: sender.to_owned(),
            emoji: emoji.to_owned(),
            ts,
        };
        let groups = group_reactions(&[
            r("a", "❤️", 1),
            r("b", "👍", 2),
            r("c", "👍", 3),
            r("d", "", 4),
            r("e", "😂", 5),
        ]);
        assert_eq!(
            groups,
            vec![
                ReactionGroup {
                    emoji: "👍".into(),
                    senders: vec!["b".into(), "c".into()]
                },
                ReactionGroup {
                    emoji: "❤️".into(),
                    senders: vec!["a".into()]
                },
                ReactionGroup {
                    emoji: "😂".into(),
                    senders: vec!["e".into()]
                },
            ]
        );
    }
}
