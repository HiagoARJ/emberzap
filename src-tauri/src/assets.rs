//! Arquivos do disco que o WebView pode carregar (fotos, avatares, mídia baixada, anexos).
//!
//! As URLs são as do protocolo de assets do Tauri, iguais às que `convertFileSrc` geraria
//! (`http://asset.localhost/<caminho com encodeURIComponent>` no Windows). O escopo começa
//! vazio no `tauri.conf.json` e é aberto aqui, em tempo de execução, só para:
//!
//! - `<raiz>/media` e `<raiz>/avatars` (onde o backend grava downloads e fotos de perfil;
//!   no modo demonstração a raiz é `data_dir/demo`, para nunca misturar com os dados reais);
//! - `data_dir/tmp` (imagens coladas, gravações de voz);
//! - arquivos avulsos que o próprio usuário enviou de outra pasta (o `local_path` de uma
//!   mensagem enviada aponta para o original), liberados um a um quando aparecem.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tauri::{AppHandle, Manager};

pub struct Assets {
    dirs: Vec<PathBuf>,
    files: Mutex<HashSet<PathBuf>>,
}

impl Assets {
    pub fn new(dirs: Vec<PathBuf>) -> Self {
        Self {
            dirs,
            files: Mutex::new(HashSet::new()),
        }
    }

    pub fn dirs(&self) -> &[PathBuf] {
        &self.dirs
    }

    /// Abre o escopo do protocolo de assets para as pastas permitidas.
    pub fn install(&self, app: &AppHandle) -> anyhow::Result<()> {
        let scope = app.asset_protocol_scope();
        for dir in &self.dirs {
            std::fs::create_dir_all(dir)?;
            scope.allow_directory(dir, true)?;
        }
        Ok(())
    }

    pub fn in_allowed_dir(&self, path: &Path) -> bool {
        self.dirs.iter().any(|dir| path.starts_with(dir))
    }

    /// URL de um arquivo que já está numa pasta permitida (ou `None`).
    pub fn url(&self, path: &Path) -> Option<String> {
        self.in_allowed_dir(path).then(|| asset_url(path))
    }

    /// URL de um anexo enviado pelo usuário: fora das pastas permitidas, libera só aquele
    /// arquivo (o usuário já o escolheu para mandar).
    pub fn url_for_sent(&self, app: &AppHandle, path: &Path) -> Option<String> {
        if self.in_allowed_dir(path) {
            return Some(asset_url(path));
        }
        let mut files = crate::state::lock(&self.files);
        if !files.contains(path) {
            if let Err(err) = app.asset_protocol_scope().allow_file(path) {
                log::warn!(
                    "não deu para liberar {} no protocolo de assets: {err}",
                    path.display()
                );
                return None;
            }
            files.insert(path.to_owned());
        }
        Some(asset_url(path))
    }
}

/// O que `convertFileSrc(path)` devolve.
pub fn asset_url(path: &Path) -> String {
    let encoded = encode_uri_component(&path.to_string_lossy());
    if cfg!(any(windows, target_os = "android")) {
        format!("http://asset.localhost/{encoded}")
    } else {
        format!("asset://localhost/{encoded}")
    }
}

/// `encodeURIComponent` do JavaScript: mantém `A–Z a–z 0–9 - _ . ! ~ * ' ( )`.
fn encode_uri_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if keep {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_convert_file_src() {
        assert_eq!(
            encode_uri_component(r"C:\Users\Ana Maria\média (1).jpg"),
            "C%3A%5CUsers%5CAna%20Maria%5Cm%C3%A9dia%20(1).jpg"
        );
        #[cfg(windows)]
        assert_eq!(
            asset_url(Path::new(r"C:\a\b.png")),
            "http://asset.localhost/C%3A%5Ca%5Cb.png"
        );
    }

    #[test]
    fn only_allowed_dirs_get_urls() {
        let assets = Assets::new(vec![PathBuf::from(r"C:\data\media")]);
        assert!(assets.url(Path::new(r"C:\data\media\x.jpg")).is_some());
        assert!(assets.url(Path::new(r"C:\data\mediax\x.jpg")).is_none());
        assert!(assets.url(Path::new(r"C:\data\chats.db")).is_none());
    }
}
