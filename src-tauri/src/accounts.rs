//! Várias contas de WhatsApp. Cada conta roda no próprio processo, com pasta, janela, bandeja,
//! notificações e instância única próprias: o `identifier` do Tauri leva o id da conta, e com
//! ele mudam o mutex do plugin de instância única e a pasta do WebView2.
//!
//! - Conta principal: sem `--profile`, dados em `%LOCALAPPDATA%\emberzap` (onde sempre estiveram).
//! - Contas extras: `--profile <id>`, dados em `emberzap\profiles\<id>`, listadas em
//!   `emberzap\accounts.json`. A principal abre as extras (na bandeja) ao iniciar, então a
//!   inicialização com o Windows vale para todas.
//! - Remover uma conta desconecta o aparelho e tira a conta da lista; as pastas que sobraram
//!   são apagadas pela principal na próxima vez que ela abrir.

use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::sync::atomic::Ordering;
use std::time::Duration;

use anyhow::Context as _;
use emberzap_core::Command;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::state::{AppState, lock};

pub const PROFILE_ARG: &str = "--profile";
const LIST_FILE: &str = "accounts.json";
/// Pastas de personalização copiadas da conta principal para uma conta nova.
const SHARED_DIRS: [&str; 3] = ["backgrounds", "icon", "fonts"];
/// Tempo para o aparelho ser desconectado antes de a conta removida fechar.
const LOGOUT_GRACE: Duration = Duration::from_secs(4);

#[derive(Default, Serialize, Deserialize)]
struct List {
    accounts: Vec<Entry>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    id: String,
}

/// `--profile <id>` ou `--profile=<id>`; id inválido é ignorado (vira a conta principal).
pub fn profile_arg(args: &[String]) -> Option<String> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let value = if arg == PROFILE_ARG {
            iter.next().map(String::as_str)
        } else {
            arg.strip_prefix("--profile=")
        };
        if let Some(id) = value {
            return valid_id(id).then(|| id.to_owned());
        }
    }
    None
}

/// Só minúsculas, dígitos e `-`: o id vira nome de pasta e parte do `identifier`.
fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `identifier` do Tauri para a conta: o da principal fica igual (mesma pasta do WebView2 de
/// sempre); as extras ganham o id no fim.
pub fn identifier(base: &str, profile: Option<&str>) -> String {
    match profile {
        Some(id) => format!("{base}.{id}"),
        None => base.to_owned(),
    }
}

fn list_path() -> anyhow::Result<PathBuf> {
    Ok(emberzap_desktop::root_dir()?.join(LIST_FILE))
}

fn load() -> List {
    let Ok(path) = list_path() else {
        return List::default();
    };
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            log::warn!("{} ilegível: {e}", path.display());
            List::default()
        }),
        Err(_) => List::default(),
    }
}

fn save(list: &List) -> anyhow::Result<()> {
    let path = list_path()?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(list)?)
        .with_context(|| format!("gravando {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("gravando {}", path.display()))
}

/// Ids das contas extras, na ordem em que foram adicionadas.
pub fn extra_ids() -> Vec<String> {
    load()
        .accounts
        .into_iter()
        .map(|e| e.id)
        .filter(|id| valid_id(id))
        .collect()
}

/// Há mais de uma conta: aí janela, bandeja e notificações dizem de qual conta são.
pub fn has_several() -> bool {
    emberzap_desktop::profile().is_some() || !extra_ids().is_empty()
}

/// Primeiro `conta-N` (N ≥ 2) que não está na lista nem tem pasta sobrando.
fn next_id(taken: &[String]) -> anyhow::Result<String> {
    for n in 2.. {
        let id = format!("conta-{n}");
        if !taken.contains(&id) && !emberzap_desktop::profile_dir(&id)?.exists() {
            return Ok(id);
        }
    }
    unreachable!("faixa infinita")
}

/// Nome da conta para títulos e notificações: o nome de perfil, ou o número, ou "Nova conta"
/// enquanto não há login.
pub fn label(state: &AppState) -> String {
    match lock(&state.account).as_ref() {
        Some(account) => match account.push_name.as_deref().map(str::trim) {
            Some(name) if !name.is_empty() => name.to_owned(),
            _ => format!(
                "+{}",
                account.jid.split(['@', ':']).next().unwrap_or_default()
            ),
        },
        None => "Nova conta".to_owned(),
    }
}

/// "EmberZap" com uma conta só; "EmberZap · Nome" com várias.
pub fn title(state: &AppState) -> String {
    if has_several() {
        format!("{} · {}", crate::DISPLAY_NAME, label(state))
    } else {
        crate::DISPLAY_NAME.to_owned()
    }
}

/// Conta conhecida ou trocada: atualiza título da janela e dica da bandeja.
pub fn refresh_titles(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Some(window) = crate::window::main_window(app) {
        let _ = window.set_title(&title(&state));
    }
    crate::tray::set_unread(app, state.unread_total.load(Ordering::SeqCst));
}

fn launch(id: &str, minimized: bool) -> anyhow::Result<()> {
    let exe = std::env::current_exe().context("caminho do executável")?;
    let mut process = Process::new(exe);
    process.arg(PROFILE_ARG).arg(id);
    if minimized {
        process.arg(crate::startup::MINIMIZED_ARG);
    }
    process.spawn().context("abrindo a conta")?;
    Ok(())
}

/// Na conta principal, ao iniciar: apaga o que sobrou de contas removidas e abre as extras
/// na bandeja. Conta extra já aberta só recebe os argumentos e continua como está.
pub fn start_extras() {
    if emberzap_desktop::profile().is_some() {
        return;
    }
    let ids = extra_ids();
    clean_removed(&ids);
    for id in ids {
        if let Err(e) = launch(&id, true) {
            log::warn!("conta extra não abriu: {e:#}");
        }
    }
}

/// Pastas de contas que saíram da lista: dados (`profiles/<id>`) e WebView2 (`<identifier>`).
fn clean_removed(keep: &[String]) {
    let Ok(dir) = emberzap_desktop::root_dir().map(|r| r.join("profiles")) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if keep.contains(&name) || !valid_id(&name) {
            continue;
        }
        match std::fs::remove_dir_all(entry.path()) {
            Ok(()) => log::info!("pasta de conta removida apagada"),
            Err(e) => log::warn!("pasta de conta removida não apagada: {e}"),
        }
        if let Some(webview) = webview_dir(&name) {
            let _ = std::fs::remove_dir_all(webview);
        }
    }
}

/// Pasta do WebView2 de uma conta extra (`%LOCALAPPDATA%\<identifier>`).
fn webview_dir(id: &str) -> Option<PathBuf> {
    let root = emberzap_desktop::root_dir().ok()?;
    let local = root.parent()?;
    Some(local.join(identifier(BASE_IDENTIFIER, Some(id))))
}

/// O `identifier` do `tauri.conf.json`.
pub const BASE_IDENTIFIER: &str = "com.emberzap.desktop";

/// "Adicionar conta": cria a pasta (com as personalizações da conta atual), põe na lista e
/// abre a janela nova, que mostra o QR.
pub fn add(app: &AppHandle) -> Result<(), String> {
    let result = (|| -> anyhow::Result<()> {
        let mut list = load();
        let taken: Vec<String> = list.accounts.iter().map(|e| e.id.clone()).collect();
        let id = next_id(&taken)?;
        let dir = emberzap_desktop::profile_dir(&id)?;
        std::fs::create_dir_all(&dir).with_context(|| format!("criando {}", dir.display()))?;
        let state = app.state::<AppState>();
        seed_settings(&state.data_dir, &dir);
        list.accounts.push(Entry { id: id.clone() });
        save(&list)?;
        log::info!("conta extra {id} adicionada");
        launch(&id, false)?;
        // Esta janela passa a ter companhia: título e bandeja mostram de qual conta são.
        refresh_titles(app);
        crate::tray::refresh_menu(app);
        Ok(())
    })();
    result.map_err(|e| {
        log::warn!("adicionar conta falhou: {e:#}");
        format!("Não deu para adicionar a conta: {e:#}")
    })
}

/// Copia `settings.json` e as pastas de personalização, trocando nos caminhos a pasta antiga
/// pela nova (os caminhos só valem dentro da pasta da conta, ver `settings::validate`).
fn seed_settings(from: &Path, to: &Path) {
    for name in SHARED_DIRS {
        if let Err(e) = copy_dir(&from.join(name), &to.join(name)) {
            log::warn!("personalização {name} não copiada: {e}");
        }
    }
    let Ok(bytes) = std::fs::read(crate::settings::path(from)) else {
        return;
    };
    let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return;
    };
    rebase_paths(&mut value, from, to);
    // A inicialização com o Windows é da conta principal (ela abre as outras).
    if let Some(object) = value.as_object_mut() {
        object.insert("launchAtStartup".into(), false.into());
    }
    if let Ok(out) = serde_json::to_vec_pretty(&value)
        && let Err(e) = std::fs::write(crate::settings::path(to), out)
    {
        log::warn!("configurações não copiadas: {e}");
    }
}

/// Troca `from\backgrounds\…` (e `icon`, `fonts`) por `to\…` em todos os textos do JSON.
fn rebase_paths(value: &mut serde_json::Value, from: &Path, to: &Path) {
    match value {
        serde_json::Value::String(text) => {
            let path = Path::new(text.as_str());
            for name in SHARED_DIRS {
                if let Ok(rest) = path.strip_prefix(from.join(name)) {
                    *text = to.join(name).join(rest).to_string_lossy().into_owned();
                    return;
                }
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                rebase_paths(item, from, to);
            }
        }
        serde_json::Value::Object(map) => {
            for item in map.values_mut() {
                rebase_paths(item, from, to);
            }
        }
        _ => {}
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    let entries = match std::fs::read_dir(from) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    std::fs::create_dir_all(to)?;
    for entry in entries {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// "Sair de todas as contas" (bandeja da principal): pede às extras abertas que saiam e sai.
pub fn quit_all(app: &AppHandle) {
    if let Ok(exe) = std::env::current_exe() {
        for id in extra_ids() {
            let spawned = Process::new(&exe)
                .arg(PROFILE_ARG)
                .arg(&id)
                .arg("--quit")
                .spawn();
            if let Err(e) = spawned {
                log::warn!("conta extra não recebeu o pedido de saída: {e}");
            }
        }
    }
    crate::lifecycle::quit(app);
}

/// "Remover esta conta" (só nas extras): confirma, desconecta o aparelho, tira da lista e
/// fecha. A pasta é apagada pela principal na próxima abertura.
pub fn remove_current(app: &AppHandle) {
    let Some(id) = emberzap_desktop::profile().map(str::to_owned) else {
        return;
    };
    let app = app.clone();
    let label = label(&app.state::<AppState>());
    app.dialog()
        .message(format!(
            "A conta {label} será desconectada deste computador e os dados dela aqui serão \
             apagados. As conversas continuam no celular."
        ))
        .title("Remover esta conta?")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Remover".into(),
            "Cancelar".into(),
        ))
        .show(move |confirmed| {
            if !confirmed {
                return;
            }
            let mut list = load();
            list.accounts.retain(|e| e.id != id);
            if let Err(e) = save(&list) {
                log::warn!("lista de contas não gravada: {e:#}");
                return;
            }
            log::info!("conta extra {id} removida");
            let state = app.state::<AppState>();
            if let Err(e) = state.send(Command::Logout) {
                log::warn!("desconectar a conta falhou: {e}");
            }
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(LOGOUT_GRACE);
                crate::lifecycle::quit(&app);
            });
        });
}

/// Menu "Adicionar conta" da interface.
#[tauri::command]
pub async fn add_account(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || add(&app))
        .await
        .map_err(|e| format!("Tarefa interrompida: {e}"))?
}

/// Menu "Remover esta conta" da interface (só nas contas extras; pede confirmação).
#[tauri::command]
pub fn remove_account(app: AppHandle) {
    remove_current(&app);
}

/// Que conta é esta janela, para a interface: `removable` = conta extra (menu "Remover esta
/// conta"); `several` = há mais de uma conta (a barra de título mostra o nome da conta).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountMode {
    pub removable: bool,
    pub several: bool,
}

#[tauri::command]
pub async fn account_mode() -> AccountMode {
    tauri::async_runtime::spawn_blocking(|| AccountMode {
        removable: emberzap_desktop::profile().is_some(),
        several: has_several(),
    })
    .await
    .unwrap_or(AccountMode {
        removable: false,
        several: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn profile_arg_accepts_only_safe_ids() {
        assert_eq!(
            profile_arg(&args(&["x.exe", "--profile", "conta-2"])),
            Some("conta-2".into())
        );
        assert_eq!(
            profile_arg(&args(&["x.exe", "--profile=conta-3"])),
            Some("conta-3".into())
        );
        assert_eq!(profile_arg(&args(&["x.exe", "--minimized"])), None);
        assert_eq!(
            profile_arg(&args(&["x.exe", "--profile", r"..\fora"])),
            None
        );
        assert_eq!(profile_arg(&args(&["x.exe", "--profile", "Conta"])), None);
        assert_eq!(profile_arg(&args(&["x.exe", "--profile"])), None);
    }

    #[test]
    fn identifier_keeps_the_main_one() {
        assert_eq!(identifier(BASE_IDENTIFIER, None), "com.emberzap.desktop");
        assert_eq!(
            identifier(BASE_IDENTIFIER, Some("conta-2")),
            "com.emberzap.desktop.conta-2"
        );
    }

    #[test]
    fn rebase_moves_only_personalization_paths() {
        let from = Path::new(r"C:\dados\emberzap");
        let to = Path::new(r"C:\dados\emberzap\profiles\conta-2");
        let mut value = serde_json::json!({
            "chatBackgroundDark": { "imagePath": r"C:\dados\emberzap\backgrounds\a.jpg" },
            "customEmojiFontPath": r"C:\dados\emberzap\fonts\e.ttf",
            "outro": r"C:\dados\emberzap\chats.db",
            "lista": [r"C:\dados\emberzap\icon\custom.png"],
        });
        rebase_paths(&mut value, from, to);
        assert_eq!(
            value["chatBackgroundDark"]["imagePath"],
            r"C:\dados\emberzap\profiles\conta-2\backgrounds\a.jpg"
        );
        assert_eq!(
            value["customEmojiFontPath"],
            r"C:\dados\emberzap\profiles\conta-2\fonts\e.ttf"
        );
        assert_eq!(value["outro"], r"C:\dados\emberzap\chats.db");
        assert_eq!(
            value["lista"][0],
            r"C:\dados\emberzap\profiles\conta-2\icon\custom.png"
        );
    }
}
