//! Configurações › Armazenamento: quanto cada pasta de mídia ocupa, "Organizar e limpar
//! agora" e abrir a pasta. A organização em si mora em `emberzap-wa` (`storage.rs`).

use std::path::PathBuf;

use tauri::{AppHandle, Emitter, Manager};

use crate::dto::{self, BackendEvent};
use crate::events::WA_EVENT;
use crate::state::AppState;

type Res<T> = Result<T, String>;

/// `media\` desta conta (no `--demo`, a pasta separada da demonstração).
pub fn media_dir(state: &AppState) -> PathBuf {
    let root = if state.demo {
        state.data_dir.join("demo")
    } else {
        state.data_dir.clone()
    };
    root.join("media")
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|err| format!("Tarefa interrompida: {err}"))?
}

#[tauri::command]
pub async fn media_storage(app: AppHandle) -> Res<dto::MediaStorage> {
    blocking(move || {
        let dir = media_dir(&app.state::<AppState>());
        Ok(dto::MediaStorage {
            path: dir.to_string_lossy().into_owned(),
            folders: emberzap_wa::media_usage(&dir)
                .into_iter()
                .map(|usage| dto::MediaFolderUsage {
                    folder: usage.folder.to_owned(),
                    files: usage.files,
                    bytes: usage.bytes,
                })
                .collect(),
        })
    })
    .await
}

/// Organiza o que estiver solto em `media\` (dados de uma versão antiga) e faz uma volta de
/// limpeza: mídia de comunidade vencida, status expirados não salvos e arquivos sem uso.
#[tauri::command]
pub async fn tidy_media(app: AppHandle) -> Res<dto::TidyResult> {
    let report = blocking({
        let app = app.clone();
        move || {
            let state = app.state::<AppState>();
            let ttl = state.auto_download.get().community_ttl();
            emberzap_wa::tidy_media(&*state.store, &media_dir(&state), ttl)
                .map_err(|e| format!("Não deu para organizar a mídia: {e:#}"))
        }
    })
    .await?;
    log::info!(
        "organizar e limpar: {} movido(s), {} repetido(s), {} apagado(s) ({} bytes), {} status",
        report.moved,
        report.deduplicated,
        report.files_removed,
        report.bytes_removed,
        report.statuses_removed
    );
    // Caminhos mudaram e mídia vencida foi esquecida: a interface relê tudo.
    for event in [BackendEvent::ChatsChanged, BackendEvent::StatusChanged] {
        if let Err(err) = app.emit(WA_EVENT, event) {
            log::warn!("não deu para emitir {WA_EVENT}: {err}");
        }
    }
    Ok(dto::TidyResult {
        moved: report.moved,
        deduplicated: report.deduplicated,
        files_removed: report.files_removed,
        bytes_removed: report.bytes_removed,
        statuses_removed: report.statuses_removed,
    })
}

#[tauri::command]
pub async fn open_media_folder(app: AppHandle) -> Res<()> {
    blocking(move || {
        let dir = media_dir(&app.state::<AppState>());
        std::fs::create_dir_all(&dir).map_err(|e| format!("Não deu para criar a pasta: {e}"))?;
        std::process::Command::new(if cfg!(windows) {
            "explorer.exe"
        } else {
            "xdg-open"
        })
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("Não deu para abrir a pasta: {e}"))?;
        Ok(())
    })
    .await
}
