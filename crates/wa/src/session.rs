//! Ciclo de vida da sessão: monta o `Bot`, traduz o estado da conexão e
//! despacha os comandos da interface.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Context, Result};
use emberzap_core::{ChatStore, Command, CommandReceiver, ConnectionState, Event, EventSink};
use tokio::sync::mpsc;
use whatsapp_rust::bot::{Bot, BotHandle};
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::store::SqliteStore;
use whatsapp_rust::types::events::{Event as WaEvent, EventHandler, EventInterest, EventKind};
use whatsapp_rust::wacore::store::DevicePropsOverride;
use whatsapp_rust::waproto::whatsapp::device_props::PlatformType;

use crate::WaConfig;
use crate::ctx::Ctx;
use crate::inbound::Inbound;
use crate::outbound;

const SESSION_FILE: &str = "session.db";
/// Marca deixada quando a sessão não pôde ser apagada no logout; a próxima
/// subida apaga antes de abrir.
const RESET_MARKER: &str = "session.db.reset";
/// Silêncio no history sync inicial a partir do qual consideramos que acabou.
const HISTORY_QUIET: Duration = Duration::from_secs(20);
/// Espera pelo primeiro lote de histórico depois de parear.
const HISTORY_FIRST_CHUNK: Duration = Duration::from_secs(45);
const RESTART_DELAY: Duration = Duration::from_secs(15);
/// Espera máxima, no fim da sessão, por importações de histórico em andamento.
const IMPORT_DRAIN: Duration = Duration::from_secs(10);

/// Por que a sessão terminou, decidido a partir dos eventos da biblioteca.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EndReason {
    LoggedOut,
    /// Outra instância abriu a mesma sessão; reconectar só brigaria com ela.
    Replaced,
    Fatal(String),
}

/// Estado compartilhado entre o supervisor e o tratamento de eventos.
pub(crate) struct SessionState {
    sink: EventSink,
    last: Mutex<Option<ConnectionState>>,
    connected: AtomicBool,
    /// Pareou nesta execução: o histórico inicial está a caminho.
    initial_sync: AtomicBool,
    offline_sync: AtomicBool,
    sync_generation: AtomicU64,
    end: Mutex<Option<EndReason>>,
    groups_in_flight: Mutex<HashSet<String>>,
    groups_bulk_done: AtomicBool,
    /// Assuntos vindos da consulta em lote, para grupos que só aparecem
    /// depois (lotes seguintes do histórico).
    group_subjects: Mutex<HashMap<String, String>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl SessionState {
    pub(crate) fn new(sink: EventSink) -> Self {
        Self {
            sink,
            last: Mutex::new(None),
            connected: AtomicBool::new(false),
            initial_sync: AtomicBool::new(false),
            offline_sync: AtomicBool::new(false),
            sync_generation: AtomicU64::new(0),
            end: Mutex::new(None),
            groups_in_flight: Mutex::new(HashSet::new()),
            groups_bulk_done: AtomicBool::new(false),
            group_subjects: Mutex::new(HashMap::new()),
        }
    }

    /// Emite a transição se for diferente da última.
    pub(crate) fn set(&self, state: ConnectionState) {
        {
            let mut last = lock(&self.last);
            if last.as_ref() == Some(&state) {
                return;
            }
            *last = Some(state.clone());
        }
        log::info!("conexão: {}", state_label(&state));
        (self.sink)(Event::Connection(state));
    }

    pub(crate) fn set_end(&self, reason: EndReason) {
        let mut end = lock(&self.end);
        // Logout vence qualquer outro motivo.
        if end.as_ref() != Some(&EndReason::LoggedOut) {
            *end = Some(reason);
        }
    }

    fn take_end(&self) -> Option<EndReason> {
        lock(&self.end).take()
    }

    pub(crate) fn on_pair_success(&self) {
        self.initial_sync.store(true, Ordering::SeqCst);
        self.set(ConnectionState::Connecting);
    }

    pub(crate) fn on_connected(self: &Arc<Self>) {
        self.connected.store(true, Ordering::SeqCst);
        if self.initial_sync.load(Ordering::SeqCst) {
            self.set(ConnectionState::Syncing);
            self.arm_sync_watchdog(HISTORY_FIRST_CHUNK);
        } else if self.offline_sync.load(Ordering::SeqCst) {
            self.set(ConnectionState::Syncing);
        } else {
            self.set(ConnectionState::Online);
        }
    }

    pub(crate) fn on_disconnected(&self, state: ConnectionState) {
        self.connected.store(false, Ordering::SeqCst);
        self.offline_sync.store(false, Ordering::SeqCst);
        self.set(state);
    }

    pub(crate) fn on_offline_preview(&self, total: i32) {
        if total > 0 {
            self.offline_sync.store(true, Ordering::SeqCst);
            if self.connected.load(Ordering::SeqCst) {
                self.set(ConnectionState::Syncing);
            }
        }
    }

    pub(crate) fn on_offline_completed(&self) {
        self.offline_sync.store(false, Ordering::SeqCst);
        if self.connected.load(Ordering::SeqCst) && !self.initial_sync.load(Ordering::SeqCst) {
            self.set(ConnectionState::Online);
        }
    }

    /// Chamado a cada lote de histórico processado.
    pub(crate) fn on_history_chunk(self: &Arc<Self>, progress: Option<u32>) {
        if !self.initial_sync.load(Ordering::SeqCst) {
            return;
        }
        if progress.is_some_and(|p| p >= 100) {
            self.finish_initial_sync();
        } else {
            if self.connected.load(Ordering::SeqCst) {
                self.set(ConnectionState::Syncing);
            }
            self.arm_sync_watchdog(HISTORY_QUIET);
        }
    }

    fn finish_initial_sync(&self) {
        self.sync_generation.fetch_add(1, Ordering::SeqCst);
        self.initial_sync.store(false, Ordering::SeqCst);
        if self.connected.load(Ordering::SeqCst) && !self.offline_sync.load(Ordering::SeqCst) {
            self.set(ConnectionState::Online);
        }
    }

    /// O protocolo não avisa quando o histórico inicial termina; consideramos
    /// encerrado depois de um tempo sem lotes novos.
    fn arm_sync_watchdog(self: &Arc<Self>, delay: Duration) {
        let generation = self.sync_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let this = Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            if this.sync_generation.load(Ordering::SeqCst) == generation
                && this.initial_sync.load(Ordering::SeqCst)
            {
                this.finish_initial_sync();
            }
        });
    }

    /// Reserva a busca de metadados de um grupo; cada grupo é consultado no
    /// máximo uma vez por sessão (grupos de que a conta saiu sempre falham).
    pub(crate) fn begin_group_fetch(&self, jid: &str) -> bool {
        lock(&self.groups_in_flight).insert(jid.to_owned())
    }

    /// `true` só na primeira chamada da sessão.
    pub(crate) fn begin_groups_bulk(&self) -> bool {
        !self.groups_bulk_done.swap(true, Ordering::SeqCst)
    }

    pub(crate) fn cache_group_subjects(&self, subjects: HashMap<String, String>) {
        lock(&self.group_subjects).extend(subjects);
    }

    pub(crate) fn cached_group_subject(&self, jid: &str) -> Option<String> {
        lock(&self.group_subjects).get(jid).cloned()
    }
}

fn state_label(state: &ConnectionState) -> &'static str {
    match state {
        ConnectionState::Starting => "iniciando",
        ConnectionState::WaitingForQr { .. } => "aguardando QR",
        ConnectionState::PairingCode { .. } => "aguardando código de pareamento",
        ConnectionState::Connecting => "conectando",
        ConnectionState::Syncing => "sincronizando",
        ConnectionState::Online => "online",
        ConnectionState::Offline { .. } => "offline",
        ConnectionState::LoggedOut => "desconectado da conta",
    }
}

/// Repassa os eventos da biblioteca, na ordem em que chegam, para uma task
/// própria; o barramento chama isto em linha, então não pode bloquear.
struct Forwarder {
    tx: mpsc::UnboundedSender<Arc<WaEvent>>,
    state: Arc<SessionState>,
}

impl EventHandler for Forwarder {
    fn handle_event(&self, event: Arc<WaEvent>) {
        // O motivo do fim é gravado aqui, em linha: o laço da biblioteca pode
        // terminar antes de a task de eventos chegar a este evento.
        match &*event {
            WaEvent::LoggedOut(_) => self.state.set_end(EndReason::LoggedOut),
            WaEvent::StreamReplaced(_) => self.state.set_end(EndReason::Replaced),
            WaEvent::TemporaryBan(ban) => self.state.set_end(EndReason::Fatal(format!(
                "Conta temporariamente bloqueada pelo WhatsApp ({}); tente de novo em {} min",
                ban.code,
                ban.expire.num_minutes().max(1)
            ))),
            WaEvent::ClientOutdated(_) => self.state.set_end(EndReason::Fatal(
                "O WhatsApp recusou esta versão do cliente".to_owned(),
            )),
            WaEvent::ConnectFailure(failure) if !failure.reason.should_reconnect() => {
                self.state.set_end(EndReason::Fatal(format!(
                    "O WhatsApp recusou a conexão (código {:?})",
                    failure.reason
                )));
            }
            _ => {}
        }
        let _ = self.tx.send(event);
    }

    fn interest(&self) -> EventInterest {
        EventInterest::of(&[
            EventKind::Connected,
            EventKind::Disconnected,
            EventKind::PairSuccess,
            EventKind::PairError,
            EventKind::LoggedOut,
            EventKind::PairingQrCode,
            EventKind::PairingCode,
            EventKind::PairingQrCodesExhausted,
            EventKind::ClientOutdated,
            EventKind::Messages,
            EventKind::Receipt,
            EventKind::ServerAck,
            EventKind::UndecryptableMessage,
            EventKind::ChatPresence,
            EventKind::Presence,
            EventKind::ContactUpdate,
            EventKind::GroupUpdate,
            EventKind::PushNameUpdate,
            EventKind::SelfPushNameUpdated,
            EventKind::PictureUpdate,
            EventKind::ClearChatUpdate,
            EventKind::DeleteMessageForMeUpdate,
            EventKind::DisappearingModeChanged,
            EventKind::PinUpdate,
            EventKind::MuteUpdate,
            EventKind::ArchiveUpdate,
            EventKind::MarkChatAsReadUpdate,
            EventKind::DeleteChatUpdate,
            EventKind::UserStatusMuteUpdate,
            EventKind::IdentityChange,
            EventKind::HistorySync,
            EventKind::OfflineSyncPreview,
            EventKind::OfflineSyncCompleted,
            EventKind::StreamReplaced,
            EventKind::TemporaryBan,
            EventKind::ConnectFailure,
            EventKind::AppStateSyncFailed,
            EventKind::IncomingCall,
            EventKind::MissedCall,
            EventKind::CallEndedElsewhere,
            // Menu da conversa (`chat_menu.rs`): estrela e listas feitas no celular.
            EventKind::StarUpdate,
            EventKind::LabelEditUpdate,
            EventKind::LabelAssociationUpdate,
        ])
    }
}

enum Outcome {
    Shutdown,
    LoggedOut,
    /// `Command::Reconnect` sem conexão: sobe uma sessão nova já.
    Restart,
    /// A sessão caiu de vez; `retry = false` quando reconectar sozinho não ajuda.
    Stopped {
        reason: String,
        retry: bool,
    },
}

pub(crate) async fn supervise(
    config: WaConfig,
    store: Arc<dyn ChatStore>,
    sink: EventSink,
    mut commands: CommandReceiver,
) {
    let emit = |state: ConnectionState| (sink)(Event::Connection(state));
    let mut outcome = run_once(&config, &store, &sink, &mut commands).await;
    loop {
        let idle = match outcome {
            Outcome::Shutdown => break,
            Outcome::Restart => Idle::Retry,
            Outcome::LoggedOut => {
                emit(ConnectionState::LoggedOut);
                let wiped = wipe_session(&config.data_dir).await;
                forget_account(&config.data_dir, &store, &sink).await;
                match wiped {
                    Ok(()) => Idle::Retry,
                    Err(e) => {
                        report(&sink, "logout", &format!("{e:#}"));
                        // Sem sessão limpa não dá para gerar um QR novo agora.
                        wait_idle(&sink, &mut commands, None).await
                    }
                }
            }
            Outcome::Stopped { reason, retry } => {
                emit(ConnectionState::Offline { reason });
                wait_idle(&sink, &mut commands, retry.then_some(RESTART_DELAY)).await
            }
        };
        outcome = match idle {
            Idle::Shutdown => break,
            // Sem conexão não há como avisar o servidor; basta esquecer a sessão.
            Idle::Logout => Outcome::LoggedOut,
            Idle::Retry => run_once(&config, &store, &sink, &mut commands).await,
        };
    }
    log::info!("backend do WhatsApp encerrado");
}

enum Idle {
    Retry,
    Logout,
    Shutdown,
}

/// Espera sem sessão ativa, até o prazo de nova tentativa ou um comando.
async fn wait_idle(
    sink: &EventSink,
    commands: &mut CommandReceiver,
    retry_after: Option<Duration>,
) -> Idle {
    let sleep = async {
        match retry_after {
            Some(delay) => tokio::time::sleep(delay).await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(sleep);
    loop {
        tokio::select! {
            _ = &mut sleep => return Idle::Retry,
            command = commands.recv() => match command {
                None | Some(Command::Shutdown) => return Idle::Shutdown,
                Some(Command::Logout) => return Idle::Logout,
                Some(Command::Reconnect) => return Idle::Retry,
                Some(Command::DownloadMedia { key }) => (sink)(Event::MediaFailed {
                    key,
                    message: "Sem conexão com o WhatsApp. Tente baixar de novo quando o \
                              EmberZap reconectar."
                        .to_owned(),
                }),
                Some(other) => {
                    if !other.reject("Sem conexão com o WhatsApp.") {
                        report(sink, "comando", "sem conexão com o WhatsApp");
                    }
                }
            },
        }
    }
}

/// Depois do logout: apaga conversas, contatos e arquivos da conta, para a
/// próxima conta pareada não ver nada da anterior.
async fn forget_account(data_dir: &Path, store: &Arc<dyn ChatStore>, sink: &EventSink) {
    let wipe = store.clone();
    match tokio::task::spawn_blocking(move || wipe.clear_all()).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => report(
            sink,
            "logout",
            &format!("não foi possível limpar as conversas: {e:#}"),
        ),
        Err(e) => report(
            sink,
            "logout",
            &format!("limpeza das conversas interrompida: {e}"),
        ),
    }
    for dir in [data_dir.join("media"), data_dir.join("avatars")] {
        match tokio::fs::remove_dir_all(&dir).await {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // No Windows um arquivo aberto (áudio tocando) impede apagar.
            Err(e) => report(
                sink,
                "logout",
                &format!("não foi possível apagar {}: {e}", dir.display()),
            ),
        }
    }
    (sink)(Event::ChatsChanged);
    (sink)(Event::ContactsChanged);
}

fn report(sink: &EventSink, context: &str, message: &str) {
    log::warn!("{context}: {message}");
    (sink)(Event::Error {
        context: context.to_owned(),
        message: message.to_owned(),
    });
}

async fn run_once(
    config: &WaConfig,
    store: &Arc<dyn ChatStore>,
    sink: &EventSink,
    commands: &mut CommandReceiver,
) -> Outcome {
    let state = Arc::new(SessionState::new(sink.clone()));
    state.set(ConnectionState::Starting);
    // Antes de qualquer download: organiza a pasta de mídia antiga e faz a primeira limpeza.
    crate::storage::prepare(
        store,
        &config.data_dir.join("media"),
        config.auto_download.get().community_ttl(),
        sink,
    )
    .await;

    let (bot, events) = match build_bot(config, &state).await {
        Ok(built) => built,
        Err(e) => {
            report(sink, "iniciar sessão", &format!("{e:#}"));
            return Outcome::Stopped {
                reason: "Não foi possível abrir a sessão".to_owned(),
                retry: true,
            };
        }
    };

    let client = bot.client();
    let ctx = Ctx {
        client: client.clone(),
        store: store.clone(),
        sink: sink.clone(),
        media_dir: config.data_dir.join("media"),
        avatar_dir: config.data_dir.join("avatars"),
        alive: Arc::new(AtomicBool::new(true)),
        merged_lids: Arc::new(Mutex::new(HashSet::new())),
        imports: Arc::new(AtomicUsize::new(0)),
        downloads: Arc::new(crate::autodownload::Downloads::new(
            config.auto_download.clone(),
        )),
        calls: Arc::default(),
    };
    let processor = tokio::spawn(Inbound::new(ctx.clone(), state.clone()).run(events));

    state.set(ConnectionState::Connecting);
    let mut handle: BotHandle = bot.spawn();

    let outcome = loop {
        let command = tokio::select! {
            _ = &mut handle => None,
            command = commands.recv() => Some(command),
        };
        let Some(command) = command else {
            break ended_outcome(&state);
        };
        match command {
            None | Some(Command::Shutdown) => {
                handle.shutdown().await;
                break Outcome::Shutdown;
            }
            Some(Command::Logout) => {
                state.set_end(EndReason::LoggedOut);
                client.logout().await;
                if tokio::time::timeout(Duration::from_secs(10), &mut handle)
                    .await
                    .is_err()
                {
                    handle.abort();
                }
                break Outcome::LoggedOut;
            }
            Some(Command::Reconnect) => {
                if client.is_connected() {
                    log::info!("reconexão pedida com a conexão ativa; nada a fazer");
                } else {
                    // A biblioteca pode estar no meio de uma espera longa entre
                    // tentativas; uma sessão nova conecta já.
                    handle.shutdown().await;
                    break Outcome::Restart;
                }
            }
            Some(Command::RequestPairingCode { phone }) => {
                let client = client.clone();
                let sink = sink.clone();
                tokio::spawn(async move { request_pairing_code(&client, &sink, &phone).await });
            }
            Some(other) => {
                let ctx = ctx.clone();
                tokio::spawn(async move { outbound::handle(&ctx, other).await });
            }
        }
    };

    // Dá um instante para os últimos eventos (ex.: o LoggedOut) serem gravados.
    tokio::time::sleep(Duration::from_millis(300)).await;
    crate::calls::on_session_end(&ctx).await;
    ctx.alive.store(false, Ordering::SeqCst);
    processor.abort();
    // Importação de histórico em `spawn_blocking` não para com o abort; a
    // limpeza do logout não pode correr junto com ela.
    let deadline = tokio::time::Instant::now() + IMPORT_DRAIN;
    while ctx.imports.load(Ordering::SeqCst) > 0 && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    outcome
}

fn ended_outcome(state: &SessionState) -> Outcome {
    match state.take_end() {
        Some(EndReason::LoggedOut) => Outcome::LoggedOut,
        Some(EndReason::Replaced) => Outcome::Stopped {
            reason: "A sessão foi aberta em outro lugar".to_owned(),
            retry: false,
        },
        Some(EndReason::Fatal(reason)) => Outcome::Stopped {
            reason,
            retry: false,
        },
        None => Outcome::Stopped {
            reason: "Conexão encerrada".to_owned(),
            retry: true,
        },
    }
}

async fn build_bot(
    config: &WaConfig,
    state: &Arc<SessionState>,
) -> Result<(Bot, mpsc::UnboundedReceiver<Arc<WaEvent>>)> {
    for dir in [
        config.data_dir.clone(),
        config.data_dir.join("media"),
        config.data_dir.join("avatars"),
    ] {
        tokio::fs::create_dir_all(&dir)
            .await
            .with_context(|| format!("criar {}", dir.display()))?;
    }
    if config.data_dir.join(RESET_MARKER).exists() {
        wipe_session(&config.data_dir).await?;
    }

    let db_path = config.data_dir.join(SESSION_FILE);
    let backend = SqliteStore::new(&db_path.to_string_lossy())
        .await
        .context("abrir o banco da sessão")?;

    let device_name = if config.device_name.trim().is_empty() {
        "EmberZap".to_owned()
    } else {
        config.device_name.trim().to_owned()
    };
    let props = DevicePropsOverride::new()
        .with_os(device_name)
        .with_platform_type(PlatformType::DESKTOP);

    let (tx, rx) = mpsc::unbounded_channel();
    let bot = Bot::builder()
        .with_backend(backend)
        .with_device_props(props)
        .with_event_handler(Forwarder {
            tx,
            state: state.clone(),
        })
        .build()
        .await
        .context("montar o cliente do WhatsApp")?;
    Ok((bot, rx))
}

async fn request_pairing_code(client: &Arc<whatsapp_rust::Client>, sink: &EventSink, phone: &str) {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        report(sink, "código de pareamento", "número de telefone inválido");
        return;
    }
    if let Err(e) = client.wait_for_socket(Duration::from_secs(30)).await {
        report(sink, "código de pareamento", &format!("sem conexão: {e}"));
        return;
    }
    if client.is_logged_in() {
        report(sink, "código de pareamento", "o aparelho já está conectado");
        return;
    }
    let options = PairCodeOptions {
        phone_number: digits,
        ..Default::default()
    };
    // O código chega também como Event::PairingCode, que vira o estado.
    if let Err(e) = client.pair_with_code(options).await {
        report(sink, "código de pareamento", &e.to_string());
    }
}

fn session_files(data_dir: &Path) -> Vec<PathBuf> {
    ["", "-wal", "-shm", "-journal"]
        .iter()
        .map(|suffix| data_dir.join(format!("{SESSION_FILE}{suffix}")))
        .collect()
}

/// Apaga as chaves da sessão para o próximo início gerar um QR novo.
async fn wipe_session(data_dir: &Path) -> Result<()> {
    let marker = data_dir.join(RESET_MARKER);
    let mut last_error = None;
    // O SQLite da sessão pode demorar a soltar o arquivo depois do shutdown.
    for _ in 0..20 {
        last_error = None;
        for file in session_files(data_dir) {
            match tokio::fs::remove_file(&file).await {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => last_error = Some((file, e)),
            }
        }
        if last_error.is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    match last_error {
        None => {
            if let Err(e) = tokio::fs::remove_file(&marker).await
                && e.kind() != std::io::ErrorKind::NotFound
            {
                log::warn!("não foi possível remover {}: {e}", marker.display());
            }
            Ok(())
        }
        Some((file, e)) => {
            if let Err(marker_err) = tokio::fs::write(&marker, b"").await {
                log::warn!("não foi possível criar {}: {marker_err}", marker.display());
            }
            Err(anyhow::anyhow!(
                "não foi possível apagar {}: {e}; a sessão será apagada na próxima abertura",
                file.display()
            ))
        }
    }
}
