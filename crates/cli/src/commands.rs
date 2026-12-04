//! Execução de cada subcomando.

use std::io::{Read as _, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use emberzap_core::{
    ChatStore, Command, ConnectionState, MediaKind, Message, MessageContent, MessageKey,
};
use serde_json::json;

use crate::Backend;
use crate::args::{Cli, CliCommand, ExportFormat};
use crate::export::{self, Export, load_all_messages};
use crate::qr;
use crate::render::{ChatJson, MessageJson, Zone, sender_label, status_label, truncate};
use crate::resolve::{ResolvedChat, resolve_chat, resolve_existing};
use crate::session::{
    self, BackendGone, Flow, ListenBaseline, Session, download_missing, send_and_confirm,
};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);
/// Parear depende de alguém pegar o telefone, então espera mais.
const PAIR_TIMEOUT: Duration = Duration::from_secs(300);

pub struct Context<'a> {
    pub backend: &'a dyn Backend,
    pub zone: Zone,
    pub out: &'a mut dyn Write,
    /// Ligado pelo Ctrl+C.
    pub stop: Arc<AtomicBool>,
    /// Unix em segundos do início da execução.
    pub now: i64,
    /// Substitui os prazos padrão quando `--timeout` não é dado (testes).
    pub default_timeout: Option<Duration>,
    /// Sem mensagens de progresso na saída de erro.
    pub quiet: bool,
}

impl Context<'_> {
    fn timeout(&self, cli: &Cli, pair: bool) -> Duration {
        match cli.global.timeout {
            Some(secs) => Duration::from_secs(secs),
            None => {
                self.default_timeout
                    .unwrap_or(if pair { PAIR_TIMEOUT } else { DEFAULT_TIMEOUT })
            }
        }
    }

    fn progress(&self, text: &str) {
        if !self.quiet {
            eprintln!("{text}");
        }
    }

    fn connect(&self, store: &Arc<dyn ChatStore>) -> Result<Session> {
        let session = Session::start(self.backend, Arc::clone(store), Arc::clone(&self.stop))?;
        Ok(if self.quiet { session.quiet() } else { session })
    }
}

pub fn run(cli: &Cli, ctx: &mut Context) -> Result<()> {
    let json = cli.global.json;
    let timeout = ctx.timeout(cli, matches!(cli.command, CliCommand::Pair { .. }));
    match &cli.command {
        CliCommand::Chats { unread, limit } => chats(ctx, json, *unread, *limit),
        CliCommand::Messages {
            chat,
            limit,
            before,
        } => messages(ctx, json, chat, *limit, before.as_deref()),
        CliCommand::Send { chat, text, reply } => {
            let text = if text == "-" {
                read_stdin()?
            } else {
                text.clone()
            };
            send_text(ctx, json, timeout, chat, &text, reply.as_deref())
        }
        CliCommand::SendFile {
            chat,
            file,
            caption,
            kind,
        } => send_file(
            ctx,
            json,
            timeout,
            chat,
            file,
            caption.as_deref(),
            kind.map(MediaKind::from),
        ),
        CliCommand::Export {
            chat,
            format,
            output,
            media,
        } => export_chat(ctx, timeout, chat, *format, output.as_deref(), *media),
        CliCommand::Listen { chat } => listen(ctx, chat.as_deref()),
        CliCommand::Pair { phone, invert } => pair(ctx, json, timeout, phone.as_deref(), *invert),
        CliCommand::Logout => logout(ctx, timeout),
    }
}

fn read_stdin() -> Result<String> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .context("lendo o texto da entrada padrão")?;
    Ok(text.trim_end_matches(['\r', '\n']).to_owned())
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn chats(ctx: &mut Context, json: bool, unread: bool, limit: Option<usize>) -> Result<()> {
    let store = ctx.backend.open_store(false)?;
    let mut chats = store.list_chats()?;
    if unread {
        chats.retain(|c| c.unread > 0);
    }
    if let Some(limit) = limit {
        chats.truncate(limit);
    }

    if json {
        let rows: Vec<ChatJson> = chats
            .iter()
            .map(|c| ChatJson::new(&*store, &ctx.zone, c))
            .collect();
        serde_json::to_writer_pretty(&mut *ctx.out, &rows)?;
        writeln!(ctx.out)?;
        return Ok(());
    }
    if chats.is_empty() {
        writeln!(ctx.out, "Nenhuma conversa.")?;
        return Ok(());
    }
    for chat in &chats {
        let when = if chat.last_ts > 0 {
            ctx.zone.short(chat.last_ts)
        } else {
            "—".to_owned()
        };
        let mut name = store.display_name(&chat.jid);
        if chat.pinned {
            name = format!("📌 {name}");
        }
        if chat.archived {
            name.push_str(" [arquivada]");
        }
        if chat.unread > 0 {
            name.push_str(&format!(
                " ({} não lida{})",
                chat.unread,
                if chat.unread == 1 { "" } else { "s" }
            ));
        }
        writeln!(ctx.out, "{when:<16}  {name}  <{}>", chat.jid)?;
        if let Some(preview) = chat.last_preview.as_deref().filter(|p| !p.is_empty()) {
            writeln!(ctx.out, "{:<16}  {}", "", truncate(&one_line(preview), 80))?;
        }
    }
    Ok(())
}

/// Acha a chave completa de uma mensagem só pelo ID (não se sabe de antemão
/// se foi enviada pela conta).
fn find_key(store: &dyn ChatStore, chat: &str, id: &str) -> Result<MessageKey> {
    for from_me in [false, true] {
        let key = MessageKey {
            chat: chat.to_owned(),
            id: id.to_owned(),
            from_me,
        };
        if store.get_message(&key)?.is_some() {
            return Ok(key);
        }
    }
    bail!("a mensagem {id} não existe na conversa {chat}")
}

fn human_message(store: &dyn ChatStore, zone: &Zone, message: &Message) -> String {
    let mut line = String::new();
    if let Some(quoted) = &message.quoted {
        line.push_str(&format!(
            "{:<16}  ↪ {}: {}\n",
            "",
            store.display_name(&quoted.sender),
            truncate(&one_line(&quoted.preview), 60)
        ));
    }
    let body = match &message.content {
        MessageContent::Text(text) => text.clone(),
        other => other.preview(),
    };
    let body = body.replace('\n', &format!("\n{:<18}", ""));
    let who = match message.content {
        MessageContent::System(_) => "*".to_owned(),
        _ => sender_label(store, message),
    };
    line.push_str(&format!("{}  {who}: {body}", zone.short(message.timestamp)));
    if !message.reactions.is_empty() {
        let emojis: Vec<&str> = message.reactions.iter().map(|r| r.emoji.as_str()).collect();
        line.push_str(&format!("  [{}]", emojis.join(" ")));
    }
    let mut tags = vec![message.key.id.clone()];
    if message.edited {
        tags.push("editada".into());
    }
    if message.key.from_me {
        tags.push(status_label(message.status).into());
    }
    line.push_str(&format!("  ({})", tags.join(", ")));
    line
}

fn messages(
    ctx: &mut Context,
    json: bool,
    query: &str,
    limit: usize,
    before: Option<&str>,
) -> Result<()> {
    let store = ctx.backend.open_store(false)?;
    let chat = resolve_existing(&*store, query)?;
    let before = before
        .map(|id| find_key(&*store, &chat.jid, id))
        .transpose()?;
    let list = store.list_messages(&chat.jid, before.as_ref(), limit)?;

    if json {
        let rows: Vec<MessageJson> = list
            .iter()
            .map(|m| MessageJson::new(&*store, &ctx.zone, &chat.name, m, false))
            .collect();
        serde_json::to_writer_pretty(&mut *ctx.out, &rows)?;
        writeln!(ctx.out)?;
        return Ok(());
    }
    if list.is_empty() {
        writeln!(ctx.out, "Nenhuma mensagem.")?;
        return Ok(());
    }
    for message in &list {
        writeln!(ctx.out, "{}", human_message(&*store, &ctx.zone, message))?;
    }
    Ok(())
}

fn print_sent(
    ctx: &mut Context,
    json: bool,
    store: &dyn ChatStore,
    chat: &ResolvedChat,
    message: &Message,
) -> Result<()> {
    if json {
        let row = MessageJson::new(store, &ctx.zone, &chat.name, message, false);
        serde_json::to_writer(&mut *ctx.out, &row)?;
        writeln!(ctx.out)?;
    } else {
        writeln!(
            ctx.out,
            "Enviada para {} (id {}, {}).",
            chat.name,
            message.key.id,
            status_label(message.status)
        )?;
    }
    Ok(())
}

fn send_text(
    ctx: &mut Context,
    json: bool,
    timeout: Duration,
    query: &str,
    text: &str,
    reply: Option<&str>,
) -> Result<()> {
    if text.trim().is_empty() {
        bail!("o texto da mensagem está vazio");
    }
    let store = ctx.backend.open_store(true)?;
    let chat = resolve_chat(&*store, query)?;
    let quoted = reply
        .map(|id| find_key(&*store, &chat.jid, id))
        .transpose()?;

    let session = ctx.connect(&store)?;
    session.wait_online(timeout)?;
    let wanted = text.trim().to_owned();
    let sent = send_and_confirm(
        &session,
        &*store,
        &chat.jid,
        Command::SendText {
            chat: chat.jid.clone(),
            text: text.to_owned(),
            quoted,
        },
        |m| matches!(&m.content, MessageContent::Text(t) if t.trim() == wanted),
        timeout,
        ctx.now,
    )?;
    drop(session);
    print_sent(ctx, json, &*store, &chat, &sent)
}

pub fn infer_media_kind(path: &Path) -> MediaKind {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "heic" | "bmp" => MediaKind::Image,
        "gif" => MediaKind::Gif,
        "mp4" | "mov" | "m4v" | "3gp" | "mkv" | "webm" | "avi" => MediaKind::Video,
        "mp3" | "m4a" | "aac" | "wav" | "flac" | "amr" => MediaKind::Audio,
        "ogg" | "opus" => MediaKind::Voice,
        _ => MediaKind::Document,
    }
}

fn send_file(
    ctx: &mut Context,
    json: bool,
    timeout: Duration,
    query: &str,
    file: &Path,
    caption: Option<&str>,
    kind: Option<MediaKind>,
) -> Result<()> {
    if !file.is_file() {
        bail!("arquivo não encontrado: {}", file.display());
    }
    // O backend roda em outra thread e pode guardar o caminho; relativo seria frágil.
    let path: PathBuf = std::path::absolute(file)
        .with_context(|| format!("resolvendo o caminho de {}", file.display()))?;
    let kind = kind.unwrap_or_else(|| infer_media_kind(&path));
    let store = ctx.backend.open_store(true)?;
    let chat = resolve_chat(&*store, query)?;

    let session = ctx.connect(&store)?;
    session.wait_online(timeout)?;
    let wanted_caption = caption
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty());
    let sent = send_and_confirm(
        &session,
        &*store,
        &chat.jid,
        Command::SendMedia {
            chat: chat.jid.clone(),
            path,
            kind,
            caption: caption.map(str::to_owned),
        },
        |m| match &m.content {
            MessageContent::Media(media) => match &wanted_caption {
                Some(wanted) => media.caption.as_deref().map(str::trim) == Some(wanted.as_str()),
                None => true,
            },
            _ => false,
        },
        timeout,
        ctx.now,
    )?;
    drop(session);
    print_sent(ctx, json, &*store, &chat, &sent)
}

fn export_chat(
    ctx: &mut Context,
    timeout: Duration,
    query: &str,
    format: ExportFormat,
    output: Option<&Path>,
    media: bool,
) -> Result<()> {
    let store = ctx.backend.open_store(false)?;
    let chat = resolve_existing(&*store, query)?;
    let mut messages = load_all_messages(&*store, &chat.jid)?;

    if media {
        let session = ctx.connect(&store)?;
        session.wait_online(timeout)?;
        let report = download_missing(&session, &*store, &messages, timeout)?;
        drop(session);
        if report.downloaded + report.failed > 0 {
            ctx.progress(&format!(
                "Mídias: {} baixada(s), {} com falha.",
                report.downloaded, report.failed
            ));
        }
        messages = load_all_messages(&*store, &chat.jid)?;
    }

    let export = Export {
        store: &*store,
        jid: &chat.jid,
        name: &chat.name,
        messages: &messages,
        zone: &ctx.zone,
        exported_at: ctx.now,
        attachments: None,
    };
    let content = match format {
        ExportFormat::Txt => export::to_txt(&export),
        ExportFormat::Json => export::to_json(&export)?,
        ExportFormat::Html => export::to_html(&export),
    };
    match output {
        Some(path) => {
            std::fs::write(path, content)
                .with_context(|| format!("gravando {}", path.display()))?;
            ctx.progress(&format!(
                "{} mensagem(ns) de {} exportada(s) para {}.",
                messages.len(),
                chat.name,
                path.display()
            ));
        }
        None => ctx.out.write_all(content.as_bytes())?,
    }
    Ok(())
}

fn listen(ctx: &mut Context, only: Option<&str>) -> Result<()> {
    let store = ctx.backend.open_store(true)?;
    let only = only.map(|q| resolve_chat(&*store, q)).transpose()?;
    // O marco é tirado antes de conectar: tudo que o backend gravar depois e
    // for mais novo que ele é mensagem nova.
    let baseline = ListenBaseline::capture(&*store, ctx.now)?;
    let session = ctx.connect(&store)?;
    match &only {
        Some(chat) => ctx.progress(&format!("Escutando {} (Ctrl+C para sair)…", chat.name)),
        None => ctx.progress("Escutando todas as conversas (Ctrl+C para sair)…"),
    }
    session::listen(
        &session,
        &*store,
        baseline,
        only.as_ref().map(|c| c.jid.as_str()),
        &ctx.zone,
        &mut *ctx.out,
    )
}

/// `ABCD1234` → `ABCD-1234`, como o telefone mostra.
fn format_pairing_code(code: &str) -> String {
    if code.len() == 8 && code.is_ascii() && !code.contains('-') {
        format!("{}-{}", &code[..4], &code[4..])
    } else {
        code.to_owned()
    }
}

fn pair(
    ctx: &mut Context,
    json: bool,
    timeout: Duration,
    phone: Option<&str>,
    invert: bool,
) -> Result<()> {
    let phone = match phone {
        Some(raw) => {
            let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
            if digits.len() < 8 {
                bail!(
                    "número inválido: \"{raw}\" (use o formato internacional, ex.: 5511999999999)"
                );
            }
            Some(digits)
        }
        None => None,
    };
    let store = ctx.backend.open_store(true)?;
    let session = ctx.connect(&store)?;
    let quiet = ctx.quiet;
    let out = &mut *ctx.out;
    let mut requested = false;
    let mut shown = false;

    session.wait_connection(timeout, "o pareamento", |session, state| {
        match state {
            ConnectionState::WaitingForQr {
                code,
                expires_in_secs,
            } => {
                if let Some(phone) = &phone {
                    if !requested {
                        session.send(Command::RequestPairingCode {
                            phone: phone.clone(),
                        })?;
                        requested = true;
                    }
                } else if json {
                    let line = json!({"type": "qr", "code": code, "expires_in_secs": expires_in_secs});
                    writeln!(out, "{line}")?;
                    shown = true;
                } else {
                    writeln!(out, "{}", qr::render(code, invert)?)?;
                    writeln!(
                        out,
                        "No telefone: WhatsApp > Aparelhos conectados > Conectar aparelho, e escaneie o código acima (vale por {expires_in_secs}s)."
                    )?;
                    shown = true;
                }
            }
            ConnectionState::PairingCode {
                code,
                expires_in_secs,
            } => {
                let code = format_pairing_code(code);
                if json {
                    let line = json!({"type": "pairing_code", "code": code, "expires_in_secs": expires_in_secs});
                    writeln!(out, "{line}")?;
                } else {
                    writeln!(out, "Código de pareamento: {code}")?;
                    writeln!(
                        out,
                        "No telefone: WhatsApp > Aparelhos conectados > Conectar aparelho > Conectar com número de telefone, e digite o código (vale por {expires_in_secs}s)."
                    )?;
                }
                shown = true;
            }
            ConnectionState::Online => return Ok(Flow::Done(())),
            ConnectionState::LoggedOut if shown => {
                bail!("o telefone recusou o pareamento")
            }
            ConnectionState::Connecting if !quiet => eprintln!("Conectando…"),
            ConnectionState::Syncing if !quiet => eprintln!("Pareado; sincronizando…"),
            ConnectionState::Offline { reason } if !quiet => eprintln!("Desconectado ({reason}); tentando de novo…"),
            _ => {}
        }
        Ok(Flow::Continue)
    })?;
    drop(session);

    if json {
        writeln!(
            ctx.out,
            "{}",
            json!({"type": "online", "already_paired": !shown})
        )?;
    } else if shown {
        writeln!(ctx.out, "Pareado e conectado.")?;
    } else {
        writeln!(
            ctx.out,
            "Este computador já estava pareado e está conectado."
        )?;
    }
    Ok(())
}

fn logout(ctx: &mut Context, timeout: Duration) -> Result<()> {
    let store = ctx.backend.open_store(true)?;
    let session = ctx.connect(&store)?;
    let paired = session.wait_connection(timeout, "a conexão com o WhatsApp", |_, state| {
        Ok(match state {
            ConnectionState::Online => Flow::Done(true),
            ConnectionState::WaitingForQr { .. }
            | ConnectionState::PairingCode { .. }
            | ConnectionState::LoggedOut => Flow::Done(false),
            _ => Flow::Continue,
        })
    })?;
    if !paired {
        drop(session);
        writeln!(ctx.out, "Nenhuma sessão pareada; nada a fazer.")?;
        return Ok(());
    }

    session.send(Command::Logout)?;
    let confirmed = session.wait_connection(timeout, "a confirmação do logout", |_, state| {
        Ok(match state {
            ConnectionState::LoggedOut => Flow::Done(()),
            _ => Flow::Continue,
        })
    });
    match confirmed {
        Ok(()) => {}
        // Um backend que encerra logo após o logout também conta como sucesso.
        Err(err) if err.is::<BackendGone>() => {}
        Err(err) => return Err(err),
    }
    drop(session);
    writeln!(
        ctx.out,
        "Sessão desconectada. As conversas já baixadas continuam em {}.",
        ctx.backend.data_dir().display()
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use clap::Parser;
    use emberzap_core::{Event, MessageStatus};

    use super::*;
    use crate::testkit::{FakeBackend, MemStore, World, brt, contact, text_message};

    const ANA: &str = "5511977776666@s.whatsapp.net";
    const BIA: &str = "5511955554444@s.whatsapp.net";
    const T0: i64 = 1_795_038_780;

    fn store() -> Arc<MemStore> {
        let store = Arc::new(MemStore::default());
        store
            .upsert_contact(&contact(ANA, Some("Ana"), None))
            .unwrap();
        store
            .upsert_contact(&contact(BIA, Some("Bia"), None))
            .unwrap();
        store
            .upsert_message(&text_message(ANA, "a1", false, T0, "Oi!"))
            .unwrap();
        store
            .upsert_message(&text_message(ANA, "a2", true, T0 + 60, "Olá"))
            .unwrap();
        store
            .upsert_message(&text_message(BIA, "b1", false, T0 + 30, "Bom dia"))
            .unwrap();
        store.add_unread(BIA, 2).unwrap();
        store
    }

    fn exec(backend: &FakeBackend, args: &[&str]) -> (Result<()>, String) {
        let cli = Cli::try_parse_from(std::iter::once("emberzap-cli").chain(args.iter().copied()))
            .unwrap();
        let mut out = Vec::new();
        let result = {
            let mut ctx = Context {
                backend,
                zone: brt(),
                out: &mut out,
                stop: Arc::default(),
                now: T0 + 3600,
                default_timeout: Some(Duration::from_millis(400)),
                quiet: true,
            };
            run(&cli, &mut ctx)
        };
        (result, String::from_utf8(out).unwrap())
    }

    /// Grava a mensagem enviada como pendente e depois dá `status` a ela.
    fn reply_with(status: MessageStatus) -> impl Fn(&Command, &World) + Send + Sync {
        move |command, world| {
            if let Command::SendText { chat, text, .. } = command {
                let mut m = text_message(chat, "SENT1", true, T0 + 7200, text);
                m.status = MessageStatus::Pending;
                world.store.upsert_message(&m).unwrap();
                world.emit(Event::MessagesChanged { chat: chat.clone() });
                thread::sleep(Duration::from_millis(30));
                world.store.set_message_status(&m.key, status).unwrap();
                world.emit(Event::MessagesChanged { chat: chat.clone() });
            }
        }
    }

    #[test]
    fn read_only_commands_never_connect() {
        let backend = FakeBackend::new(store());
        let (r, out) = exec(&backend, &["chats"]);
        r.unwrap();
        assert!(out.contains("Ana  <5511977776666@s.whatsapp.net>"), "{out}");
        assert!(out.contains("Bia (2 não lidas)"), "{out}");
        exec(&backend, &["messages", "ana"]).0.unwrap();
        exec(&backend, &["export", "ana", "--format", "html"])
            .0
            .unwrap();
        assert_eq!(backend.connect_count(), 0);
    }

    #[test]
    fn chats_json_and_unread_filter() {
        let backend = FakeBackend::new(store());
        let (r, out) = exec(&backend, &["chats", "--unread", "--json"]);
        r.unwrap();
        let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 1);
        assert_eq!(rows[0]["jid"], BIA);
        assert_eq!(rows[0]["unread"], 2);
    }

    #[test]
    fn messages_with_before_and_limit() {
        let backend = FakeBackend::new(store());
        let (r, out) = exec(&backend, &["messages", "Ana", "--before", "a2", "--json"]);
        r.unwrap();
        let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 1);
        assert_eq!(rows[0]["id"], "a1");
        let (r, out) = exec(&backend, &["messages", "Ana", "--limit", "1"]);
        r.unwrap();
        assert_eq!(out.trim(), "18/11/2026 18:54  Você: Olá  (a2, lida)");
        let (r, _) = exec(&backend, &["messages", "Ana", "--before", "nao-existe"]);
        assert!(r.unwrap_err().to_string().contains("não existe"));
    }

    #[test]
    fn send_succeeds_when_status_reaches_sent() {
        let backend = FakeBackend::new(store()).on_command(reply_with(MessageStatus::Sent));
        let (r, out) = exec(&backend, &["send", "ana", "Tudo bem?", "--reply", "a1"]);
        r.unwrap();
        assert_eq!(out.trim(), "Enviada para Ana (id SENT1, enviada).");
        let received = backend.received();
        match &received[0] {
            Command::SendText { chat, text, quoted } => {
                assert_eq!(chat, ANA);
                assert_eq!(text, "Tudo bem?");
                assert_eq!(quoted.as_ref().unwrap().id, "a1");
                assert!(!quoted.as_ref().unwrap().from_me);
            }
            other => panic!("comando inesperado: {other:?}"),
        }
        // A CLI encerra o backend ao sair.
        assert!(matches!(received.last(), Some(Command::Shutdown)));
    }

    #[test]
    fn send_json_prints_the_message() {
        let backend = FakeBackend::new(store()).on_command(reply_with(MessageStatus::Delivered));
        let (r, out) = exec(&backend, &["send", "5511977776666", "oi", "--json"]);
        r.unwrap();
        let row: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(row["id"], "SENT1");
        assert_eq!(row["status"], "delivered");
    }

    #[test]
    fn send_fails_when_backend_marks_failed() {
        let backend = FakeBackend::new(store()).on_command(reply_with(MessageStatus::Failed));
        let (r, _) = exec(&backend, &["send", "ana", "x"]);
        let err = r.unwrap_err().to_string();
        assert!(err.contains("o envio falhou"), "{err}");
    }

    #[test]
    fn send_times_out_when_message_stays_pending() {
        let backend = FakeBackend::new(store()).on_command(reply_with(MessageStatus::Pending));
        let (r, _) = exec(&backend, &["send", "ana", "x"]);
        let err = r.unwrap_err().to_string();
        assert!(
            err.contains("tempo esgotado") && err.contains("pendente"),
            "{err}"
        );
    }

    #[test]
    fn send_times_out_waiting_for_online() {
        let backend = FakeBackend::new(store()).with_states(vec![ConnectionState::Connecting]);
        let (r, _) = exec(&backend, &["send", "ana", "x"]);
        let err = r.unwrap_err().to_string();
        assert!(
            err.contains("tempo esgotado") && err.contains("conexão"),
            "{err}"
        );
        // Nada foi enviado.
        assert!(
            backend
                .received()
                .iter()
                .all(|c| matches!(c, Command::Shutdown))
        );
    }

    #[test]
    fn send_requires_pairing() {
        let backend = FakeBackend::new(store()).with_states(vec![ConnectionState::WaitingForQr {
            code: "2@x".into(),
            expires_in_secs: 20,
        }]);
        let (r, _) = exec(&backend, &["send", "ana", "x"]);
        let err = r.unwrap_err().to_string();
        assert!(err.contains("emberzap-cli pair"), "{err}");
    }

    #[test]
    fn send_file_matches_media_message() {
        let file = crate::testkit::temp_path("foto.jpg");
        std::fs::write(&file, b"jpeg").unwrap();
        let backend = FakeBackend::new(store()).on_command(|command, world| {
            if let Command::SendMedia {
                chat,
                path,
                kind,
                caption,
            } = command
            {
                assert_eq!(*kind, MediaKind::Image);
                assert!(path.is_absolute());
                let mut m = crate::testkit::message(
                    chat,
                    "SENTF",
                    true,
                    T0 + 7200,
                    MessageContent::Media(emberzap_core::Media {
                        kind: *kind,
                        mime: "image/jpeg".into(),
                        file_name: None,
                        size: None,
                        caption: caption.clone(),
                        duration_secs: None,
                        width: None,
                        height: None,
                        thumbnail: None,
                        local_path: Some(path.clone()),
                        opaque: Vec::new(),
                    }),
                );
                m.status = MessageStatus::Sent;
                world.store.upsert_message(&m).unwrap();
                world.emit(Event::MessagesChanged { chat: chat.clone() });
            }
        });
        let path = file.display().to_string();
        let (r, out) = exec(&backend, &["send-file", "bia", &path, "--caption", "olha"]);
        let _ = std::fs::remove_file(&file);
        r.unwrap();
        assert!(out.contains("id SENTF"), "{out}");
    }

    #[test]
    fn listen_prints_only_new_messages_as_ndjson() {
        let backend = FakeBackend::new(store()).on_startup(|world| {
            // Histórico regravado ao conectar: não é novo.
            world
                .store
                .upsert_message(&text_message(ANA, "old", false, T0 - 500, "antigo"))
                .unwrap();
            world.emit(Event::MessagesChanged { chat: ANA.into() });
            world
                .store
                .upsert_message(&text_message(ANA, "n1", false, T0 + 4000, "novo 1"))
                .unwrap();
            world.emit(Event::MessagesChanged { chat: ANA.into() });
            // Mesmo aviso de novo não pode duplicar a linha.
            world.emit(Event::MessagesChanged { chat: ANA.into() });
            world
                .store
                .upsert_message(&text_message(
                    BIA,
                    "n2",
                    false,
                    T0 + 4001,
                    "linha \"2\"\ncom quebra",
                ))
                .unwrap();
            world.emit(Event::MessagesChanged { chat: BIA.into() });
        });
        let backend = backend.exit_after_startup();
        let (r, out) = exec(&backend, &["listen"]);
        // O backend falso encerra sozinho no fim do roteiro.
        assert!(r.unwrap_err().is::<BackendGone>());
        let lines: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2, "{out}");
        assert_eq!(lines[0]["id"], "n1");
        assert_eq!(lines[0]["chat_name"], "Ana");
        assert_eq!(lines[0]["text"], "novo 1");
        assert_eq!(lines[1]["id"], "n2");
        assert_eq!(lines[1]["text"], "linha \"2\"\ncom quebra");
        assert_eq!(out.lines().count(), 2);
    }

    #[test]
    fn listen_filters_by_chat() {
        let backend = FakeBackend::new(store()).on_startup(|world| {
            world
                .store
                .upsert_message(&text_message(ANA, "n1", false, T0 + 4000, "a"))
                .unwrap();
            world.emit(Event::MessagesChanged { chat: ANA.into() });
            world
                .store
                .upsert_message(&text_message(BIA, "n2", false, T0 + 4001, "b"))
                .unwrap();
            world.emit(Event::MessagesChanged { chat: BIA.into() });
        });
        let backend = backend.exit_after_startup();
        let (_, out) = exec(&backend, &["listen", "--chat", "bia"]);
        assert_eq!(out.lines().count(), 1, "{out}");
        assert!(out.contains("\"id\":\"n2\""));
    }

    #[test]
    fn listen_stops_cleanly_on_ctrl_c() {
        let backend = FakeBackend::new(store());
        let cli = Cli::try_parse_from(["emberzap-cli", "listen"]).unwrap();
        let stop: Arc<AtomicBool> = Arc::default();
        let flag = Arc::clone(&stop);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        let mut out = Vec::new();
        let mut ctx = Context {
            backend: &backend,
            zone: brt(),
            out: &mut out,
            stop,
            now: T0,
            default_timeout: None,
            quiet: true,
        };
        run(&cli, &mut ctx).unwrap();
        assert!(matches!(backend.received().last(), Some(Command::Shutdown)));
    }

    #[test]
    fn pair_shows_qr_then_finishes_online() {
        let backend = FakeBackend::new(store()).with_states(vec![
            ConnectionState::WaitingForQr {
                code: "2@abc".into(),
                expires_in_secs: 20,
            },
            ConnectionState::Syncing,
            ConnectionState::Online,
        ]);
        let (r, out) = exec(&backend, &["pair"]);
        r.unwrap();
        assert!(out.contains('█') || out.contains('▀'), "{out}");
        assert!(out.ends_with("Pareado e conectado.\n"), "{out}");
    }

    #[test]
    fn pair_with_phone_requests_code() {
        let backend = FakeBackend::new(store())
            .with_states(vec![ConnectionState::WaitingForQr {
                code: "2@abc".into(),
                expires_in_secs: 20,
            }])
            .on_command(|command, world| {
                if let Command::RequestPairingCode { phone } = command {
                    assert_eq!(phone, "5511999998888");
                    world.emit(Event::Connection(ConnectionState::PairingCode {
                        code: "ABCD1234".into(),
                        expires_in_secs: 60,
                    }));
                    world.emit(Event::Connection(ConnectionState::Online));
                }
            });
        let (r, out) = exec(&backend, &["pair", "--phone", "+55 11 99999-8888"]);
        r.unwrap();
        assert!(out.contains("Código de pareamento: ABCD-1234"), "{out}");
        assert!(!out.contains('█'));
    }

    #[test]
    fn logout_sends_command_and_waits() {
        let backend = FakeBackend::new(store()).on_command(|command, world| {
            if matches!(command, Command::Logout) {
                world.emit(Event::Connection(ConnectionState::LoggedOut));
            }
        });
        let (r, out) = exec(&backend, &["logout"]);
        r.unwrap();
        assert!(out.contains("Sessão desconectada"), "{out}");
        assert!(
            backend
                .received()
                .iter()
                .any(|c| matches!(c, Command::Logout))
        );
    }

    #[test]
    fn export_media_downloads_missing_files() {
        let dir = crate::testkit::temp_path("midias");
        std::fs::create_dir_all(&dir).unwrap();
        let store = store();
        let media = |id: &str, ts| {
            crate::testkit::message(
                ANA,
                id,
                false,
                ts,
                MessageContent::Media(emberzap_core::Media {
                    kind: MediaKind::Image,
                    mime: "image/jpeg".into(),
                    file_name: None,
                    size: None,
                    caption: None,
                    duration_secs: None,
                    width: None,
                    height: None,
                    thumbnail: None,
                    local_path: None,
                    opaque: vec![1],
                }),
            )
        };
        store.upsert_message(&media("p1", T0 + 100)).unwrap();
        store.upsert_message(&media("p2", T0 + 101)).unwrap();
        let target = dir.clone();
        let backend = FakeBackend::new(store).on_command(move |command, world| {
            if let Command::DownloadMedia { key } = command {
                let path = target.join(format!("IMG-{}.jpg", key.id));
                std::fs::write(&path, b"x").unwrap();
                world.store.set_media_path(key, &path).unwrap();
                world.emit(Event::MediaDownloaded {
                    key: key.clone(),
                    path,
                });
            }
        });
        let (r, out) = exec(&backend, &["export", "ana", "--format", "txt", "--media"]);
        let _ = std::fs::remove_dir_all(&dir);
        r.unwrap();
        assert!(out.contains("Ana: IMG-p1.jpg (arquivo anexado)"), "{out}");
        assert!(out.contains("Ana: IMG-p2.jpg (arquivo anexado)"), "{out}");
        assert_eq!(backend.connect_count(), 1);
    }

    #[test]
    fn infers_media_kind_from_extension() {
        assert_eq!(infer_media_kind(Path::new("a.JPG")), MediaKind::Image);
        assert_eq!(infer_media_kind(Path::new("a.mp4")), MediaKind::Video);
        assert_eq!(infer_media_kind(Path::new("a.opus")), MediaKind::Voice);
        assert_eq!(infer_media_kind(Path::new("a.pdf")), MediaKind::Document);
    }
}
