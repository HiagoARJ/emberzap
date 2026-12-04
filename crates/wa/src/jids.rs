//! Normalização de JIDs: sem sufixo de dispositivo e, quando o número é
//! conhecido, `@lid` trocado pelo JID de telefone, para a mesma pessoa não
//! virar duas conversas.

use std::collections::HashMap;

use whatsapp_rust::{Client, Jid, Server};

/// Interpreta um JID textual e tira dispositivo/agente.
pub(crate) fn parse_bare(raw: &str) -> Option<Jid> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    raw.parse::<Jid>().ok().map(Jid::into_non_ad)
}

fn strip_device(raw: &str) -> String {
    match raw.split_once('@') {
        Some((user, server)) => {
            let user = user.split_once(':').map_or(user, |(u, _)| u);
            format!("{user}@{server}")
        }
        None => raw.to_owned(),
    }
}

fn is_lid_family(jid: &Jid) -> bool {
    matches!(jid.server, Server::Lid | Server::HostedLid)
}

fn is_pn_family(jid: &Jid) -> bool {
    matches!(jid.server, Server::Pn | Server::Hosted | Server::Legacy)
}

/// Mapa LID → telefone usado durante o tratamento de um evento ou lote.
#[derive(Default, Debug, Clone)]
pub(crate) struct LidMap {
    /// usuário do LID → usuário do telefone
    pn_by_lid: HashMap<String, String>,
}

impl LidMap {
    /// Registra um par conhecido (ex.: `sender` em LID e `sender_alt` em PN).
    pub(crate) fn learn_pair(&mut self, a: &Jid, b: &Jid) {
        let (lid, pn) = if is_lid_family(a) && is_pn_family(b) {
            (a, b)
        } else if is_lid_family(b) && is_pn_family(a) {
            (b, a)
        } else {
            return;
        };
        self.pn_by_lid
            .insert(lid.user_base().to_owned(), pn.user_base().to_owned());
    }

    pub(crate) fn learn_users(&mut self, lid_user: &str, pn_user: &str) {
        if !lid_user.is_empty() && !pn_user.is_empty() {
            self.pn_by_lid
                .insert(lid_user.to_owned(), pn_user.to_owned());
        }
    }

    /// Consulta o mapeamento da biblioteca (cache + banco da sessão) para os
    /// LIDs ainda desconhecidos.
    pub(crate) async fn resolve(&mut self, client: &Client, jids: &[&Jid]) {
        // Só os usuários, para a future não segurar referências genéricas.
        let mut pending: Vec<String> = jids
            .iter()
            .filter(|jid| is_lid_family(jid))
            .map(|jid| jid.user_base().to_owned())
            .filter(|user| !self.pn_by_lid.contains_key(user))
            .collect();
        pending.sort();
        pending.dedup();
        for user in pending {
            let lookup = Jid::lid(user.as_str());
            match client.get_lid_pn_entry(&lookup).await {
                Ok(Some(entry)) => self.learn_users(&user, &entry.phone_number),
                Ok(None) => {}
                Err(e) => log::debug!("falha ao consultar mapeamento LID: {e}"),
            }
        }
    }

    /// Como [`resolve`](Self::resolve), para JIDs textuais.
    pub(crate) async fn resolve_strs(&mut self, client: &Client, raws: &[&str]) {
        let jids: Vec<Jid> = raws.iter().filter_map(|raw| parse_bare(raw)).collect();
        let refs: Vec<&Jid> = jids.iter().collect();
        self.resolve(client, &refs).await;
    }

    /// Pares conhecidos como JIDs textuais `(…@lid, …@s.whatsapp.net)`, para
    /// juntar conversas que foram gravadas antes de o número ser conhecido.
    pub(crate) fn chat_pairs(&self) -> impl Iterator<Item = (String, String)> + '_ {
        self.pn_by_lid.iter().map(|(lid, pn)| {
            (
                Jid::lid(lid.as_str()).to_non_ad_string(),
                Jid::pn(pn.as_str()).to_non_ad_string(),
            )
        })
    }

    /// JID normalizado para gravar no armazenamento.
    pub(crate) fn normalize(&self, jid: &Jid) -> String {
        if is_lid_family(jid)
            && let Some(pn) = self.pn_by_lid.get(jid.user_base())
        {
            return Jid::pn(pn.as_str()).to_non_ad_string();
        }
        if jid.server == Server::Legacy {
            return Jid::pn(jid.user_base()).to_non_ad_string();
        }
        jid.to_non_ad_string()
    }

    pub(crate) fn normalize_str(&self, raw: &str) -> String {
        match parse_bare(raw) {
            Some(jid) => self.normalize(&jid),
            None => strip_device(raw),
        }
    }
}

/// JIDs da própria conta (telefone e LID), sem dispositivo.
#[derive(Clone, Debug, Default)]
pub(crate) struct OwnIds {
    pub pn: Option<Jid>,
    pub lid: Option<Jid>,
}

impl OwnIds {
    pub(crate) fn from_client(client: &Client) -> Self {
        Self {
            pn: client.pn().map(Jid::into_non_ad),
            lid: client.lid().map(Jid::into_non_ad),
        }
    }

    pub(crate) fn is_me(&self, raw: &str) -> bool {
        let Some(jid) = parse_bare(raw) else {
            return false;
        };
        let user = jid.user_base();
        self.pn
            .as_ref()
            .is_some_and(|pn| pn.user_base() == user && is_pn_family(&jid))
            || self
                .lid
                .as_ref()
                .is_some_and(|lid| lid.user_base() == user && is_lid_family(&jid))
    }

    /// JID de telefone da conta, para `Message.sender` quando `from_me`.
    pub(crate) fn me_string(&self) -> String {
        self.pn
            .as_ref()
            .or(self.lid.as_ref())
            .map(Jid::to_non_ad_string)
            .unwrap_or_default()
    }

    /// Ensina ao mapa o par da própria conta.
    pub(crate) fn teach(&self, map: &mut LidMap) {
        if let (Some(pn), Some(lid)) = (&self.pn, &self.lid) {
            map.learn_pair(lid, pn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_device_suffix() {
        let map = LidMap::default();
        assert_eq!(
            map.normalize_str("5511999999999:12@s.whatsapp.net"),
            "5511999999999@s.whatsapp.net"
        );
        assert_eq!(map.normalize_str("123456789:3@lid"), "123456789@lid");
        assert_eq!(
            map.normalize_str("120363000000000001@g.us"),
            "120363000000000001@g.us"
        );
        assert_eq!(
            map.normalize_str("5511999999999@c.us"),
            "5511999999999@s.whatsapp.net"
        );
        assert_eq!(strip_device("abc:1@weird"), "abc@weird");
    }

    #[test]
    fn lid_normalized_when_known() {
        let mut map = LidMap::default();
        let lid: Jid = "100000000000001:5@lid".parse().expect("lid");
        let pn: Jid = "5511999999999@s.whatsapp.net".parse().expect("pn");
        assert_eq!(map.normalize(&lid), "100000000000001@lid");
        map.learn_pair(&lid, &pn);
        assert_eq!(map.normalize(&lid), "5511999999999@s.whatsapp.net");
        assert_eq!(
            map.normalize_str("100000000000001@lid"),
            "5511999999999@s.whatsapp.net"
        );
        // Grupo nunca é afetado.
        assert_eq!(
            map.normalize_str("120363000000000001@g.us"),
            "120363000000000001@g.us"
        );
        let pairs: Vec<(String, String)> = map.chat_pairs().collect();
        assert_eq!(
            pairs,
            [(
                "100000000000001@lid".to_owned(),
                "5511999999999@s.whatsapp.net".to_owned()
            )]
        );
    }

    #[test]
    fn own_ids_match_both_namespaces() {
        let own = OwnIds {
            pn: Some(Jid::pn("5511999999999")),
            lid: Some(Jid::lid("100000000000001")),
        };
        assert!(own.is_me("5511999999999:3@s.whatsapp.net"));
        assert!(own.is_me("100000000000001@lid"));
        assert!(!own.is_me("5511888888888@s.whatsapp.net"));
        assert_eq!(own.me_string(), "5511999999999@s.whatsapp.net");
    }
}
