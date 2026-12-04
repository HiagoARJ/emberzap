//! Funções puras de texto: largura em colunas, quebra de linha, horas em pt-BR.

use chrono::{DateTime, Datelike, Duration, TimeZone};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Largura em colunas do terminal, medida por grafema como o ratatui faz ao
/// desenhar (assim um emoji com seletor de variação conta 2, não 1).
pub fn width(text: &str) -> usize {
    text.graphemes(true).map(grapheme_width).sum()
}

fn grapheme_width(grapheme: &str) -> usize {
    // O ratatui ignora caracteres de controle; tratar igual evita desalinhamento.
    if grapheme.chars().any(char::is_control) {
        0
    } else {
        grapheme.width()
    }
}

/// Corta `text` para caber em `max` colunas, terminando com "…" se cortou.
pub fn truncate(text: &str, max: usize) -> String {
    if width(text) <= max {
        return text.to_owned();
    }
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0;
    for grapheme in text.graphemes(true) {
        let w = grapheme_width(grapheme);
        if used + w > max - 1 {
            break;
        }
        out.push_str(grapheme);
        used += w;
    }
    out.push('…');
    out
}

/// Completa com espaços à direita até `cols` colunas (sem cortar).
pub fn pad_right(text: &str, cols: usize) -> String {
    let w = width(text);
    let mut out = text.to_owned();
    out.extend(std::iter::repeat_n(' ', cols.saturating_sub(w)));
    out
}

/// Quebra o texto em linhas de no máximo `max` colunas, preferindo quebrar em
/// espaços; palavras maiores que a linha são partidas por grafema. Respeita
/// as quebras de linha originais.
pub fn wrap(text: &str, max: usize) -> Vec<String> {
    let max = max.max(1);
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let paragraph = paragraph.trim_end_matches('\r');
        if paragraph.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut line = String::new();
        let mut line_w = 0;
        let mut wrapped = false;
        for word in paragraph.split_word_bounds() {
            let word_w = width(word);
            let is_space = word.chars().all(char::is_whitespace);
            if is_space && line_w == 0 && wrapped {
                // Espaços no começo de uma linha de continuação somem.
                continue;
            }
            if line_w + word_w <= max {
                line.push_str(word);
                line_w += word_w;
                continue;
            }
            wrapped = true;
            if is_space {
                // Espaço que estouraria a linha vira a própria quebra.
                lines.push(std::mem::take(&mut line).trim_end().to_owned());
                line_w = 0;
                continue;
            }
            if line_w > 0 && word_w <= max {
                lines.push(std::mem::take(&mut line).trim_end().to_owned());
                line.push_str(word);
                line_w = word_w;
                continue;
            }
            for grapheme in word.graphemes(true) {
                let w = grapheme_width(grapheme);
                if line_w + w > max && line_w > 0 {
                    lines.push(std::mem::take(&mut line));
                    line_w = 0;
                }
                line.push_str(grapheme);
                line_w += w;
            }
        }
        lines.push(line.trim_end().to_owned());
    }
    lines
}

/// Disposição do campo de digitação: linhas visuais (quebra por grafema, para
/// o cursor nunca "pular" de linha ao digitar) e posição (linha, coluna) do
/// cursor, dado como índice de byte em `text`.
pub fn layout_input(text: &str, cursor: usize, max: usize) -> (Vec<String>, (usize, usize)) {
    let max = max.max(1);
    let mut lines = vec![String::new()];
    let mut col = 0;
    let mut pos = (0, 0);
    let mut found = false;
    for (idx, grapheme) in text.grapheme_indices(true) {
        if idx == cursor {
            pos = (lines.len() - 1, col);
            found = true;
        }
        if grapheme == "\n" || grapheme == "\r\n" {
            lines.push(String::new());
            col = 0;
            continue;
        }
        let w = grapheme_width(grapheme);
        if col + w > max {
            lines.push(String::new());
            col = 0;
            if idx == cursor {
                pos = (lines.len() - 1, 0);
            }
        }
        if let Some(last) = lines.last_mut() {
            last.push_str(grapheme);
        }
        col += w;
    }
    if !found {
        if col >= max {
            lines.push(String::new());
            col = 0;
        }
        pos = (lines.len() - 1, col);
    }
    (lines, pos)
}

/// Remove acentos comuns do português e passa para minúsculas, para a busca
/// achar "joao" em "João".
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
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

const WEEKDAYS: [&str; 7] = ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"];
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

fn local<Tz: TimeZone>(ts: i64, now: &DateTime<Tz>) -> Option<DateTime<Tz>> {
    now.timezone().timestamp_opt(ts, 0).single()
}

/// Hora da última mensagem na lista de conversas: "14:05", "ontem", "qua" ou
/// "03/11/2026", como no WhatsApp em pt-BR.
pub fn list_time<Tz: TimeZone>(ts: i64, now: &DateTime<Tz>) -> String {
    if ts <= 0 {
        return String::new();
    }
    let Some(at) = local(ts, now) else {
        return String::new();
    };
    let today = now.date_naive();
    let day = at.date_naive();
    if day == today {
        at.naive_local().format("%H:%M").to_string()
    } else if Some(day) == today.pred_opt() {
        "ontem".to_owned()
    } else if day < today && today - day < Duration::days(7) {
        WEEKDAYS[day.weekday().num_days_from_monday() as usize].to_owned()
    } else {
        at.naive_local().format("%d/%m/%Y").to_string()
    }
}

/// Hora curta de uma mensagem ("14:05").
pub fn message_time<Tz: TimeZone>(ts: i64, now: &DateTime<Tz>) -> String {
    local(ts, now).map_or_else(String::new, |at| {
        at.naive_local().format("%H:%M").to_string()
    })
}

/// Separador de dia na conversa: "hoje", "ontem" ou "12 de novembro de 2026".
pub fn day_label<Tz: TimeZone>(ts: i64, now: &DateTime<Tz>) -> String {
    let Some(at) = local(ts, now) else {
        return String::new();
    };
    let today = now.date_naive();
    let day = at.date_naive();
    if day == today {
        "hoje".to_owned()
    } else if Some(day) == today.pred_opt() {
        "ontem".to_owned()
    } else {
        format!(
            "{} de {} de {}",
            day.day(),
            MONTHS[day.month0() as usize],
            day.year()
        )
    }
}

/// Dia local de um timestamp, para saber onde pôr separadores.
pub fn day_key<Tz: TimeZone>(ts: i64, now: &DateTime<Tz>) -> Option<chrono::NaiveDate> {
    local(ts, now).map(|at| at.date_naive())
}

/// Tamanho de arquivo com vírgula decimal ("1,5 MB").
pub fn file_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit]).replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn brt() -> FixedOffset {
        FixedOffset::west_opt(3 * 3600).expect("fuso válido")
    }

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<FixedOffset> {
        brt()
            .with_ymd_and_hms(y, m, d, h, min, 0)
            .single()
            .expect("data válida")
    }

    #[test]
    fn emoji_counts_two_columns() {
        assert_eq!(width("👍"), 2);
        assert_eq!(width("❤️"), 2);
        assert_eq!(width("olá"), 3);
        assert_eq!(width("a😂b"), 4);
    }

    #[test]
    fn wrap_respects_emoji_width() {
        let lines = wrap("😂😂😂😂😂", 4);
        assert_eq!(lines, vec!["😂😂", "😂😂", "😂"]);
        for line in &lines {
            assert!(width(line) <= 4);
        }
    }

    #[test]
    fn wrap_prefers_spaces() {
        assert_eq!(
            wrap("bom dia pessoal 👋 tudo bem?", 10),
            vec!["bom dia", "pessoal 👋", "tudo bem?"]
        );
    }

    #[test]
    fn wrap_splits_long_words_and_keeps_newlines() {
        assert_eq!(wrap("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
        assert_eq!(wrap("a\n\nb", 10), vec!["a", "", "b"]);
    }

    #[test]
    fn wrap_never_puts_emoji_past_border() {
        // 3 colunas: "ab" + emoji (2) não cabe, o emoji desce inteiro.
        assert_eq!(wrap("ab👍", 3), vec!["ab", "👍"]);
    }

    #[test]
    fn truncate_adds_ellipsis() {
        assert_eq!(truncate("Maria Eduarda", 6), "Maria…");
        assert_eq!(truncate("👍👍👍", 4), "👍…");
        assert_eq!(truncate("curto", 10), "curto");
    }

    #[test]
    fn input_cursor_position() {
        let text = "olá\nmundo";
        let (lines, pos) = layout_input(text, text.len(), 10);
        assert_eq!(lines, vec!["olá", "mundo"]);
        assert_eq!(pos, (1, 5));
        let (_, pos) = layout_input(text, 0, 10);
        assert_eq!(pos, (0, 0));
        let (lines, pos) = layout_input("abcd", 4, 4);
        assert_eq!(lines, vec!["abcd", ""]);
        assert_eq!(pos, (1, 0));
        let (lines, pos) = layout_input("ab👍", 2, 3);
        assert_eq!(lines, vec!["ab", "👍"]);
        assert_eq!(pos, (1, 0));
    }

    #[test]
    fn fold_removes_accents() {
        assert_eq!(fold("João Ângelo"), "joao angelo");
        assert!(fold("Família Conceição").contains("familia"));
    }

    #[test]
    fn list_time_formats() {
        let now = at(2026, 11, 18, 15, 0); // quarta-feira
        let ts = |d: DateTime<FixedOffset>| d.timestamp();
        assert_eq!(list_time(ts(at(2026, 11, 18, 9, 7)), &now), "09:07");
        assert_eq!(list_time(ts(at(2026, 11, 17, 23, 59)), &now), "ontem");
        assert_eq!(list_time(ts(at(2026, 11, 14, 10, 0)), &now), "sáb");
        assert_eq!(list_time(ts(at(2026, 11, 3, 10, 0)), &now), "03/11/2026");
        assert_eq!(list_time(0, &now), "");
    }

    #[test]
    fn day_labels() {
        let now = at(2026, 11, 18, 15, 0);
        assert_eq!(day_label(at(2026, 11, 18, 1, 0).timestamp(), &now), "hoje");
        assert_eq!(day_label(at(2026, 11, 17, 1, 0).timestamp(), &now), "ontem");
        assert_eq!(
            day_label(at(2026, 3, 2, 1, 0).timestamp(), &now),
            "2 de março de 2026"
        );
        assert_eq!(
            message_time(at(2026, 3, 2, 8, 5).timestamp(), &now),
            "08:05"
        );
    }

    #[test]
    fn file_sizes() {
        assert_eq!(file_size(512), "512 B");
        assert_eq!(file_size(1536), "1,5 KB");
        assert_eq!(file_size(5 * 1024 * 1024), "5,0 MB");
    }
}
