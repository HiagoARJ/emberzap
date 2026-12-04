//! Montagem real: SQLite na pasta de dados do app gráfico e backend WhatsApp.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use ferrozap_core::{ChatStore, CommandSender, EventSink};

use crate::Backend;

/// O mesmo nome do app gráfico, para os dois compartilharem a sessão.
const DEVICE_NAME: &str = "ferrozap";
const STORE_FILE: &str = "chats.db";

pub struct RealBackend {
    data_dir: PathBuf,
}

impl RealBackend {
    pub fn new(data_dir: Option<PathBuf>) -> Result<Self> {
        let data_dir = match data_dir {
            Some(dir) => dir,
            None => {
                ferrozap_desktop::data_dir().context("descobrindo a pasta de dados do ferrozap")?
            }
        };
        Ok(Self { data_dir })
    }
}

impl Backend for RealBackend {
    fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn open_store(&self, create: bool) -> Result<Arc<dyn ChatStore>> {
        let path = self.data_dir.join(STORE_FILE);
        if !create && !path.exists() {
            bail!(
                "nenhum banco de conversas em {}; abra o app ou rode `ferrozap-cli pair` primeiro",
                path.display()
            );
        }
        std::fs::create_dir_all(&self.data_dir)
            .with_context(|| format!("criando {}", self.data_dir.display()))?;
        let store = ferrozap_store::SqliteChatStore::open(&path)
            .with_context(|| format!("abrindo {}", path.display()))?;
        Ok(Arc::new(store))
    }

    fn connect(&self, store: Arc<dyn ChatStore>, sink: EventSink) -> Result<CommandSender> {
        ferrozap_wa::spawn(
            ferrozap_wa::WaConfig {
                data_dir: self.data_dir.clone(),
                device_name: DEVICE_NAME.into(),
                // A CLI só baixa o que o comando pedir.
                auto_download: Default::default(),
            },
            store,
            sink,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ferrozap_core::{ChatPatch, Contact, Message, MessageContent, MessageKey, MessageStatus};

    use super::*;
    use crate::args::Cli;
    use crate::commands::{Context, run};
    use crate::render::Zone;
    use clap::Parser;

    const GROUP: &str = "120363000000000001@g.us";
    const ANA: &str = "5511977776666@s.whatsapp.net";
    const T0: i64 = 1_795_038_780;

    fn text(id: &str, sender: &str, from_me: bool, ts: i64, body: &str) -> Message {
        Message {
            key: MessageKey {
                chat: GROUP.into(),
                id: id.into(),
                from_me,
            },
            sender: sender.into(),
            sender_name: None,
            timestamp: ts,
            content: MessageContent::Text(body.into()),
            status: MessageStatus::Read,
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        }
    }

    /// Exercita a CLI sobre o SQLite de verdade (sem conectar). Com
    /// `FERROZAP_CLI_FIXTURE_DIR` definido, deixa o banco lá para testar o binário.
    #[test]
    fn export_reads_the_real_sqlite_store() {
        let dir = match std::env::var_os("FERROZAP_CLI_FIXTURE_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => {
                std::env::temp_dir().join(format!("ferrozap-cli-wiring-{}", std::process::id()))
            }
        };
        let _ = std::fs::remove_dir_all(&dir);
        let backend = RealBackend::new(Some(dir.clone())).unwrap();
        assert!(
            backend.open_store(false).is_err(),
            "sem banco, só-leitura deve falhar"
        );
        {
            let store = backend.open_store(true).unwrap();
            store
                .patch_chat(
                    GROUP,
                    &ChatPatch {
                        name: Some("Família".into()),
                        ..Default::default()
                    },
                )
                .unwrap();
            store
                .upsert_contact(&Contact {
                    jid: ANA.into(),
                    name: Some("Ana".into()),
                    push_name: None,
                    avatar_path: None,
                })
                .unwrap();
            let mut msgs = vec![
                text("m1", ANA, false, T0, "Oi, gente"),
                text(
                    "m2",
                    "5511900000000@s.whatsapp.net",
                    true,
                    T0 + 60,
                    "Oi, Ana!\nTudo bem?",
                ),
            ];
            let mut sys = text("m0", GROUP, false, T0 - 60, "");
            sys.content = MessageContent::System("Ana criou o grupo \"Família\"".into());
            msgs.insert(0, sys);
            // Mais de uma página, para exercitar a paginação com `before`.
            for i in 0..520 {
                msgs.push(text(
                    &format!("x{i}"),
                    ANA,
                    false,
                    T0 + 120 + i,
                    &format!("n{i}"),
                ));
            }
            store.upsert_messages(&msgs).unwrap();
        }

        let cli =
            Cli::try_parse_from(["ferrozap-cli", "export", "família", "--format", "txt"]).unwrap();
        let mut out = Vec::new();
        let mut ctx = Context {
            backend: &backend,
            zone: Zone::Fixed(chrono::FixedOffset::west_opt(3 * 3600).unwrap()),
            out: &mut out,
            stop: Arc::default(),
            now: T0 + 3600,
            default_timeout: None,
            quiet: true,
        };
        run(&cli, &mut ctx).unwrap();
        let txt = String::from_utf8(out).unwrap();
        assert!(
            txt.starts_with(
                "18/11/2026 18:52 - Ana criou o grupo \"Família\"\n\
             18/11/2026 18:53 - Ana: Oi, gente\n\
             18/11/2026 18:54 - Você: Oi, Ana!\nTudo bem?\n"
            ),
            "{txt}"
        );
        assert_eq!(txt.lines().count(), 4 + 520);
        if std::env::var_os("FERROZAP_CLI_FIXTURE_DIR").is_none() {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
