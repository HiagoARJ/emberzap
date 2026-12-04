//! Mudança de nome do projeto (codinome antigo "ferrozap" → EmberZap). Na primeira abertura da
//! conta principal, `emberzap_desktop::migrate_legacy` move `%LOCALAPPDATA%\ferrozap` para
//! `%LOCALAPPDATA%\emberzap` (e a pasta do WebView2); aqui os caminhos absolutos gravados com a
//! pasta antiga (mídias, fotos de perfil, fundos, fonte de emoji) passam para a nova, no banco e
//! nas configurações de cada conta. Roda antes de qualquer banco ser aberto.

use std::path::Path;

use emberzap_desktop::Migration;

/// `identifier` do Tauri antes da mudança de nome (pasta do WebView2).
const OLD_IDENTIFIER: &str = "com.ferrozap.desktop";

/// Move as pastas; só a conta principal (as extras abrem depois dela).
pub fn run(main_account: bool) -> Migration {
    if !main_account {
        return Migration::NotNeeded;
    }
    emberzap_desktop::migrate_legacy(OLD_IDENTIFIER, crate::accounts::BASE_IDENTIFIER)
}

/// Depois do logger: registra o resultado e reescreve os caminhos se a pasta mudou.
pub fn finish(migration: Migration) {
    match migration {
        Migration::NotNeeded => {}
        Migration::Failed(e) => {
            log::warn!("pasta de dados antiga não movida (em uso?), seguindo nela: {e}");
        }
        Migration::Moved { from, to } => {
            log::info!("pasta de dados movida para {}", to.display());
            rebase_all(&from.to_string_lossy(), &to);
        }
    }
}

fn rebase_all(from: &str, to: &Path) {
    let new = to.to_string_lossy().into_owned();
    let mut dirs = vec![to.to_path_buf()];
    if let Ok(entries) = std::fs::read_dir(to.join("profiles")) {
        dirs.extend(entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
    }
    for dir in dirs {
        for db in ["chats.db", "demo.db"] {
            let path = dir.join(db);
            if !path.is_file() {
                continue;
            }
            match emberzap_store::rebase_paths(&path, from, &new) {
                Ok(n) => log::info!("{n} caminhos atualizados em {db}"),
                Err(e) => log::warn!("caminhos não atualizados em {db}: {e:#}"),
            }
        }
        if let Err(e) = rebase_settings(&crate::settings::path(&dir), from, &new) {
            log::warn!("configurações não atualizadas: {e:#}");
        }
    }
}

/// Troca o prefixo da pasta antiga em todos os textos do `settings.json`.
fn rebase_settings(path: &Path, from: &str, to: &str) -> anyhow::Result<()> {
    let Ok(bytes) = std::fs::read(path) else {
        return Ok(());
    };
    let mut value: serde_json::Value = serde_json::from_slice(&bytes)?;
    if rebase_value(&mut value, from, to) {
        std::fs::write(path, serde_json::to_vec_pretty(&value)?)?;
    }
    Ok(())
}

fn rebase_value(value: &mut serde_json::Value, from: &str, to: &str) -> bool {
    match value {
        serde_json::Value::String(text) => match text.strip_prefix(from) {
            Some(rest) if rest.starts_with(['\\', '/']) => {
                *text = format!("{to}{rest}");
                true
            }
            _ => false,
        },
        // `|`, não `any`: todos os itens precisam ser reescritos, mesmo depois do primeiro.
        serde_json::Value::Array(items) => items
            .iter_mut()
            .map(|item| rebase_value(item, from, to))
            .fold(false, |any, changed| any | changed),
        serde_json::Value::Object(map) => map
            .values_mut()
            .map(|item| rebase_value(item, from, to))
            .fold(false, |any, changed| any | changed),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_paths_move_to_the_new_folder() {
        let mut value = serde_json::json!({
            "chatBackgroundDark": { "imagePath": r"C:\L\ferrozap\backgrounds\a.jpg" },
            "customEmojiFontPath": r"C:\L\ferrozap\fonts\e.ttf",
            "outra": r"C:\L\ferrozapx\nao.txt",
            "theme": "dark",
        });
        assert!(rebase_value(&mut value, r"C:\L\ferrozap", r"C:\L\emberzap"));
        assert_eq!(
            value["chatBackgroundDark"]["imagePath"],
            r"C:\L\emberzap\backgrounds\a.jpg"
        );
        assert_eq!(value["customEmojiFontPath"], r"C:\L\emberzap\fonts\e.ttf");
        assert_eq!(value["outra"], r"C:\L\ferrozapx\nao.txt");
    }
}
