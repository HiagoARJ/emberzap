//! Integração do EmberZap com o Windows 11: pasta de dados, notificações toast,
//! instância única, ícone do app e barra de tarefas.
//!
//! Fora do Windows tudo compila com implementações vazias (ou equivalentes simples).

mod icon;
mod instance;
mod notify;
mod taskbar;
mod throttle;

use std::path::PathBuf;

use anyhow::Context as _;
use emberzap_core::NotifySink;

pub use icon::AppIcon;
pub use instance::InstanceGuard;
pub use notify::app_user_model_id;

const DATA_DIR_NAME: &str = "emberzap";
/// Subpasta das contas extras (`profiles/<id>`).
const PROFILES_DIR_NAME: &str = "profiles";

/// Conta deste processo (`None` = a principal), definida uma vez no início.
static PROFILE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// Escolhe a conta deste processo antes de qualquer `data_dir()`. Chamadas seguintes não
/// mudam nada (devolve `false`).
pub fn set_profile(profile: Option<String>) -> bool {
    PROFILE.set(profile).is_ok()
}

/// Conta deste processo: `None` para a principal.
pub fn profile() -> Option<&'static str> {
    PROFILE.get().and_then(|p| p.as_deref())
}

/// Nome da pasta antes de o projeto se chamar EmberZap. `migrate_legacy` a move na primeira
/// abertura; enquanto não der (pasta em uso), o app continua nela.
const LEGACY_DIR_NAME: &str = "ferrozap";

/// Pasta raiz do app: `%LOCALAPPDATA%\emberzap`, igual para todas as contas (criada se não
/// existir). Fora do Windows: `$XDG_DATA_HOME/emberzap` ou `~/.local/share/emberzap`.
pub fn root_dir() -> anyhow::Result<PathBuf> {
    let base = base_data_dir()?;
    let dir = base.join(DATA_DIR_NAME);
    let legacy = base.join(LEGACY_DIR_NAME);
    if !dir.exists() && legacy.is_dir() {
        return Ok(legacy);
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("criando {}", dir.display()))?;
    Ok(dir)
}

/// Resultado de `migrate_legacy`.
#[derive(Debug, PartialEq, Eq)]
pub enum Migration {
    /// Nada a mover (já migrado ou instalação nova).
    NotNeeded,
    /// A pasta foi movida: os caminhos gravados com `from` precisam passar a `to`.
    Moved { from: PathBuf, to: PathBuf },
    /// Não deu para mover (pasta em uso); o app segue na antiga e tenta de novo depois.
    Failed(String),
}

/// Move a pasta de dados do nome antigo (`ferrozap`) para o atual, e as pastas do WebView2 de
/// `old_identifier` (e `old_identifier.<conta>`) para `new_identifier`. Rodar antes de
/// qualquer `data_dir()`, só na conta principal.
pub fn migrate_legacy(old_identifier: &str, new_identifier: &str) -> Migration {
    let Ok(base) = base_data_dir() else {
        return Migration::NotNeeded;
    };
    let from = base.join(LEGACY_DIR_NAME);
    let to = base.join(DATA_DIR_NAME);
    if to.exists() || !from.is_dir() {
        return Migration::NotNeeded;
    }
    if let Err(e) = std::fs::rename(&from, &to) {
        return Migration::Failed(e.to_string());
    }
    // WebView2 (preferências guardadas pela interface): perder não quebra nada, então falha
    // aqui só fica para trás.
    if let Ok(entries) = std::fs::read_dir(&base) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(rest) = name.strip_prefix(old_identifier) else {
                continue;
            };
            if !(rest.is_empty() || rest.starts_with('.')) {
                continue;
            }
            let target = base.join(format!("{new_identifier}{rest}"));
            if !target.exists() {
                let _ = std::fs::rename(entry.path(), target);
            }
        }
    }
    Migration::Moved { from, to }
}

/// Pasta de uma conta extra (`root/profiles/<id>`), sem criar.
pub fn profile_dir(id: &str) -> anyhow::Result<PathBuf> {
    Ok(root_dir()?.join(PROFILES_DIR_NAME).join(id))
}

/// Diretório de dados da conta deste processo: a raiz para a conta principal (onde tudo
/// sempre esteve) ou `root/profiles/<id>` para uma conta extra. Criado se não existir.
pub fn data_dir() -> anyhow::Result<PathBuf> {
    let dir = match profile() {
        None => return root_dir(),
        Some(id) => profile_dir(id)?,
    };
    std::fs::create_dir_all(&dir).with_context(|| format!("criando {}", dir.display()))?;
    Ok(dir)
}

#[cfg(windows)]
fn base_data_dir() -> anyhow::Result<PathBuf> {
    if let Some(dir) = non_empty_env("LOCALAPPDATA") {
        return Ok(dir);
    }
    let profile = non_empty_env("USERPROFILE").context("LOCALAPPDATA e USERPROFILE ausentes")?;
    Ok(profile.join("AppData").join("Local"))
}

#[cfg(not(windows))]
fn base_data_dir() -> anyhow::Result<PathBuf> {
    if let Some(dir) = non_empty_env("XDG_DATA_HOME") {
        return Ok(dir);
    }
    let home = non_empty_env("HOME").context("HOME ausente")?;
    Ok(home.join(".local").join("share"))
}

fn non_empty_env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Notificações toast nativas. `app_name` aparece como origem.
///
/// Nunca entra em pânico nem bloqueia quem chama (só enfileira para uma thread
/// própria); falhas vão para `log::warn!`. No máximo um toast por conversa a cada
/// 3 s: as mensagens que chegarem nesse intervalo são agrupadas e a mais recente
/// substitui o toast anterior da mesma conversa.
pub fn notifier(app_name: &str) -> NotifySink {
    #[cfg(windows)]
    {
        notify::spawn(app_name)
    }
    #[cfg(not(windows))]
    {
        let _ = app_name;
        std::sync::Arc::new(|n: emberzap_core::Notification| {
            log::debug!("notificação ignorada fora do Windows: {}", n.title);
        })
    }
}

/// Garante instância única por usuário. `Ok(None)` = já existe outra rodando (e,
/// quando possível, a janela dela foi trazida para frente). Mantenha o guard vivo
/// até o fim do processo.
///
/// Fora do Windows sempre retorna `Ok(Some(_))`.
pub fn single_instance(app_id: &str) -> anyhow::Result<Option<InstanceGuard>> {
    instance::acquire(app_id)
}

/// Ícone da janela/app (256×256 RGBA) para `ViewportBuilder::with_icon`.
pub fn app_icon() -> AppIcon {
    icon::draw_app_icon(256)
}

/// Mostra o número de não lidas sobre o botão da janela na barra de tarefas
/// (`0` remove o selo; acima de 9 aparece "9+").
///
/// `hwnd` é o `HWND` da janela como inteiro; com eframe, obtenha-o de
/// `frame.window_handle()` (`RawWindowHandle::Win32(h)` → `h.hwnd.get()`). Chame de
/// preferência na thread da interface; chamadas repetidas com o mesmo valor são baratas.
pub fn set_taskbar_badge(hwnd: isize, unread: u32) {
    taskbar::set_badge(hwnd, unread);
}

/// Faz o botão da barra de tarefas piscar até a janela vir para frente
/// (`on = false` interrompe).
pub fn flash_taskbar(hwnd: isize, on: bool) {
    taskbar::flash(hwnd, on);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_dir_exists() {
        let dir = data_dir().expect("data_dir");
        assert!(dir.is_dir());
        // Numa máquina que ainda não migrou, segue na pasta do nome antigo.
        assert!(dir.ends_with(DATA_DIR_NAME) || dir.ends_with(LEGACY_DIR_NAME));
    }

    #[test]
    fn app_icon_dimensions_match_buffer() {
        let icon = app_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }
}
