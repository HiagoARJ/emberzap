//! Montagem com o backend real (SQLite + WhatsApp), igual ao app gráfico.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use ferrozap_core::{ChatStore, EventSink};

use crate::app::Backend;

/// Mesmo nome de dispositivo do app gráfico, porque a sessão é a mesma.
const DEVICE_NAME: &str = "ferrozap";

pub fn start(sink: EventSink) -> Result<Backend> {
    let data_dir = ferrozap_desktop::data_dir()?;
    std::fs::create_dir_all(&data_dir)
        .with_context(|| format!("criando {}", data_dir.display()))?;
    init_log(&data_dir.join("tui.log"));

    let store_path = data_dir.join("chats.db");
    let store: Arc<dyn ChatStore> = Arc::new(
        ferrozap_store::SqliteChatStore::open(&store_path)
            .with_context(|| format!("abrindo {}", store_path.display()))?,
    );
    let commands = ferrozap_wa::spawn(
        ferrozap_wa::WaConfig {
            data_dir,
            device_name: DEVICE_NAME.into(),
            // Sem download automático no terminal: só o que for pedido.
            auto_download: Default::default(),
        },
        Arc::clone(&store),
        sink,
    )?;
    Ok(Backend {
        store,
        commands,
        title: "ferrozap".into(),
    })
}

/// Logs vão para arquivo porque qualquer coisa escrita no stderr estragaria a tela.
struct FileLog {
    file: Mutex<File>,
    level: log::LevelFilter,
}

impl log::Log for FileLog {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        // Dependências só aparecem a partir de aviso, para o arquivo não explodir.
        let level = if metadata.target().starts_with("ferrozap") {
            self.level
        } else {
            self.level.min(log::LevelFilter::Warn)
        };
        metadata.level() <= level
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        if let Ok(mut file) = self.file.lock() {
            let _ = writeln!(
                file,
                "{} {:<5} {}: {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                record.level(),
                record.target(),
                record.args()
            );
        }
    }

    fn flush(&self) {
        if let Ok(mut file) = self.file.lock() {
            let _ = file.flush();
        }
    }
}

fn init_log(path: &Path) {
    let level = std::env::var("FERROZAP_LOG")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(log::LevelFilter::Info);
    let Ok(file) = OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let logger: &'static FileLog = Box::leak(Box::new(FileLog {
        file: Mutex::new(file),
        level,
    }));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(level);
    }
}
