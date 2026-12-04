// Sem console extra no Windows em release; em debug ele fica para ver os logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use anyhow::{Context, Result};
use emberzap_core::ChatStore;

const APP_NAME: &str = "emberzap";

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let demo = std::env::args().any(|arg| arg == "--demo");

    let Some(_instance) = emberzap_desktop::single_instance(APP_NAME)? else {
        log::info!("emberzap já está aberto");
        return Ok(());
    };

    let data_dir = emberzap_desktop::data_dir()?;
    // O modo demonstração usa um banco separado para nunca misturar dados falsos com os reais.
    let store_path = data_dir.join(if demo { "demo.db" } else { "chats.db" });
    let store: Arc<dyn ChatStore> = Arc::new(
        emberzap_store::SqliteChatStore::open(&store_path)
            .with_context(|| format!("abrindo {}", store_path.display()))?,
    );

    let options = emberzap_ui::UiOptions {
        title: if demo {
            "emberzap (demonstração)".into()
        } else {
            "emberzap".into()
        },
        dark: true,
        notify: Some(emberzap_desktop::notifier(APP_NAME)),
    };

    let backend_store = Arc::clone(&store);
    let make_backend: Box<dyn FnOnce(_) -> Result<_>> = if demo {
        Box::new(move |sink| Ok(emberzap_ui::demo::spawn(backend_store, sink)))
    } else {
        Box::new(move |sink| {
            emberzap_wa::spawn(
                emberzap_wa::WaConfig {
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

    emberzap_ui::run(options, store, make_backend)
}
