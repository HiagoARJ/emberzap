//! Interpretação do argumento `<CONVERSA>`: JID, número ou parte do nome.

use std::collections::BTreeMap;

use anyhow::{Result, bail};
use ferrozap_core::{ChatKind, ChatStore, Jid, jid_user};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedChat {
    pub jid: Jid,
    pub name: String,
    /// `false` quando a conversa ainda não existe no banco local (só é
    /// aceitável para envio a um número novo).
    pub known: bool,
}

const MAX_LISTED: usize = 15;

pub fn resolve_chat(store: &dyn ChatStore, query: &str) -> Result<ResolvedChat> {
    let query = query.trim();
    if query.is_empty() {
        bail!("informe a conversa: JID, número ou parte do nome");
    }

    if query.contains('@') {
        let known = store.get_chat(query)?.is_some();
        return Ok(ResolvedChat {
            jid: query.to_owned(),
            name: store.display_name(query),
            known,
        });
    }

    if let Some(digits) = phone_digits(query) {
        return resolve_number(store, &digits);
    }

    resolve_name(store, query)
}

/// Exige que a conversa já exista no banco (comandos só-leitura).
pub fn resolve_existing(store: &dyn ChatStore, query: &str) -> Result<ResolvedChat> {
    let chat = resolve_chat(store, query)?;
    if !chat.known {
        bail!(
            "a conversa {} não existe no banco local (nenhuma mensagem sincronizada)",
            chat.jid
        );
    }
    Ok(chat)
}

/// Dígitos de um número de telefone, aceitando `+`, espaços, traços,
/// parênteses e pontos. `None` se não parecer um número.
fn phone_digits(query: &str) -> Option<String> {
    let mut digits = String::new();
    for c in query.chars() {
        match c {
            '0'..='9' => digits.push(c),
            '+' | ' ' | '-' | '(' | ')' | '.' => {}
            _ => return None,
        }
    }
    // Números curtos podem ser parte de um nome ("Turma 2024").
    (digits.len() >= 8).then_some(digits)
}

/// Celulares brasileiros antigos ficaram registrados sem o nono dígito, então
/// o JID pode ter um dígito a menos (ou a mais) que o número digitado.
fn brazil_variant(digits: &str) -> Option<String> {
    if !digits.starts_with("55") {
        return None;
    }
    match digits.len() {
        13 if digits.as_bytes()[4] == b'9' => Some(format!("{}{}", &digits[..4], &digits[5..])),
        12 => Some(format!("{}9{}", &digits[..4], &digits[4..])),
        _ => None,
    }
}

fn resolve_number(store: &dyn ChatStore, digits: &str) -> Result<ResolvedChat> {
    let chats = store.list_chats()?;
    let contacts = store.list_contacts()?;
    let mut tries = vec![digits.to_owned()];
    tries.extend(brazil_variant(digits));

    for user in &tries {
        let found = chats
            .iter()
            .filter(|c| c.kind == ChatKind::Direct)
            .map(|c| c.jid.as_str())
            .chain(contacts.iter().map(|c| c.jid.as_str()))
            .find(|jid| jid_user(jid) == user);
        if let Some(jid) = found {
            return Ok(ResolvedChat {
                jid: jid.to_owned(),
                name: store.display_name(jid),
                known: chats.iter().any(|c| c.jid == jid),
            });
        }
    }

    let jid = format!("{digits}@s.whatsapp.net");
    Ok(ResolvedChat {
        name: store.display_name(&jid),
        jid,
        known: false,
    })
}

fn resolve_name(store: &dyn ChatStore, query: &str) -> Result<ResolvedChat> {
    let needle = fold(query);
    let chats = store.list_chats()?;
    let contacts = store.list_contacts()?;

    // jid -> (nome exibido, nomes alternativos, existe como conversa)
    let mut candidates: BTreeMap<String, (String, Vec<String>, bool)> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    for chat in &chats {
        let mut names = vec![store.display_name(&chat.jid)];
        names.extend(chat.name.clone());
        order.push(chat.jid.clone());
        candidates.insert(chat.jid.clone(), (names[0].clone(), names, true));
    }
    for contact in &contacts {
        let extra = contact.name.iter().chain(contact.push_name.iter()).cloned();
        match candidates.get_mut(&contact.jid) {
            Some((_, names, _)) => names.extend(extra),
            None => {
                let mut names = vec![store.display_name(&contact.jid)];
                names.extend(extra);
                order.push(contact.jid.clone());
                candidates.insert(contact.jid.clone(), (names[0].clone(), names, false));
            }
        }
    }

    let mut matches = Vec::new();
    let mut exact = Vec::new();
    for jid in &order {
        let Some((display, names, known)) = candidates.get(jid) else {
            continue;
        };
        let folded: Vec<String> = names.iter().map(|n| fold(n)).collect();
        if folded.iter().any(|n| n.contains(&needle)) {
            let found = ResolvedChat {
                jid: jid.clone(),
                name: display.clone(),
                known: *known,
            };
            if folded.contains(&needle) {
                exact.push(found.clone());
            }
            matches.push(found);
        }
    }

    if exact.len() == 1 {
        return Ok(exact.remove(0));
    }
    match matches.len() {
        0 => bail!("nenhuma conversa ou contato corresponde a \"{query}\""),
        1 => Ok(matches.remove(0)),
        n => {
            let mut text = format!(
                "\"{query}\" é ambíguo: {n} conversas correspondem. Use o JID ou um nome mais específico:"
            );
            for m in matches.iter().take(MAX_LISTED) {
                text.push_str(&format!("\n  {}  <{}>", m.name, m.jid));
            }
            if n > MAX_LISTED {
                text.push_str(&format!("\n  … e mais {}", n - MAX_LISTED));
            }
            bail!(text)
        }
    }
}

/// Minúsculas e sem acentos, para "joao" achar "João".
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{MemStore, contact, text_message};

    fn store() -> MemStore {
        let store = MemStore::default();
        store.add_chat("5511988887777@s.whatsapp.net", None);
        store.add_chat("551133334444@s.whatsapp.net", None);
        store.add_chat("120363000000000001@g.us", Some("Família Araújo"));
        store.add_chat("120363000000000002@g.us", Some("Família Silva"));
        store.add_chat("5521977776666@s.whatsapp.net", None);
        store.add_chat("5521955554444@s.whatsapp.net", None);
        store.add_chat("5521944443333@s.whatsapp.net", None);
        store
            .upsert_contact(&contact(
                "5511988887777@s.whatsapp.net",
                Some("João Pedro"),
                None,
            ))
            .unwrap();
        store
            .upsert_contact(&contact("5521977776666@s.whatsapp.net", Some("Ana"), None))
            .unwrap();
        store
            .upsert_contact(&contact(
                "5521955554444@s.whatsapp.net",
                Some("Ana Paula"),
                None,
            ))
            .unwrap();
        store
            .upsert_contact(&contact(
                "5521944443333@s.whatsapp.net",
                None,
                Some("Mariana"),
            ))
            .unwrap();
        // Contato sem conversa ainda.
        store
            .upsert_contact(&contact(
                "5531922221111@s.whatsapp.net",
                Some("Zé Carlos"),
                None,
            ))
            .unwrap();
        store
            .upsert_message(&text_message(
                "551133334444@s.whatsapp.net",
                "a",
                false,
                10,
                "oi",
            ))
            .unwrap();
        store
    }

    #[test]
    fn jid_is_used_as_is() {
        let s = store();
        let r = resolve_chat(&s, "120363000000000001@g.us").unwrap();
        assert_eq!(r.jid, "120363000000000001@g.us");
        assert_eq!(r.name, "Família Araújo");
        assert!(r.known);
        let r = resolve_chat(&s, "999@s.whatsapp.net").unwrap();
        assert!(!r.known);
    }

    #[test]
    fn number_matches_chat_with_formatting() {
        let s = store();
        let r = resolve_chat(&s, "+55 (11) 98888-7777").unwrap();
        assert_eq!(r.jid, "5511988887777@s.whatsapp.net");
        assert_eq!(r.name, "João Pedro");
    }

    #[test]
    fn number_handles_brazilian_ninth_digit() {
        let s = store();
        // Digitado com o nono dígito; o JID antigo não tem.
        let r = resolve_chat(&s, "5511933334444").unwrap();
        assert_eq!(r.jid, "551133334444@s.whatsapp.net");
        assert!(r.known);
    }

    #[test]
    fn unknown_number_becomes_new_jid() {
        let s = store();
        let r = resolve_chat(&s, "5541911112222").unwrap();
        assert_eq!(r.jid, "5541911112222@s.whatsapp.net");
        assert!(!r.known);
        assert!(resolve_existing(&s, "5541911112222").is_err());
    }

    #[test]
    fn partial_name_ignores_case_and_accents() {
        let s = store();
        let r = resolve_chat(&s, "joao").unwrap();
        assert_eq!(r.jid, "5511988887777@s.whatsapp.net");
        let r = resolve_chat(&s, "ARAUJO").unwrap();
        assert_eq!(r.jid, "120363000000000001@g.us");
    }

    #[test]
    fn exact_name_wins_over_partial_matches() {
        let s = store();
        // "ana" aparece em Ana, Ana Paula e Mariana, mas só um é exato.
        let r = resolve_chat(&s, "Ana").unwrap();
        assert_eq!(r.jid, "5521977776666@s.whatsapp.net");
    }

    #[test]
    fn ambiguous_name_lists_candidates() {
        let s = store();
        let err = resolve_chat(&s, "família").unwrap_err().to_string();
        assert!(err.contains("ambíguo"), "{err}");
        assert!(
            err.contains("Família Araújo  <120363000000000001@g.us>"),
            "{err}"
        );
        assert!(
            err.contains("Família Silva  <120363000000000002@g.us>"),
            "{err}"
        );
    }

    #[test]
    fn contact_without_chat_is_found_but_not_known() {
        let s = store();
        let r = resolve_chat(&s, "zé").unwrap();
        assert_eq!(r.jid, "5531922221111@s.whatsapp.net");
        assert!(!r.known);
    }

    #[test]
    fn no_match_is_an_error() {
        let s = store();
        let err = resolve_chat(&s, "ninguém").unwrap_err().to_string();
        assert!(err.contains("nenhuma conversa"), "{err}");
    }
}
