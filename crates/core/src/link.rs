//! Prévia de link de uma mensagem de texto ("cartão" com imagem, título, descrição e domínio),
//! como o WhatsApp mostra. Os dados vêm na própria mensagem (`ExtendedTextMessage`); a imagem
//! grande fica no CDN e é baixada quando a mensagem aparece na tela.

use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkPreview {
    /// O link como apareceu no texto (ou o endereço canônico).
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    /// JPEG pequeno embutido na mensagem.
    pub thumbnail: Option<Vec<u8>>,
    /// Dados para baixar a imagem grande do CDN (o `ExtendedTextMessage` sem o texto,
    /// serializado pelo backend); vazio = o link não tem imagem grande.
    pub hq: Vec<u8>,
    /// Imagem grande já baixada.
    pub hq_path: Option<PathBuf>,
}

impl LinkPreview {
    /// O WhatsApp desenha o cartão grande (imagem em cima) quando há imagem grande.
    pub fn is_large(&self) -> bool {
        !self.hq.is_empty() || self.hq_path.is_some()
    }
}

/// Domínio para o rodapé do cartão: `https://go.promozone.ai/x` → `go.promozone.ai`.
pub fn link_domain(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let host = host.split(':').next().unwrap_or(host);
    host.trim_start_matches("www.").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_of_common_links() {
        assert_eq!(
            link_domain("https://go.promozone.ai/mercadolivre/nHNeq0"),
            "go.promozone.ai"
        );
        assert_eq!(
            link_domain("http://www.Exemplo.com.br:8080/a?b#c"),
            "exemplo.com.br"
        );
        assert_eq!(link_domain("exemplo.com/x"), "exemplo.com");
        assert_eq!(link_domain("https://user@host.io"), "host.io");
    }
}
