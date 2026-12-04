//! Estado gerenciado pelo Tauri (`app.state::<AppState>()`).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};

use emberzap_core::{ChatStore, Command, CommandSender};

use crate::app_icon::AppliedIcon;
use crate::assets::Assets;
use crate::audio::Audio;
use crate::dto::{self, Settings, WindowEffect};

pub struct AppState {
    pub demo: bool,
    pub data_dir: PathBuf,
    /// `data_dir/tmp`: anexos colados e gravações de voz.
    pub tmp_dir: PathBuf,
    pub store: Arc<dyn ChatStore>,
    pub assets: Assets,
    /// `None` até o backend subir (e se ele não conseguiu subir).
    pub commands: Mutex<Option<CommandSender>>,
    /// Recebe (ou desconecta) quando o backend solta o `EventSink`, isto é, terminou.
    pub backend_done: Mutex<Option<mpsc::Receiver<()>>>,
    pub connection: Mutex<dto::ConnectionState>,
    pub account: Mutex<Option<dto::Account>>,
    pub settings: Mutex<Settings>,
    /// Material de vidro aplicado de fato na janela.
    pub effect: Mutex<WindowEffect>,
    pub active_chat: Mutex<Option<String>>,
    pub focused: AtomicBool,
    pub unread_total: AtomicU32,
    /// Forma de onda calculada de arquivos locais de voz (quando a mensagem não trouxe).
    pub waveforms: Mutex<HashMap<PathBuf, Option<WaveInfo>>>,
    pub audio: Audio,
    /// Saída em andamento (Shutdown enviado): o próximo `ExitRequested` passa direto.
    pub quitting: AtomicBool,
    /// Conversa pedida na linha de comando da primeira execução, entregue quando a página carrega.
    pub pending_open_chat: Mutex<Option<String>>,
    /// Fundos importados nesta sessão que ainda não entraram nas configurações (nome do
    /// arquivo, ver `imports::name_key`): a limpeza não os apaga.
    pub pending_backgrounds: Mutex<HashSet<String>>,
    /// Último ícone do programa aplicado (`app_icon::apply_if_changed`).
    pub applied_icon: Mutex<Option<AppliedIcon>>,
    /// Regras do download automático compartilhadas com o backend do WhatsApp (atualizadas
    /// por `set_settings`).
    pub auto_download: emberzap_wa::AutoDownload,
}

#[derive(Clone, Debug)]
pub struct WaveInfo {
    pub waveform: Vec<u8>,
    pub duration_secs: u32,
}

impl AppState {
    /// Manda um comando ao backend; erro se ele ainda não subiu ou já encerrou.
    pub fn send(&self, command: Command) -> Result<(), String> {
        let guard = lock(&self.commands);
        let Some(sender) = guard.as_ref() else {
            return Err("O backend do WhatsApp não está rodando.".into());
        };
        if sender.send(command) {
            Ok(())
        } else {
            Err("O backend do WhatsApp encerrou.".into())
        }
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    pub fn me(&self) -> Option<String> {
        lock(&self.account).as_ref().map(|a| a.jid.clone())
    }
}

/// Trava um mutex mesmo que outra thread tenha entrado em pânico com ele travado.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
