//! Formatação de datas em pt-BR e normalização de texto para busca.

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone};

/// Hora da última mensagem como na lista de conversas do WhatsApp:
/// "14:05" hoje, "Ontem", o dia da semana nos últimos 7 dias, senão a data.
pub fn chat_time(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let Some(when) = local(ts) else {
        return String::new();
    };
    relative(when, Local::now())
}

fn local(ts: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(ts, 0).single()
}

fn relative(when: DateTime<Local>, now: DateTime<Local>) -> String {
    let today = now.date_naive();
    let day = when.date_naive();
    let days_ago = today.signed_duration_since(day).num_days();
    match days_ago {
        ..=0 => when.format("%H:%M").to_string(),
        1 => "Ontem".to_owned(),
        2..=6 => weekday(day).to_owned(),
        _ => day.format("%d/%m/%Y").to_string(),
    }
}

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

/// Minúsculas sem acentos, para a busca achar "joao" em "João".
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

pub fn now_unix() -> i64 {
    Local::now().timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_dates() {
        let now = Local.with_ymd_and_hms(2026, 11, 18, 15, 0, 0).unwrap();
        let at = |d, h| Local.with_ymd_and_hms(2026, 11, d, h, 7, 0).unwrap();
        assert_eq!(relative(at(18, 9), now), "09:07");
        assert_eq!(relative(at(17, 23), now), "Ontem");
        assert_eq!(relative(at(14, 10), now), "sábado");
        assert_eq!(relative(at(2, 10), now), "02/11/2026");
    }

    #[test]
    fn folding() {
        assert_eq!(fold("João Ação"), "joao acao");
    }
}
