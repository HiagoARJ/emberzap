//! Formatação compartilhada: datas, nomes, rótulos e a forma JSON dos dados (de
//! `emberzap-export`, a mesma do app), mais o que só a CLI usa.

pub use emberzap_export::render::{
    ChatJson, ContactCardJson, LocationJson, MediaJson, MessageJson, QuotedJson, ReactionJson,
    Zone, chat_kind_code, media_kind_code, sender_label, status_code, status_label,
};

/// Corta em `max` caracteres (não bytes) e acrescenta reticências.
pub fn truncate(text: &str, max: usize) -> String {
    let mut chars = text.chars();
    let head: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_counts_chars() {
        assert_eq!(truncate("ação", 3), "açã…");
        assert_eq!(truncate("oi", 3), "oi");
    }
}
