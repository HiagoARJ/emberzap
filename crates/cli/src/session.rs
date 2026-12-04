//! Conexão com o backend: espera de estados, envio confirmado, downloads e
//! escuta de mensagens novas.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use emberzap_core::{
    ChatStore, Command, CommandSender, ConnectionState, Event, EventSink, Jid, Message,
    MessageContent, MessageKey, MessageStatus,
};

use crate::Backend;
use crate::render::{MessageJson, Zone};

/// O usuário apertou Ctrl+C.
#[derive(Debug)]
pub struct Interrupted;

impl fmt::Display for Interrupted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("interrompido pelo usuário")
    }
}

impl std::error::Error for Interrupted {}

/// O backend encerrou e não vai mandar mais eventos.
#[derive(Debug)]
pub struct BackendGone;

impl fmt::Display for BackendGone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("o backend do WhatsApp encerrou inesperadamente (rode com -v para ver os logs)")
    }
}

impl std::error::Error for BackendGone {}

/// Quanto esperar o backend salvar a sessão e encerrar na saída.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);
/// Intervalo máximo entre releituras do armazenamento enquanto se espera algo.
const TICK: Duration = Duration::from_millis(200);
/// Depois de um `Event::Error`, quanto ainda esperar a mensagem aparecer antes
/// de concluir que o erro era do envio.
const ERROR_GRACE: Duration = Duration::from_secs(5);
/// Folga para diferença entre o relógio local e o horário gravado pelo backend.
const CLOCK_SLACK_SECS: i64 = 120;
/// Downloads simultâneos no `export --media`.
const DOWNLOAD_WINDOW: usize = 4;

pub struct Session {
    commands: CommandSender,
    events: Receiver<Event>,
    stop: Arc<AtomicBool>,
    quiet: bool,
}

pub enum Flow<T> {
    Continue,
    Done(T),
}

impl Session {
    pub fn start(
        backend: &dyn Backend,
        store: Arc<dyn ChatStore>,
        stop: Arc<AtomicBool>,
    ) -> Result<Self> {
        let (tx, events) = mpsc::channel();
        let sink: EventSink = Arc::new(move |event| {
            // Erro aqui só significa que a CLI já está saindo.
            let _ = tx.send(event);
        });
        let commands = backend
            .connect(store, sink)
            .context("não foi possível iniciar o backend do WhatsApp")?;
        Ok(Self {
            commands,
            events,
            stop,
            quiet: false,
        })
    }

    /// Sem mensagens de progresso na saída de erro.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    fn progress(&self, text: &str) {
        if !self.quiet {
            eprintln!("{text}");
        }
    }

    pub fn send(&self, command: Command) -> Result<()> {
        if self.commands.send(command) {
            Ok(())
        } else {
            Err(BackendGone.into())
        }
    }

    /// Próximo evento em até `wait`; `None` se nada chegou.
    pub fn poll(&self, wait: Duration) -> Result<Option<Event>> {
        let until = Instant::now() + wait;
        loop {
            if self.stop.load(Ordering::SeqCst) {
                return Err(Interrupted.into());
            }
            let now = Instant::now();
            if now >= until {
                return Ok(None);
            }
            match self.events.recv_timeout((until - now).min(TICK)) {
                Ok(event) => return Ok(Some(event)),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(BackendGone.into()),
            }
        }
    }

    /// Repassa cada mudança de conexão a `on_state` até ele concluir.
    pub fn wait_connection<T>(
        &self,
        timeout: Duration,
        waiting_for: &str,
        mut on_state: impl FnMut(&Self, &ConnectionState) -> Result<Flow<T>>,
    ) -> Result<T> {
        let deadline = Instant::now() + timeout;
        let mut last_problem: Option<String> = None;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let Some(event) = self.poll(remaining)? else {
                let mut text = format!(
                    "tempo esgotado ({}s) esperando {waiting_for}",
                    timeout.as_secs_f32()
                );
                if let Some(problem) = last_problem {
                    text.push_str(&format!("; último problema: {problem}"));
                }
                bail!(text);
            };
            match event {
                Event::Connection(state) => {
                    if let ConnectionState::Offline { reason } = &state {
                        last_problem = Some(format!("desconectado ({reason})"));
                    }
                    if let Flow::Done(value) = on_state(self, &state)? {
                        return Ok(value);
                    }
                }
                Event::Error { context, message } => {
                    self.progress(&format!("aviso: {context}: {message}"));
                    last_problem = Some(format!("{context}: {message}"));
                }
                _ => {}
            }
        }
    }

    /// Espera `Online`, falhando cedo se a sessão não está pareada.
    pub fn wait_online(&self, timeout: Duration) -> Result<()> {
        self.wait_connection(timeout, "a conexão com o WhatsApp", |session, state| {
            match state {
                ConnectionState::Online => return Ok(Flow::Done(())),
                ConnectionState::WaitingForQr { .. } | ConnectionState::PairingCode { .. } => {
                    bail!("este computador não está pareado; rode `emberzap-cli pair` primeiro")
                }
                ConnectionState::LoggedOut => bail!(
                    "a sessão foi encerrada pelo telefone; rode `emberzap-cli pair` para parear de novo"
                ),
                ConnectionState::Connecting => session.progress("Conectando…"),
                ConnectionState::Syncing => session.progress("Sincronizando…"),
                ConnectionState::Offline { reason } => {
                    session.progress(&format!("Desconectado ({reason}); tentando de novo…"))
                }
                ConnectionState::Starting => {}
            }
            Ok(Flow::Continue)
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if !self.commands.send(Command::Shutdown) {
            return;
        }
        // Espera o backend largar o `EventSink`, sinal de que gravou a sessão.
        let deadline = Instant::now() + SHUTDOWN_GRACE;
        while let Some(wait) = deadline.checked_duration_since(Instant::now()) {
            match self.events.recv_timeout(wait) {
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }
}

/// Envia `command` e espera a mensagem aparecer no armazenamento e chegar a
/// `Sent` (ou passar dele). `matches` reconhece a mensagem enviada entre as
/// novas mensagens da conta; `now` é o Unix em segundos do envio.
pub fn send_and_confirm(
    session: &Session,
    store: &dyn ChatStore,
    chat: &str,
    command: Command,
    matches: impl Fn(&Message) -> bool,
    timeout: Duration,
    now: i64,
) -> Result<Message> {
    let existing: HashSet<String> = store
        .list_messages(chat, None, 500)?
        .into_iter()
        .filter(|m| m.key.from_me)
        .map(|m| m.key.id)
        .collect();
    // O backend pode gravar sob outro JID (ex.: número → LID); vale olhar as
    // conversas que mudarem durante o envio.
    let mut watched: Vec<Jid> = vec![chat.to_owned()];

    session.send(command)?;
    let deadline = Instant::now() + timeout;
    let mut error_deadline: Option<Instant> = None;
    let mut last_error: Option<String> = None;
    let mut pending: Option<MessageKey> = None;

    loop {
        let found = find_sent(store, &watched, &existing, now - CLOCK_SLACK_SECS, &matches)?;
        if let Some(message) = found {
            match message.status {
                MessageStatus::Failed => bail!(
                    "o envio falhou (mensagem {}){}",
                    message.key.id,
                    last_error.map(|e| format!(": {e}")).unwrap_or_default()
                ),
                MessageStatus::Pending => pending = Some(message.key.clone()),
                _ => return Ok(message),
            }
        }

        let now = Instant::now();
        if pending.is_none()
            && let Some(limit) = error_deadline
            && now >= limit
        {
            bail!(
                "o envio falhou: {}",
                last_error.unwrap_or_else(|| "erro desconhecido".into())
            );
        }
        if now >= deadline {
            match pending {
                Some(key) => bail!(
                    "tempo esgotado ({}s): a mensagem {} continua pendente",
                    timeout.as_secs_f32(),
                    key.id
                ),
                None => bail!(
                    "tempo esgotado ({}s): a mensagem não apareceu no armazenamento{}",
                    timeout.as_secs_f32(),
                    last_error
                        .map(|e| format!("; último erro: {e}"))
                        .unwrap_or_default()
                ),
            }
        }

        match session.poll(deadline.saturating_duration_since(now).min(TICK))? {
            Some(Event::MessagesChanged { chat }) => {
                if !watched.contains(&chat) {
                    watched.push(chat);
                }
            }
            Some(Event::Error { context, message }) => {
                let text = format!("{context}: {message}");
                session.progress(&format!("aviso: {text}"));
                last_error = Some(text);
                error_deadline.get_or_insert_with(|| Instant::now() + ERROR_GRACE);
            }
            Some(Event::Connection(ConnectionState::LoggedOut)) => {
                bail!("a sessão foi encerrada pelo telefone durante o envio")
            }
            _ => {}
        }
    }
}

/// `watched[0]` é a conversa pedida, cujas mensagens anteriores estão em
/// `existing`; nas outras não há esse retrato, então vale o horário.
fn find_sent(
    store: &dyn ChatStore,
    watched: &[Jid],
    existing: &HashSet<String>,
    not_before: i64,
    matches: &impl Fn(&Message) -> bool,
) -> Result<Option<Message>> {
    for (i, chat) in watched.iter().enumerate() {
        let recent = store.list_messages(chat, None, 50)?;
        let is_new = |m: &Message| {
            if i == 0 {
                !existing.contains(&m.key.id)
            } else {
                m.timestamp >= not_before
            }
        };
        if let Some(message) = recent
            .into_iter()
            .rev()
            .find(|m| m.key.from_me && is_new(m) && matches(m))
        {
            return Ok(Some(message));
        }
    }
    Ok(None)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct DownloadReport {
    pub downloaded: usize,
    pub failed: usize,
}

fn has_local_file(message: &Message) -> bool {
    match &message.content {
        MessageContent::Media(media) => media.local_path.as_ref().is_some_and(|p| p.exists()),
        _ => true,
    }
}

/// Pede o download das mídias de `messages` que não têm arquivo local, no
/// máximo [`DOWNLOAD_WINDOW`] por vez. Um lote que fica `timeout` sem nenhum
/// progresso é dado como falho.
pub fn download_missing(
    session: &Session,
    store: &dyn ChatStore,
    messages: &[Message],
    timeout: Duration,
) -> Result<DownloadReport> {
    let mut queue: Vec<MessageKey> = messages
        .iter()
        .filter(|m| !has_local_file(m))
        .map(|m| m.key.clone())
        .collect();
    let total = queue.len();
    let mut report = DownloadReport::default();
    if total == 0 {
        return Ok(report);
    }
    queue.reverse();
    session.progress(&format!("Baixando {total} mídia(s)…"));

    let mut in_flight: Vec<MessageKey> = Vec::new();
    let mut last_progress = Instant::now();
    loop {
        while in_flight.len() < DOWNLOAD_WINDOW
            && let Some(key) = queue.pop()
        {
            session.send(Command::DownloadMedia { key: key.clone() })?;
            in_flight.push(key);
            last_progress = Instant::now();
        }
        if in_flight.is_empty() {
            break;
        }

        let event = session.poll(TICK)?;
        let mut done: Vec<MessageKey> = Vec::new();
        if let Some(Event::MediaDownloaded { key, .. }) = &event
            && in_flight.contains(key)
        {
            done.push(key.clone());
        }
        for key in &in_flight {
            if !done.contains(key)
                && let Some(message) = store.get_message(key)?
                && has_local_file(&message)
            {
                done.push(key.clone());
            }
        }
        if !done.is_empty() {
            in_flight.retain(|k| !done.contains(k));
            report.downloaded += done.len();
            last_progress = Instant::now();
            session.progress(&format!(
                "  {}/{total} baixada(s)",
                report.downloaded + report.failed
            ));
        } else if last_progress.elapsed() >= timeout {
            report.failed += in_flight.len();
            session.progress(&format!(
                "  {} download(s) sem resposta em {}s; seguindo sem elas",
                in_flight.len(),
                timeout.as_secs_f32()
            ));
            in_flight.clear();
        }
    }
    Ok(report)
}

/// O que já existia no armazenamento antes de escutar, para não imprimir
/// histórico que o backend regrave ao conectar.
pub struct ListenBaseline {
    started_at: i64,
    last_ts: HashMap<Jid, i64>,
    seen: HashSet<MessageKey>,
}

/// Conversas novas (sem marco anterior) aceitam mensagens até este tanto
/// antes do início, cobrindo as que chegaram enquanto estava offline sem
/// despejar o histórico inteiro de uma conversa sincronizada agora.
const NEW_CHAT_WINDOW_SECS: i64 = 600;

impl ListenBaseline {
    pub fn capture(store: &dyn ChatStore, now: i64) -> Result<Self> {
        let mut last_ts = HashMap::new();
        let mut seen = HashSet::new();
        for chat in store.list_chats()? {
            if chat.last_ts > 0 {
                for message in store.list_messages(&chat.jid, None, 5)? {
                    seen.insert(message.key);
                }
            }
            last_ts.insert(chat.jid, chat.last_ts);
        }
        Ok(Self {
            started_at: now,
            last_ts,
            seen,
        })
    }

    fn is_new(&self, message: &Message) -> bool {
        if self.seen.contains(&message.key) {
            return false;
        }
        let floor = match self.last_ts.get(&message.key.chat) {
            Some(&ts) if ts > 0 => ts,
            _ => self.started_at - NEW_CHAT_WINDOW_SECS,
        };
        message.timestamp >= floor
    }
}

/// Imprime cada mensagem nova como uma linha JSON até Ctrl+C.
pub fn listen(
    session: &Session,
    store: &dyn ChatStore,
    mut baseline: ListenBaseline,
    only_chat: Option<&str>,
    zone: &Zone,
    out: &mut dyn Write,
) -> Result<()> {
    loop {
        let event = match session.poll(Duration::from_secs(3600)) {
            Ok(Some(event)) => event,
            Ok(None) => continue,
            Err(err) if err.is::<Interrupted>() => return Ok(()),
            Err(err) => return Err(err),
        };
        match event {
            Event::MessagesChanged { chat } => {
                if only_chat.is_some_and(|only| only != chat) {
                    continue;
                }
                let chat_name = store.display_name(&chat);
                for message in store.list_messages(&chat, None, 50)? {
                    if !baseline.is_new(&message) {
                        continue;
                    }
                    let line = MessageJson::new(store, zone, &chat_name, &message, false);
                    serde_json::to_writer(&mut *out, &line)?;
                    out.write_all(b"\n")?;
                    out.flush()?;
                    baseline.seen.insert(message.key);
                }
            }
            Event::Connection(ConnectionState::LoggedOut) => {
                bail!("a sessão foi encerrada pelo telefone")
            }
            Event::Connection(
                ConnectionState::WaitingForQr { .. } | ConnectionState::PairingCode { .. },
            ) => bail!("este computador não está pareado; rode `emberzap-cli pair` primeiro"),
            Event::Connection(ConnectionState::Offline { reason }) => {
                session.progress(&format!("Desconectado ({reason}); tentando de novo…"))
            }
            Event::Connection(ConnectionState::Online) => session.progress("Conectado; escutando…"),
            Event::Error { context, message } => {
                session.progress(&format!("aviso: {context}: {message}"))
            }
            _ => {}
        }
    }
}
