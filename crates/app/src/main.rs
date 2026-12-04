// Sem console extra no Windows em release; em debug ele fica para ver os logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use anyhow::{Context, Result};
use ferrozap_core::ChatStore;

const APP_NAME: &str = "ferrozap";

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let demo = std::env::args().any(|arg| arg == "--demo");

    let Some(_instance) = ferrozap_desktop::single_instance(APP_NAME)? else {
        log::info!("ferrozap já está aberto");
        return Ok(());
    };

    let data_dir = ferrozap_desktop::data_dir()?;
    // O modo demonstração usa um banco separado para nunca misturar dados falsos com os reais.
    let store_path = data_dir.join(if demo { "demo.db" } else { "chats.db" });
    let store: Arc<dyn ChatStore> = Arc::new(
        ferrozap_store::SqliteChatStore::open(&store_path)
            .with_context(|| format!("abrindo {}", store_path.display()))?,
    );

    let options = ferrozap_ui::UiOptions {
        title: if demo {
            "ferrozap (demonstração)".into()
        } else {
            "ferrozap".into()
        },
        dark: true,
        notify: Some(ferrozap_desktop::notifier(APP_NAME)),
    };

    let backend_store = Arc::clone(&store);
    let make_backend: Box<dyn FnOnce(_) -> Result<_>> = if demo {
        Box::new(move |sink| Ok(ferrozap_ui::demo::spawn(backend_store, sink)))
    } else {
        Box::new(move |sink| {
            ferrozap_wa::spawn(
                ferrozap_wa::WaConfig {
                    data_dir,
                    device_name: APP_NAME.into(),
                    // O app egui antigo não tem configuração de download automático.
                    auto_download: Default::default(),
                },
                backend_store,
                sink,
            )
        })
    };

    ferrozap_ui::run(options, store, make_backend)
}
