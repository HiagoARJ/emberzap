//! Execução dos comandos vindos da interface.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use emberzap_core::{
    ChatPatch, ChatStore, Command, Contact, Event, Jid as JidText, MAX_PINNED, Media, MediaKind,
    Message, MessageContent, MessageKey, MessageStatus, PIN_LIMIT_MESSAGE, PrivacySetting,
    PrivacySettings, PrivacyValue, Profile, Quoted, Reply,
};
use whatsapp_rust::http::HttpRequest;
use whatsapp_rust::proto_helpers::{MessageBuilderExt as _, build_quote_context};
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::wacore::iq::privacy as wa_privacy;
use whatsapp_rust::wacore_binary::JidExt as _;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{ChatStateType, Jid, RevokeType, SendOptions};

use crate::convert::{decode_media_opaque, encode_media_opaque};
use crate::ctx::Ctx;
use crate::media::{self, MediaProto, OutgoingMedia, UploadedBlob};
use whatsapp_rust::buffa::MessageField;

/// Teto de mensagens recebidas confirmadas como lidas de uma vez; acima disso
/// o telefone já considera o chat lido pela mais recente.
const MAX_READ_RECEIPTS: usize = 500;

pub(crate) async fn handle(ctx: &Ctx, command: Command) {
    let (context, result) = match command {
        Command::SendText { chat, text, quoted } => {
            ("Enviar mensagem", send_text(ctx, chat, text, quoted).await)
        }
        Command::SendMedia {
            chat,
            path,
            kind,
            caption,
        } => (
            "Enviar mídia",
            send_media(ctx, chat, path, kind, caption, None).await,
        ),
        Command::SendSoundSticker {
            chat,
            sticker,
            sound,
        } => (
            "Enviar figurinha com som",
            send_media(ctx, chat, sticker, MediaKind::Sticker, None, Some(sound)).await,
        ),
        Command::MarkRead { chat } => ("Marcar como lida", mark_read(ctx, chat).await),
        Command::MarkPlayed { key } => ("Marcar áudio como ouvido", mark_played(ctx, key).await),
        Command::DownloadMedia { key } => {
            if key.chat == emberzap_core::STATUS_BROADCAST {
                crate::status::request_download(ctx, key);
                return;
            }
            // Pela fila (sem duplicar um download em andamento). Falha vira só
            // `MediaFailed`, sem `Error`: ela pertence à bolha da mensagem.
            crate::autodownload::request(ctx, key, crate::autodownload::Origin::Manual);
            return;
        }
        Command::React { key, emoji } => ("Reagir", react(ctx, key, emoji).await),
        Command::Revoke { key } => ("Apagar para todos", revoke(ctx, key).await),
        Command::Pin {
            key,
            pinned,
            duration_secs,
        } => (
            if pinned { "Fixar" } else { "Desafixar" },
            pin(ctx, key, pinned, duration_secs).await,
        ),
        Command::Edit { key, text } => ("Editar mensagem", edit(ctx, key, text).await),
        Command::SetTyping { chat, typing } => {
            set_typing(ctx, &chat, typing).await;
            return;
        }
        Command::SubscribePresence { jid } => {
            ("Acompanhar presença", subscribe_presence(ctx, &jid).await)
        }
        Command::FetchAvatar { jid } => ("Baixar foto de perfil", fetch_avatar(ctx, jid).await),
        Command::MarkUnread { chat } => ("Marcar como não lida", mark_unread(ctx, chat).await),
        Command::SetPinned { chat, pinned } => {
            ("Fixar conversa", set_pinned(ctx, chat, pinned).await)
        }
        Command::SetArchived { chat, archived } => {
            ("Arquivar conversa", set_archived(ctx, chat, archived).await)
        }
        Command::SetMuted { chat, until } => {
            ("Silenciar conversa", set_muted(ctx, chat, until).await)
        }
        Command::DeleteChat { chat } => ("Apagar conversa", delete_chat(ctx, chat).await),
        Command::ClearChat { chat } => ("Limpar conversa", clear_chat(ctx, chat).await),
        Command::DeleteForMe { keys } => ("Apagar para mim", delete_for_me(ctx, keys).await),
        Command::SetChatDisappearing { chat, secs, reply } => {
            answer(&reply, set_chat_disappearing(ctx, chat, secs).await);
            return;
        }
        Command::GetProfile { reply } => {
            answer(&reply, get_profile(ctx).await);
            return;
        }
        Command::SetPushName { name, reply } => {
            answer(&reply, set_push_name(ctx, name).await);
            return;
        }
        Command::SetAbout { text, reply } => {
            let result = ctx.client.profile().set_status_text(&text).await;
            answer(&reply, result.context("o WhatsApp não aceitou o recado"));
            return;
        }
        Command::SetProfilePicture { jpeg, reply } => {
            answer(&reply, set_profile_picture(ctx, jpeg).await);
            return;
        }
        Command::RemoveProfilePicture { reply } => {
            answer(&reply, remove_profile_picture(ctx).await);
            return;
        }
        Command::GetPrivacy { reply } => {
            answer(&reply, get_privacy(ctx).await);
            return;
        }
        Command::SetPrivacy {
            setting,
            value,
            reply,
        } => {
            let result = ctx
                .client
                .set_privacy_setting(privacy_category(setting), wa_privacy_value(value))
                .await
                .map(|_| ())
                .context("o WhatsApp não aceitou a configuração de privacidade");
            answer(&reply, result);
            return;
        }
        Command::SetDefaultDisappearing { secs, reply } => {
            answer(&reply, set_default_disappearing(ctx, secs).await);
            return;
        }
        Command::GetBlocklist { reply } => {
            answer(&reply, get_blocklist(ctx).await);
            return;
        }
        Command::Block { jid, reply } => {
            let result = match parse_jid(&jid) {
                Ok(target) => ctx
                    .client
                    .blocking()
                    .block(&target)
                    .await
                    .context("o WhatsApp não aceitou o bloqueio"),
                Err(e) => Err(e),
            };
            answer(&reply, result);
            return;
        }
        Command::Unblock { jid, reply } => {
            let result = match parse_jid(&jid) {
                Ok(target) => ctx
                    .client
                    .blocking()
                    .unblock(&target)
                    .await
                    .context("o WhatsApp não aceitou o desbloqueio"),
                Err(e) => Err(e),
            };
            answer(&reply, result);
            return;
        }
        Command::Call(call) => {
            crate::calls::handle(ctx, call).await;
            return;
        }
        Command::Status(command) => {
            crate::status::handle(ctx, command).await;
            return;
        }
        Command::Channel(command) => {
            crate::channels::handle(ctx, command).await;
            return;
        }
        Command::ChatMenu(command) => {
            crate::chat_menu::handle(ctx, command).await;
            return;
        }
        Command::Media(command) => {
            crate::stickers::handle(ctx, command).await;
            return;
        }
        // Tratados pelo módulo de conexão.
        Command::RequestPairingCode { .. }
        | Command::Reconnect
        | Command::Logout
        | Command::Shutdown => return,
    };
    if let Err(err) = result {
        ctx.error(context, format!("{err:#}"));
    }
}

/// Entrega o resultado de um comando com resposta (erro já em texto para a interface).
fn answer<T>(reply: &Reply<T>, result: Result<T>) {
    if let Err(err) = &result {
        log::warn!("comando com resposta falhou: {err:#}");
    }
    reply.send(result.map_err(|err| format!("{err:#}")));
}

/// Roda uma operação do armazenamento fora do executor: a implementação é
/// SQLite síncrono e pode esperar por disco ou por lock.
pub(crate) async fn with_store<T, F>(ctx: &Ctx, op: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce(&dyn ChatStore) -> Result<T> + Send + 'static,
{
    let store = ctx.store.clone();
    tokio::task::spawn_blocking(move || op(&*store))
        .await
        .map_err(|err| anyhow!("tarefa do armazenamento interrompida: {err}"))?
}

pub(crate) async fn blocking<T, F>(op: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T> + Send + 'static,
{
    tokio::task::spawn_blocking(op)
        .await
        .map_err(|err| anyhow!("tarefa de arquivo interrompida: {err}"))?
}

pub(crate) fn parse_jid(jid: &str) -> Result<Jid> {
    jid.parse::<Jid>()
        .map_err(|err| anyhow!("JID inválido {jid:?}: {err}"))
}

/// JID da própria conta sem sufixo de dispositivo. O número (PN) é preferido
/// porque é a identidade que o resto do app exibe; o LID só entra quando a
/// sessão ainda não conhece o número.
pub(crate) fn own_jid(ctx: &Ctx) -> Result<JidText> {
    ctx.client
        .pn()
        .or_else(|| ctx.client.lid())
        .map(|jid| jid.to_non_ad().to_string())
        .ok_or_else(|| anyhow!("a conta não está conectada"))
}

pub(crate) fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

async fn load_message(ctx: &Ctx, key: &MessageKey) -> Result<Message> {
    let lookup = key.clone();
    with_store(ctx, move |store| store.get_message(&lookup))
        .await?
        .ok_or_else(|| anyhow!("mensagem não encontrada no histórico local"))
}

pub(crate) fn outgoing_message(
    key: MessageKey,
    sender: JidText,
    content: MessageContent,
) -> Message {
    Message {
        key,
        sender,
        sender_name: None,
        timestamp: now_secs(),
        content,
        status: MessageStatus::Pending,
        quoted: None,
        reactions: Vec::new(),
        edited: false,
    }
}

/// Grava a mensagem pendente e avisa a interface, que já desenha a bolha.
pub(crate) async fn store_pending(ctx: &Ctx, message: Message) -> Result<()> {
    let chat = message.key.chat.clone();
    with_store(ctx, move |store| store.upsert_message(&message).map(|_| ())).await?;
    ctx.emit(Event::MessagesChanged { chat });
    ctx.emit(Event::ChatsChanged);
    Ok(())
}

async fn set_status(ctx: &Ctx, key: &MessageKey, status: MessageStatus) {
    let target = key.clone();
    match with_store(ctx, move |store| store.set_message_status(&target, status)).await {
        Ok(()) => ctx.emit(Event::MessagesChanged {
            chat: key.chat.clone(),
        }),
        Err(err) => ctx.error("Atualizar status da mensagem", format!("{err:#}")),
    }
}

/// Envia com o id já gravado no armazenamento, para que os recibos de entrega
/// que chegarem depois encontrem a mesma mensagem.
pub(crate) async fn deliver(
    ctx: &Ctx,
    to: Jid,
    message: wa::Message,
    key: &MessageKey,
) -> Result<()> {
    let mut options = SendOptions::default().with_message_id(key.id.clone());
    // Em conversa com mensagens temporárias a mensagem leva o prazo; sem ele
    // o outro lado a guardaria para sempre.
    let chat = key.chat.clone();
    match with_store(ctx, move |store| store.chat_ephemeral(&chat)).await {
        Ok(Some(seconds)) => options = options.with_ephemeral_expiration(seconds),
        Ok(None) => {}
        Err(err) => log::warn!("prazo das mensagens temporárias indisponível: {err:#}"),
    }
    match ctx
        .client
        .send_message_with_options(to, message, options)
        .await
    {
        Ok(_) => {
            set_status(ctx, key, MessageStatus::Sent).await;
            Ok(())
        }
        Err(err) => {
            set_status(ctx, key, MessageStatus::Failed).await;
            Err(err).context("o servidor não aceitou a mensagem")
        }
    }
}

async fn send_text(
    ctx: &Ctx,
    chat: JidText,
    text: String,
    quoted: Option<MessageKey>,
) -> Result<()> {
    if text.trim().is_empty() {
        return Ok(());
    }
    let to = parse_jid(&chat)?;
    let me = own_jid(ctx)?;

    let quote = match quoted {
        Some(key) => match load_message(ctx, &key).await {
            Ok(original) => Some(quote_parts(&original, &chat)),
            // Melhor enviar sem a citação do que perder o que o usuário digitou.
            Err(err) => {
                log::warn!("citação ignorada: {err:#}");
                None
            }
        },
        None => None,
    };

    // `text` vai para o WhatsApp (menção no endereço do grupo, LID em grupo por LID); `shown`
    // fica guardado aqui, com o número, que é o que a interface sabe trocar pelo nome.
    let (text, shown, mentions) = if to.is_group() {
        group_mentions(ctx, &to, text).await
    } else {
        (text.clone(), text, Vec::new())
    };

    // A lib aceita o id por `SendOptions`, então ele nasce aqui e a mensagem
    // pendente já fica com o id definitivo, sem troca posterior.
    let key = MessageKey {
        chat,
        id: ctx.client.generate_message_id(),
        from_me: true,
    };
    let mut pending = outgoing_message(key.clone(), me, MessageContent::Text(shown));
    pending.quoted = quote.as_ref().map(|(_, quoted)| quoted.clone());
    store_pending(ctx, pending).await?;

    let context = match quote {
        Some((context, _)) => Some(context),
        None if !mentions.is_empty() => Some(wa::ContextInfo::default()),
        None => None,
    };
    let message = match context {
        Some(mut context) => {
            context.mentioned_jid = mentions;
            wa::Message::text_with_context(text, context)
        }
        None => wa::Message::text(text),
    };
    deliver(ctx, to, message, &key).await
}

/// Usuários citados com "@" no texto (`@<5–20 dígitos>` que não esteja colado a letra ou
/// número), na ordem e sem repetir. É assim que a interface põe uma menção escolhida da lista.
fn mention_users(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (at, _) in text.match_indices('@') {
        let glued = text[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
        let digits: String = text[at + 1..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        let next_glued = text[at + 1 + digits.len()..]
            .chars()
            .next()
            .is_some_and(char::is_alphanumeric);
        if !glued && !next_glued && (5..=20).contains(&digits.len()) && !out.contains(&digits) {
            out.push(digits);
        }
    }
    out
}

/// Menções de uma mensagem de grupo: o `mentionedJid` de cada `@<usuário>` do texto, no
/// endereço que o grupo usa. Em grupo por LID o número vira o LID, senão o LID conhecido vira o
/// número; sem o mapeamento, fica como veio. Até 13 dígitos é telefone.
///
/// Devolve o texto para o WhatsApp (no endereço do grupo), o texto para guardar aqui (sempre
/// com o número quando ele é conhecido: a interface troca número por nome, não LID) e os JIDs.
async fn group_mentions(ctx: &Ctx, group: &Jid, text: String) -> (String, String, Vec<String>) {
    let users = mention_users(&text);
    if users.is_empty() {
        return (text.clone(), text, Vec::new());
    }
    let lid_group = group_uses_lid(ctx, group).await;
    let (mut wire, mut shown) = (text.clone(), text);
    let mut jids = Vec::with_capacity(users.len());
    for user in users {
        let is_lid = user.len() > 13;
        let jid = if is_lid {
            Jid::lid(user.as_str())
        } else {
            Jid::pn(user.as_str())
        };
        let entry = ctx.client.get_lid_pn_entry(&jid).await.ok().flatten();
        let phone = entry.as_ref().map(|e| e.phone_number.to_string());
        let target = match (lid_group, is_lid, entry) {
            (true, false, Some(entry)) => Jid::lid(&*entry.lid),
            (false, true, Some(entry)) => Jid::pn(&*entry.phone_number),
            _ => jid,
        };
        let token = format!("@{user}");
        if target.user != user.as_str() {
            wire = wire.replace(&token, &format!("@{}", target.user));
        }
        if let Some(phone) = phone.filter(|p| *p != user) {
            shown = shown.replace(&token, &format!("@{phone}"));
        }
        jids.push(target.to_string());
    }
    (wire, shown, jids)
}

/// `ContextInfo` da resposta e o resumo exibido acima da bolha. `target` é a conversa para
/// onde a resposta vai: se a citada é de outra (responder em particular a uma mensagem de
/// grupo), o `remote_jid` leva o grupo, e quem recebe vê "Nome · Grupo" na citação.
pub(crate) fn quote_parts(original: &Message, target: &str) -> (wa::ContextInfo, Quoted) {
    let body = quoted_body(&original.content);
    let cross_chat = original.key.chat != target;
    let mut context = build_quote_context(original.key.id.clone(), original.sender.clone(), &body);
    if cross_chat {
        context.remote_jid = Some(original.key.chat.clone());
    }
    let quoted = Quoted {
        id: original.key.id.clone(),
        sender: original.sender.clone(),
        preview: original.content.preview(),
        chat: cross_chat.then(|| original.key.chat.clone()),
    };
    (context, quoted)
}

/// Reconstrói o corpo citado a partir do armazenamento. Mídia volta com o
/// submessage original (miniatura inclusa); o resto vira texto do resumo.
fn quoted_body(content: &MessageContent) -> wa::Message {
    match content {
        MessageContent::Text(text) => wa::Message::text(text.clone()),
        MessageContent::Media(media) => match decode_media_opaque(&media.opaque) {
            Ok(proto) => media::proto_message(proto, None),
            Err(_) => wa::Message::text(content.preview()),
        },
        MessageContent::Location {
            latitude,
            longitude,
            name,
        } => wa::Message {
            location_message: whatsapp_rust::waproto::buffa::MessageField::some(
                wa::message::LocationMessage {
                    degrees_latitude: Some(*latitude),
                    degrees_longitude: Some(*longitude),
                    name: name.clone(),
                    ..Default::default()
                },
            ),
            ..Default::default()
        },
        other => wa::Message::text(other.preview()),
    }
}

/// Arquivo lido e analisado, pronto para upload.
struct PreparedMedia {
    kind: MediaKind,
    bytes: Vec<u8>,
    size: u64,
    meta: OutgoingMedia,
}

/// Lê e analisa o arquivo (bloqueante). Pode trocar o tipo pedido quando o
/// arquivo não serve para ele, em vez de mandar algo que o telefone não abre.
fn prepare_media(path: &Path, kind: MediaKind, caption: Option<String>) -> Result<PreparedMedia> {
    let mut bytes =
        std::fs::read(path).with_context(|| format!("não foi possível ler {}", path.display()))?;
    if bytes.is_empty() {
        bail!("o arquivo está vazio");
    }
    let mime = media::mime_for_path(path);
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned);
    let mut meta = OutgoingMedia {
        mime: mime.to_owned(),
        caption: caption.filter(|c| !c.trim().is_empty()),
        file_name,
        ..Default::default()
    };

    let kind = match kind {
        MediaKind::Image => match media::inspect_image(&bytes) {
            Ok(info) => {
                meta.width = Some(info.width);
                meta.height = Some(info.height);
                meta.thumbnail = info.thumbnail;
                MediaKind::Image
            }
            Err(err) => {
                log::info!("imagem não decodificável, enviando como documento: {err:#}");
                MediaKind::Document
            }
        },
        MediaKind::Video | MediaKind::Gif => {
            if mime.starts_with("video/") {
                let info = media::mp4_info(&bytes);
                meta.duration_secs = info.duration_secs;
                meta.width = info.width;
                meta.height = info.height;
                kind
            } else {
                // GIF animado de verdade exige MP4; sem transcodificar, o
                // arquivo vai intacto como documento para não perder a animação.
                log::info!("{mime} não é vídeo, enviando como documento");
                MediaKind::Document
            }
        }
        MediaKind::Audio | MediaKind::Voice => {
            let is_ogg = mime == "audio/ogg";
            // Decodifica o arquivo inteiro: duração exata para qualquer
            // formato e a forma de onda que o telefone desenha na nota de voz.
            match emberzap_media::probe(path) {
                Ok(info) => {
                    meta.duration_secs = Some(info.duration_secs).filter(|&s| s > 0);
                    if kind == MediaKind::Voice && is_ogg {
                        meta.waveform = Some(info.waveform.to_vec());
                    }
                }
                Err(err) => log::debug!("áudio não decodificável: {err:#}"),
            }
            if is_ogg && meta.duration_secs.is_none() {
                meta.duration_secs = media::ogg_opus_duration_secs(&bytes);
            }
            if kind == MediaKind::Voice && !is_ogg {
                // Nota de voz só toca no telefone se for Ogg/Opus.
                log::info!("{mime} não é Ogg/Opus, enviando como áudio comum");
                MediaKind::Audio
            } else {
                kind
            }
        }
        MediaKind::Document => MediaKind::Document,
        MediaKind::Sticker => {
            let sticker = media::prepare_sticker(bytes).context("figurinha inválida")?;
            bytes = sticker.webp;
            meta.mime = "image/webp".to_owned();
            meta.width = Some(sticker.width);
            meta.height = Some(sticker.height);
            meta.caption = None;
            MediaKind::Sticker
        }
    };
    if kind != MediaKind::Document {
        meta.file_name = None;
    }
    let size = bytes.len() as u64;
    Ok(PreparedMedia {
        kind,
        bytes,
        size,
        meta,
    })
}

fn media_content(prepared: &PreparedMedia, path: PathBuf, opaque: Vec<u8>) -> MessageContent {
    let meta = &prepared.meta;
    MessageContent::Media(Media {
        kind: prepared.kind,
        mime: meta.mime.clone(),
        file_name: meta.file_name.clone(),
        size: Some(prepared.size),
        caption: meta.caption.clone(),
        duration_secs: meta.duration_secs,
        width: meta.width,
        height: meta.height,
        thumbnail: meta.thumbnail.clone(),
        local_path: Some(path),
        opaque,
    })
}

async fn send_media(
    ctx: &Ctx,
    chat: JidText,
    path: PathBuf,
    kind: MediaKind,
    caption: Option<String>,
    sound: Option<PathBuf>,
) -> Result<()> {
    let to = parse_jid(&chat)?;
    let me = own_jid(ctx)?;
    let source = path.clone();
    let mut prepared = blocking(move || prepare_media(&source, kind, caption)).await?;

    // A bolha aparece antes do upload (que pode demorar); `opaque` fica vazio
    // até o upload terminar e é preenchido na segunda gravação.
    let key = MessageKey {
        chat,
        id: ctx.client.generate_message_id(),
        from_me: true,
    };
    let mut pending = outgoing_message(
        key.clone(),
        me,
        media_content(&prepared, path.clone(), Vec::new()),
    );
    store_pending(ctx, pending.clone()).await?;

    let upload = ctx
        .client
        .upload(
            std::mem::take(&mut prepared.bytes),
            media::upload_media_type(prepared.kind),
            UploadOptions::default(),
        )
        .await;
    let upload = match upload {
        Ok(upload) => upload,
        Err(err) => {
            set_status(ctx, &key, MessageStatus::Failed).await;
            return Err(err).context("falha no upload");
        }
    };

    let mut proto = media::build_proto(
        prepared.kind,
        UploadedBlob::from(upload),
        prepared.meta.clone(),
    );
    if let (Some(sound), MediaProto::Sticker(sticker)) = (sound, &mut proto) {
        match upload_sticker_sound(ctx, &key, &sound).await {
            Ok(audio) => sticker.audio_message = MessageField::some(audio),
            Err(err) => {
                set_status(ctx, &key, MessageStatus::Failed).await;
                return Err(err.context("falha no upload do som da figurinha"));
            }
        }
    }
    pending.content = media_content(&prepared, path, encode_media_opaque(&proto));
    with_store(ctx, move |store| store.upsert_message(&pending).map(|_| ())).await?;

    deliver(ctx, to, media::proto_message(proto, None), &key).await
}

/// Sobe o som (Ogg/Opus, já no formato do WhatsApp) da figurinha `key` e guarda uma cópia em
/// `media\stickers\som\<id>.ogg`, o mesmo lugar onde o som recebido fica depois de baixado.
pub(crate) async fn upload_sticker_sound(
    ctx: &Ctx,
    key: &MessageKey,
    sound: &Path,
) -> Result<wa::message::AudioMessage> {
    let source = sound.to_owned();
    let bytes = blocking(move || {
        std::fs::read(&source).with_context(|| format!("não foi possível ler {}", source.display()))
    })
    .await?;
    let duration_secs = media::ogg_opus_duration_secs(&bytes);
    let cache = crate::storage::sticker_sound_path(&ctx.media_dir, &key.id);
    let copy = bytes.clone();
    if let Err(e) = blocking(move || {
        if let Some(dir) = cache.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Ok(std::fs::write(&cache, copy)?)
    })
    .await
    {
        log::debug!("cópia local do som da figurinha não gravada: {e:#}");
    }
    let upload = ctx
        .client
        .upload(
            bytes,
            media::upload_media_type(MediaKind::Audio),
            UploadOptions::default(),
        )
        .await?;
    let meta = media::OutgoingMedia {
        mime: emberzap_media::VOICE_MIME.to_owned(),
        duration_secs,
        ..Default::default()
    };
    match media::build_proto(MediaKind::Audio, UploadedBlob::from(upload), meta) {
        MediaProto::Audio(mut audio) => {
            audio.ptt = None;
            Ok(audio)
        }
        _ => bail!("o som da figurinha não virou áudio"),
    }
}

/// Parte do id que pode ir num nome de arquivo.
pub(crate) fn safe_file_id(id: &str) -> String {
    id.chars()
        .filter(char::is_ascii_alphanumeric)
        .take(64)
        .collect()
}

/// Grava "reproduzida" na mensagem de voz recebida e manda o recibo `played` (em grupo, com o
/// participante, como o recibo de leitura). Já ouvida não manda de novo.
async fn mark_played(ctx: &Ctx, key: MessageKey) -> Result<()> {
    if key.from_me {
        return Ok(());
    }
    let lookup = key.clone();
    let Some(message) = with_store(ctx, move |store| store.get_message(&lookup)).await? else {
        return Ok(());
    };
    if message.status == MessageStatus::Played {
        return Ok(());
    }
    set_status(ctx, &key, MessageStatus::Played).await;
    let chat = parse_jid(&key.chat)?;
    let sender = if chat.is_group() {
        Some(parse_jid(&message.sender)?)
    } else {
        None
    };
    let (to, participant) = receipt_target(ctx, &chat, sender).await;
    ctx.client
        .mark_as_played(&to, participant.as_ref(), &[key.id.as_str()])
        .await
        .context("o recibo de áudio ouvido não foi enviado")
}

/// Endereço para recibos de leitura/reprodução. O app grava conversas e remetentes pelo número,
/// mas o WhatsApp hoje entrega as conversas diretas (e os participantes de grupos novos) pelo
/// LID, e o recibo precisa voltar pelo mesmo endereço, como o WhatsApp Web faz: mandado para o
/// número, ele não chega a quem enviou e a mensagem não aparece como lida/ouvida.
/// Sem o mapeamento conhecido, fica o número.
async fn receipt_address(ctx: &Ctx, jid: Jid) -> Jid {
    if !jid.is_pn() {
        return jid;
    }
    match ctx.client.get_lid_pn_entry(&jid).await {
        Ok(Some(entry)) => Jid::lid(&*entry.lid),
        _ => jid,
    }
}

/// Grupo endereçado por LID (o participante do recibo vai como LID).
async fn group_uses_lid(ctx: &Ctx, group: &Jid) -> bool {
    use whatsapp_rust::wacore::iq::groups::AddressingMode;
    matches!(
        ctx.client.groups().query_info(group).await,
        Ok(info) if info.addressing_mode == AddressingMode::Lid
    )
}

/// Conversa e participante do recibo, já no endereço que o WhatsApp usa.
async fn receipt_target(ctx: &Ctx, chat: &Jid, sender: Option<Jid>) -> (Jid, Option<Jid>) {
    if chat.is_group() {
        let sender = match sender {
            Some(sender) if group_uses_lid(ctx, chat).await => {
                Some(receipt_address(ctx, sender).await)
            }
            other => other,
        };
        (chat.clone(), sender)
    } else if chat.is_status_broadcast() {
        (chat.clone(), sender)
    } else {
        (receipt_address(ctx, chat.clone()).await, sender)
    }
}

async fn mark_read(ctx: &Ctx, chat: JidText) -> Result<()> {
    let chat_jid = parse_jid(&chat)?;
    let lookup = chat.clone();
    let Some(row) = with_store(ctx, move |store| store.get_chat(&lookup)).await? else {
        return Ok(());
    };
    if row.unread == 0 {
        return Ok(());
    }
    let unread = (row.unread as usize).min(MAX_READ_RECEIPTS);

    // Mensagens próprias se intercalam com as recebidas, então a janela lida
    // é maior que o número de não lidas.
    let window = (unread * 2).max(50);
    let lookup = chat.clone();
    let recent = with_store(ctx, move |store| store.list_messages(&lookup, None, window)).await?;
    let mut received: Vec<&Message> = recent
        .iter()
        .filter(|m| !m.key.from_me && !matches!(m.content, MessageContent::System(_)))
        .collect();
    let skip = received.len().saturating_sub(unread);
    received.drain(..skip);

    // Em grupos e status o recibo leva o participante, então vai um por
    // remetente; em conversa direta vai um só.
    let needs_participant = chat_jid.is_group() || chat_jid.is_status_broadcast();
    let mut by_sender: BTreeMap<Option<&str>, Vec<&str>> = BTreeMap::new();
    for message in &received {
        let sender = needs_participant.then_some(message.sender.as_str());
        by_sender
            .entry(sender)
            .or_default()
            .push(message.key.id.as_str());
    }

    let mut failure = None;
    for (sender, ids) in by_sender {
        let sender = match sender.map(parse_jid).transpose() {
            Ok(sender) => sender,
            Err(err) => {
                failure = Some(err);
                continue;
            }
        };
        let (to, participant) = receipt_target(ctx, &chat_jid, sender).await;
        if let Err(err) = ctx
            .client
            .mark_as_read(&to, participant.as_ref(), &ids)
            .await
        {
            failure = Some(err);
        }
    }

    // O usuário já viu as mensagens; zera localmente mesmo se algum recibo
    // falhou, para o contador não ficar preso.
    let patch = ChatPatch {
        unread: Some(0),
        ..Default::default()
    };
    with_store(ctx, move |store| store.patch_chat(&chat, &patch)).await?;
    ctx.emit(Event::ChatsChanged);

    // Recibo não desfaz um "marcar como não lida" feito no celular (a bolinha sem
    // número); a ação de app state desfaz, e é o que o WhatsApp Web manda ao abrir.
    let range = last_message_range(ctx, &chat_jid).await;
    if let Err(err) = ctx
        .client
        .chat_actions()
        .mark_chat_as_read(&chat_jid, true, range)
        .await
    {
        log::debug!("marcar como lida no app state falhou: {err}");
    }

    match failure {
        Some(err) => Err(err).context("recibo de leitura não enviado"),
        None => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// Ações de conversa (app state, sincronizadas com o celular)

/// Faixa de mensagens que acompanha arquivar/limpar/apagar/marcar: a última mensagem da
/// conversa. O celular a usa para resolver conflitos (ex.: mensagem nova chegou depois de
/// arquivar); sem ela a ação também vale, só sem essa proteção.
async fn last_message_range(
    ctx: &Ctx,
    chat: &Jid,
) -> Option<whatsapp_rust::SyncActionMessageRange> {
    let lookup = chat.to_non_ad_string();
    let last = with_store(ctx, move |store| store.list_messages(&lookup, None, 1))
        .await
        .ok()?
        .pop()?;
    let participant = if chat.is_group() && !last.key.from_me {
        parse_jid(&last.sender).ok()
    } else {
        None
    };
    let key = whatsapp_rust::message_key(
        last.key.id.clone(),
        chat,
        last.key.from_me,
        participant.as_ref(),
    );
    Some(whatsapp_rust::message_range(
        last.timestamp,
        None,
        vec![(key, last.timestamp)],
    ))
}

/// Grava `patch` antes de enviar (a interface reage na hora) e, se o envio falhar, grava
/// `undo` e devolve o erro.
async fn optimistic<F>(
    ctx: &Ctx,
    chat: &str,
    patch: ChatPatch,
    undo: ChatPatch,
    send: F,
) -> Result<()>
where
    F: std::future::Future<Output = Result<()>>,
{
    let target = chat.to_owned();
    with_store(ctx, move |store| store.patch_chat(&target, &patch)).await?;
    ctx.emit(Event::ChatsChanged);
    match send.await {
        Ok(()) => Ok(()),
        Err(err) => {
            let target = chat.to_owned();
            if let Err(undo_err) =
                with_store(ctx, move |store| store.patch_chat(&target, &undo)).await
            {
                log::warn!("não deu para desfazer a ação na conversa: {undo_err:#}");
            }
            ctx.emit(Event::ChatsChanged);
            Err(err)
        }
    }
}

async fn existing_chat(ctx: &Ctx, chat: &str) -> Result<emberzap_core::Chat> {
    let lookup = chat.to_owned();
    with_store(ctx, move |store| store.get_chat(&lookup))
        .await?
        .ok_or_else(|| anyhow!("conversa não encontrada"))
}

async fn mark_unread(ctx: &Ctx, chat: JidText) -> Result<()> {
    let jid = parse_jid(&chat)?;
    let row = existing_chat(ctx, &chat).await?;
    let range = last_message_range(ctx, &jid).await;
    let patch = ChatPatch {
        unread: Some(row.unread.max(1)),
        ..Default::default()
    };
    let undo = ChatPatch {
        unread: Some(row.unread),
        ..Default::default()
    };
    optimistic(ctx, &chat, patch, undo, async {
        ctx.client
            .chat_actions()
            .mark_chat_as_read(&jid, false, range)
            .await
            .context("o WhatsApp não aceitou marcar como não lida")
    })
    .await
}

async fn set_pinned(ctx: &Ctx, chat: JidText, pinned: bool) -> Result<()> {
    let jid = parse_jid(&chat)?;
    let row = existing_chat(ctx, &chat).await?;
    if pinned && !row.pinned {
        let target = chat.clone();
        let others = with_store(ctx, move |store| {
            Ok(store
                .list_chats()?
                .iter()
                .filter(|c| c.pinned && c.jid != target)
                .count())
        })
        .await?;
        if others >= MAX_PINNED {
            bail!(PIN_LIMIT_MESSAGE);
        }
    }
    let patch = ChatPatch {
        pinned: Some(pinned),
        ..Default::default()
    };
    let undo = ChatPatch {
        pinned: Some(row.pinned),
        ..Default::default()
    };
    optimistic(ctx, &chat, patch, undo, async {
        let actions = ctx.client.chat_actions();
        let sent = if pinned {
            actions.pin_chat(&jid).await
        } else {
            actions.unpin_chat(&jid).await
        };
        sent.context("o WhatsApp não aceitou fixar a conversa")
    })
    .await
}

async fn set_archived(ctx: &Ctx, chat: JidText, archived: bool) -> Result<()> {
    let jid = parse_jid(&chat)?;
    let row = existing_chat(ctx, &chat).await?;
    let range = last_message_range(ctx, &jid).await;
    // Como no celular: arquivar desafixa.
    let patch = ChatPatch {
        archived: Some(archived),
        pinned: (archived && row.pinned).then_some(false),
        ..Default::default()
    };
    let undo = ChatPatch {
        archived: Some(row.archived),
        pinned: Some(row.pinned),
        ..Default::default()
    };
    optimistic(ctx, &chat, patch, undo, async {
        let actions = ctx.client.chat_actions();
        let sent = if archived {
            actions.archive_chat(&jid, range).await
        } else {
            actions.unarchive_chat(&jid, range).await
        };
        sent.context("o WhatsApp não aceitou arquivar a conversa")
    })
    .await
}

async fn set_muted(ctx: &Ctx, chat: JidText, until: Option<i64>) -> Result<()> {
    let jid = parse_jid(&chat)?;
    let row = existing_chat(ctx, &chat).await?;
    let patch = ChatPatch {
        muted_until: Some(until),
        ..Default::default()
    };
    let undo = ChatPatch {
        muted_until: Some(row.muted_until),
        ..Default::default()
    };
    optimistic(ctx, &chat, patch, undo, async {
        let actions = ctx.client.chat_actions();
        let sent = match until {
            None => actions.unmute_chat(&jid).await,
            Some(i64::MAX) => actions.mute_chat(&jid).await,
            Some(secs) => {
                actions
                    .mute_chat_until(&jid, secs.saturating_mul(1000))
                    .await
            }
        };
        sent.context("o WhatsApp não aceitou silenciar a conversa")
    })
    .await
}

/// Caminhos de mídia baixada da conversa, para apagar os arquivos junto.
async fn media_paths(ctx: &Ctx, chat: &str) -> Vec<PathBuf> {
    let lookup = chat.to_owned();
    with_store(ctx, move |store| {
        store.list_messages(&lookup, None, usize::MAX)
    })
    .await
    .unwrap_or_default()
    .into_iter()
    .filter_map(|m| match m.content {
        MessageContent::Media(media) => media.local_path,
        _ => None,
    })
    .collect()
}

/// Apagar e limpar não têm como ser desfeitos localmente: primeiro o servidor aceita,
/// depois o store apaga.
async fn delete_chat(ctx: &Ctx, chat: JidText) -> Result<()> {
    let jid = parse_jid(&chat)?;
    let range = last_message_range(ctx, &jid).await;
    ctx.client
        .chat_actions()
        .delete_chat(&jid, true, range)
        .await
        .context("o WhatsApp não aceitou apagar a conversa")?;
    let paths = media_paths(ctx, &chat).await;
    let target = chat.clone();
    with_store(ctx, move |store| store.delete_chat(&target)).await?;
    for path in paths {
        remove_media_file(ctx, path).await;
    }
    ctx.emit(Event::MessagesChanged { chat });
    ctx.emit(Event::ChatsChanged);
    Ok(())
}

async fn clear_chat(ctx: &Ctx, chat: JidText) -> Result<()> {
    let jid = parse_jid(&chat)?;
    let range = last_message_range(ctx, &jid).await;
    let up_to = range.as_ref().and_then(|r| r.last_message_timestamp);
    ctx.client
        .chat_actions()
        .clear_chat(&jid, false, true, range)
        .await
        .context("o WhatsApp não aceitou limpar a conversa")?;
    let paths = media_paths(ctx, &chat).await;
    let target = chat.clone();
    with_store(ctx, move |store| store.clear_chat(&target, up_to)).await?;
    for path in paths {
        remove_media_file(ctx, path).await;
    }
    ctx.emit(Event::MessagesChanged { chat });
    ctx.emit(Event::ChatsChanged);
    Ok(())
}

async fn delete_for_me(ctx: &Ctx, keys: Vec<MessageKey>) -> Result<()> {
    let mut chats = std::collections::BTreeSet::new();
    let mut failures = 0usize;
    let mut last_error = None;
    for key in keys {
        let Ok(message) = load_message(ctx, &key).await else {
            continue;
        };
        let result = async {
            let chat = parse_jid(&key.chat)?;
            let participant = if chat.is_group() && !key.from_me {
                Some(parse_jid(&message.sender)?)
            } else {
                None
            };
            ctx.client
                .chat_actions()
                .delete_message_for_me(
                    &chat,
                    participant.as_ref(),
                    &key.id,
                    key.from_me,
                    true,
                    Some(message.timestamp),
                )
                .await
                .context("o WhatsApp não aceitou apagar a mensagem")
        }
        .await;
        if let Err(err) = result {
            failures += 1;
            last_error = Some(err);
            continue;
        }
        let local = match &message.content {
            MessageContent::Media(media) => media.local_path.clone(),
            _ => None,
        };
        let target = key.clone();
        with_store(ctx, move |store| store.delete_message(&target)).await?;
        if let Some(path) = local {
            remove_media_file(ctx, path).await;
        }
        chats.insert(key.chat);
    }
    let changed = !chats.is_empty();
    for chat in chats {
        ctx.emit(Event::MessagesChanged { chat });
    }
    if changed {
        ctx.emit(Event::ChatsChanged);
    }
    match last_error {
        Some(err) if failures > 1 => {
            Err(err.context(format!("{failures} mensagens não foram apagadas")))
        }
        Some(err) => Err(err),
        None => Ok(()),
    }
}

async fn set_chat_disappearing(ctx: &Ctx, chat: JidText, secs: Option<u32>) -> Result<()> {
    let jid = parse_jid(&chat)?;
    let seconds = secs.unwrap_or(0);
    if jid.is_group() {
        ctx.client
            .groups()
            .set_ephemeral(jid, seconds)
            .await
            .context("o WhatsApp não aceitou mudar as mensagens temporárias do grupo")?;
    } else {
        ctx.client
            .set_chat_disappearing_timer(jid, seconds)
            .await
            .context("o WhatsApp não aceitou mudar as mensagens temporárias")?;
    }
    let me = own_jid(ctx)?;
    let target = chat.clone();
    let is_group = chat.ends_with("@g.us");
    let notice = Message {
        key: MessageKey {
            chat: chat.clone(),
            id: format!("emberzap-ephemeral-{}", ctx.client.generate_message_id()),
            from_me: true,
        },
        sender: me,
        sender_name: None,
        timestamp: now_secs(),
        content: MessageContent::System(crate::convert::ephemeral_notice(seconds)),
        status: MessageStatus::Sent,
        quoted: None,
        reactions: Vec::new(),
        edited: false,
    };
    with_store(ctx, move |store| {
        store.patch_chat(&target, &ChatPatch::default())?;
        store.set_chat_ephemeral(&target, secs)?;
        // Em grupo o aviso chega pela notificação do grupo; aqui daria dois.
        if !is_group {
            store.upsert_message(&notice)?;
        }
        Ok(())
    })
    .await?;
    ctx.emit(Event::MessagesChanged { chat });
    ctx.emit(Event::ChatsChanged);
    Ok(())
}

// ---------------------------------------------------------------------------
// Perfil, privacidade e bloqueios

async fn get_profile(ctx: &Ctx) -> Result<Profile> {
    let jid = own_jid(ctx)?;
    let target = parse_jid(&jid)?;
    let push_name = Some(ctx.client.push_name().trim().to_owned()).filter(|n| !n.is_empty());
    // Recado e foto são extras: sem eles o perfil ainda abre.
    let about = match ctx
        .client
        .contacts()
        .get_user_info(std::slice::from_ref(&target))
        .await
    {
        Ok(mut info) => info
            .remove(&target)
            .or_else(|| info.into_values().next())
            .and_then(|i| i.status),
        Err(err) => {
            log::debug!("recado do perfil indisponível: {err}");
            None
        }
    };
    if let Err(err) = fetch_avatar(ctx, jid.clone()).await {
        log::debug!("foto do perfil indisponível: {err:#}");
    }
    let lookup = jid.clone();
    let avatar_path = with_store(ctx, move |store| store.get_contact(&lookup))
        .await?
        .and_then(|c| c.avatar_path);
    Ok(Profile {
        jid,
        push_name,
        about,
        avatar_path,
    })
}

async fn set_push_name(ctx: &Ctx, name: String) -> Result<()> {
    ctx.client
        .profile()
        .set_push_name(&name)
        .await
        .context("o WhatsApp não aceitou o nome")?;
    ctx.emit(Event::Account {
        jid: own_jid(ctx)?,
        push_name: Some(name),
    });
    Ok(())
}

async fn set_profile_picture(ctx: &Ctx, jpeg: Vec<u8>) -> Result<()> {
    if jpeg.is_empty() {
        bail!("a imagem está vazia");
    }
    ctx.client
        .profile()
        .set_profile_picture(jpeg)
        .await
        .context("o WhatsApp não aceitou a foto")?;
    if let Err(err) = fetch_avatar(ctx, own_jid(ctx)?).await {
        log::debug!("foto nova não baixada: {err:#}");
    }
    Ok(())
}

async fn remove_profile_picture(ctx: &Ctx) -> Result<()> {
    ctx.client
        .profile()
        .remove_profile_picture()
        .await
        .context("o WhatsApp não aceitou remover a foto")?;
    forget_avatar(ctx, &own_jid(ctx)?).await
}

fn privacy_category(setting: PrivacySetting) -> wa_privacy::PrivacyCategory {
    use wa_privacy::PrivacyCategory as C;
    match setting {
        PrivacySetting::LastSeen => C::Last,
        PrivacySetting::Online => C::Online,
        PrivacySetting::ProfilePhoto => C::Profile,
        PrivacySetting::About => C::Status,
        PrivacySetting::Groups => C::GroupAdd,
        PrivacySetting::ReadReceipts => C::ReadReceipts,
    }
}

fn wa_privacy_value(value: PrivacyValue) -> wa_privacy::PrivacyValue {
    use wa_privacy::PrivacyValue as V;
    match value {
        PrivacyValue::All => V::All,
        PrivacyValue::Contacts => V::Contacts,
        PrivacyValue::ContactBlacklist => V::ContactBlacklist,
        PrivacyValue::None => V::None,
        PrivacyValue::MatchLastSeen => V::MatchLastSeen,
    }
}

/// Valor do servidor; os que o app não oferece (ex.: `known`) aparecem como "todos".
fn core_privacy_value(value: Option<&wa_privacy::PrivacyValue>) -> PrivacyValue {
    use wa_privacy::PrivacyValue as V;
    match value {
        Some(V::Contacts) => PrivacyValue::Contacts,
        Some(V::ContactBlacklist) => PrivacyValue::ContactBlacklist,
        Some(V::None) => PrivacyValue::None,
        Some(V::MatchLastSeen) => PrivacyValue::MatchLastSeen,
        _ => PrivacyValue::All,
    }
}

/// O servidor não devolve o prazo padrão das mensagens temporárias numa consulta; guardamos
/// o último que este aparelho definiu.
fn default_disappearing_file(ctx: &Ctx) -> PathBuf {
    ctx.media_dir
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
        .join("default_disappearing")
}

async fn get_privacy(ctx: &Ctx) -> Result<PrivacySettings> {
    let response = ctx
        .client
        .fetch_privacy_settings()
        .await
        .context("o WhatsApp não respondeu a consulta de privacidade")?;
    let get = |category| core_privacy_value(response.get_value(&category));
    use wa_privacy::PrivacyCategory as C;
    let file = default_disappearing_file(ctx);
    let default_disappearing_secs = blocking(move || {
        Ok(std::fs::read_to_string(file)
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok())
            .filter(|&s| s > 0))
    })
    .await?;
    Ok(PrivacySettings {
        last_seen: get(C::Last),
        online: get(C::Online),
        profile_photo: get(C::Profile),
        about: get(C::Status),
        groups: get(C::GroupAdd),
        read_receipts: get(C::ReadReceipts),
        default_disappearing_secs,
    })
}

async fn set_default_disappearing(ctx: &Ctx, secs: Option<u32>) -> Result<()> {
    let seconds = secs.unwrap_or(0);
    ctx.client
        .set_default_disappearing_mode(seconds)
        .await
        .context("o WhatsApp não aceitou o prazo padrão")?;
    let file = default_disappearing_file(ctx);
    blocking(move || {
        std::fs::write(&file, seconds.to_string())
            .with_context(|| format!("não foi possível gravar {}", file.display()))
    })
    .await
}

async fn get_blocklist(ctx: &Ctx) -> Result<Vec<JidText>> {
    let entries = ctx
        .client
        .blocking()
        .get_blocklist()
        .await
        .context("o WhatsApp não devolveu a lista de bloqueados")?;
    let mut lids = crate::jids::LidMap::default();
    let jids: Vec<Jid> = entries.into_iter().map(|e| e.jid).collect();
    let refs: Vec<&Jid> = jids.iter().collect();
    lids.resolve(&ctx.client, &refs).await;
    let mut out: Vec<JidText> = jids.iter().map(|j| lids.normalize(j)).collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// Chave do protocolo apontando para uma mensagem do armazenamento. Grupos e
/// status exigem o autor original em `participant`.
fn target_key(chat: &Jid, message: &Message) -> wa::MessageKey {
    let needs_participant = chat.is_group() || chat.is_status_broadcast();
    wa::MessageKey {
        remote_jid: Some(message.key.chat.clone()),
        from_me: Some(message.key.from_me),
        id: Some(message.key.id.clone()),
        participant: needs_participant.then(|| message.sender.clone()),
    }
}

async fn react(ctx: &Ctx, key: MessageKey, emoji: String) -> Result<()> {
    let chat = parse_jid(&key.chat)?;
    let me = own_jid(ctx)?;
    let message = load_message(ctx, &key).await?;
    ctx.client
        .send_reaction(&chat, target_key(&chat, &message), &emoji)
        .await
        .context("reação não enviada")?;

    let chat_text = key.chat.clone();
    let ts = now_secs();
    with_store(ctx, move |store| {
        let emoji = (!emoji.is_empty()).then_some(emoji.as_str());
        store.set_reaction(&key, &me, emoji, ts)
    })
    .await?;
    ctx.emit(Event::MessagesChanged { chat: chat_text });
    Ok(())
}

/// "Fixar"/"Desafixar": `pinInChatMessage` com a chave da mensagem e, ao fixar, o prazo no
/// `messageContextInfo` (como o WhatsApp Web manda).
async fn pin(ctx: &Ctx, key: MessageKey, pinned: bool, duration_secs: u32) -> Result<()> {
    use wa::message::pin_in_chat_message::Type as PinType;
    use whatsapp_rust::waproto::buffa::MessageField;

    let chat = parse_jid(&key.chat)?;
    let message = load_message(ctx, &key).await?;
    let at = now_secs();
    let wire = wa::Message {
        pin_in_chat_message: MessageField::some(wa::message::PinInChatMessage {
            key: MessageField::some(target_key(&chat, &message)),
            r#type: Some(if pinned {
                PinType::PIN_FOR_ALL
            } else {
                PinType::UNPIN_FOR_ALL
            }),
            sender_timestamp_ms: Some(at * 1000),
        }),
        message_context_info: if pinned {
            MessageField::some(wa::MessageContextInfo {
                message_add_on_duration_in_secs: Some(duration_secs),
                ..Default::default()
            })
        } else {
            MessageField::none()
        },
        ..Default::default()
    };
    ctx.client
        .send_message_with_options(chat, wire, SendOptions::default())
        .await
        .context("o servidor não aceitou a fixação")?;
    let until = pinned.then(|| crate::convert::pin_until(at, Some(duration_secs)));
    let chat_text = key.chat.clone();
    with_store(ctx, move |store| store.set_pin(&key, at, until)).await?;
    ctx.emit(Event::MessagesChanged { chat: chat_text });
    Ok(())
}

async fn revoke(ctx: &Ctx, key: MessageKey) -> Result<()> {
    let chat = parse_jid(&key.chat)?;
    let revoke_type = if key.from_me {
        RevokeType::Sender
    } else if chat.is_group() {
        // Só funciona se a conta for admin do grupo; o servidor recusa caso contrário.
        let message = load_message(ctx, &key).await?;
        RevokeType::Admin {
            original_sender: parse_jid(&message.sender)?,
        }
    } else {
        bail!("só é possível apagar para todos as próprias mensagens");
    };
    ctx.client
        .revoke_message(chat, key.id.clone(), revoke_type)
        .await
        .context("o servidor não aceitou apagar a mensagem")?;

    let chat_text = key.chat.clone();
    with_store(ctx, move |store| {
        store.set_message_content(&key, &MessageContent::Revoked, false)
    })
    .await?;
    ctx.emit(Event::MessagesChanged { chat: chat_text });
    Ok(())
}

/// Conteúdo novo para o protocolo e para o armazenamento numa edição: texto
/// troca o corpo, mídia troca a legenda mantendo o mesmo arquivo no CDN.
fn edited_content(content: &MessageContent, text: &str) -> Result<(wa::Message, MessageContent)> {
    match content {
        MessageContent::Text(_) => Ok((
            wa::Message::text(text),
            MessageContent::Text(text.to_owned()),
        )),
        MessageContent::Media(media) => {
            let mut proto = decode_media_opaque(&media.opaque)?;
            if !media::set_proto_caption(&mut proto, text) {
                bail!("este tipo de mídia não tem legenda para editar");
            }
            let mut updated = media.clone();
            updated.caption = Some(text.to_owned());
            updated.opaque = encode_media_opaque(&proto);
            Ok((
                media::proto_message(proto, None),
                MessageContent::Media(updated),
            ))
        }
        _ => bail!("este tipo de mensagem não pode ser editado"),
    }
}

async fn edit(ctx: &Ctx, key: MessageKey, text: String) -> Result<()> {
    if !key.from_me {
        bail!("só é possível editar as próprias mensagens");
    }
    if text.trim().is_empty() {
        bail!("o texto editado está vazio");
    }
    let chat = parse_jid(&key.chat)?;
    let message = load_message(ctx, &key).await?;
    let (wire, content) = edited_content(&message.content, &text)?;
    ctx.client
        .edit_message(chat, key.id.clone(), wire)
        .await
        .context("o servidor não aceitou a edição")?;

    let chat_text = key.chat.clone();
    with_store(ctx, move |store| {
        store.set_message_content(&key, &content, true)
    })
    .await?;
    ctx.emit(Event::MessagesChanged { chat: chat_text });
    Ok(())
}

/// Falhas aqui só vão para o log: o indicador é disparado a cada pausa na
/// digitação e um erro visível a cada tecla seria ruído.
async fn set_typing(ctx: &Ctx, chat: &str, typing: bool) {
    let Ok(to) = parse_jid(chat) else {
        log::debug!("indicador de digitação ignorado: JID inválido");
        return;
    };
    let state = if typing {
        ChatStateType::Composing
    } else {
        ChatStateType::Paused
    };
    if let Err(err) = ctx.client.chatstate().send(&to, state).await {
        log::debug!("indicador de digitação não enviado: {err}");
    }
}

async fn subscribe_presence(ctx: &Ctx, jid: &str) -> Result<()> {
    let target = parse_jid(jid)?;
    ctx.client
        .presence()
        .subscribe(target)
        .await
        .context("pedido de presença não enviado")
}

/// Baixa a foto atual; sem foto (removida ou escondida pela privacidade),
/// esquece a gravada. Também usado quando chega aviso de troca de foto.
pub(crate) async fn fetch_avatar(ctx: &Ctx, jid: JidText) -> Result<()> {
    let target = parse_jid(&jid)?;
    let Some(picture) = ctx
        .client
        .contacts()
        .get_profile_picture(&target, true)
        .await
        .context("consulta da foto falhou")?
    else {
        return forget_avatar(ctx, &jid).await;
    };

    let path = ctx
        .avatar_dir
        .join(media::avatar_file_name(&jid, &picture.id));
    let lookup = jid.clone();
    let previous = with_store(ctx, move |store| store.get_contact(&lookup))
        .await?
        .and_then(|contact| contact.avatar_path);
    if previous.as_deref() == Some(path.as_path()) {
        let probe = path.clone();
        if blocking(move || Ok(probe.is_file())).await? {
            return Ok(());
        }
    }

    let response = ctx
        .client
        .http_client
        .execute(HttpRequest::get(picture.url))
        .await
        .context("download da foto falhou")?;
    if !(200..300).contains(&response.status_code) {
        bail!(
            "download da foto falhou com status {}",
            response.status_code
        );
    }

    let target_path = path.clone();
    blocking(move || write_atomically(&target_path, &response.body)).await?;

    let contact = Contact {
        jid,
        name: None,
        push_name: None,
        avatar_path: Some(path.clone()),
    };
    with_store(ctx, move |store| store.upsert_contact(&contact)).await?;
    if let Some(old) = previous.filter(|old| *old != path) {
        remove_avatar_file(ctx, old).await;
    }
    ctx.emit(Event::ContactsChanged);
    Ok(())
}

/// Esquece a foto gravada e apaga o arquivo; não avisa se não havia foto.
pub(crate) async fn forget_avatar(ctx: &Ctx, jid: &str) -> Result<()> {
    let lookup = jid.to_owned();
    let previous = with_store(ctx, move |store| store.get_contact(&lookup))
        .await?
        .and_then(|contact| contact.avatar_path);
    let Some(previous) = previous else {
        return Ok(());
    };
    let target = jid.to_owned();
    with_store(ctx, move |store| store.clear_avatar(&target)).await?;
    remove_avatar_file(ctx, previous).await;
    ctx.emit(Event::ContactsChanged);
    Ok(())
}

/// Só apaga dentro da pasta de avatares: o caminho vem do banco.
async fn remove_avatar_file(ctx: &Ctx, path: PathBuf) {
    if !path.starts_with(&ctx.avatar_dir) {
        return;
    }
    let result = blocking(move || Ok(std::fs::remove_file(path))).await;
    if let Ok(Err(e)) = result
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::debug!("foto antiga não apagada: {e}");
    }
}

/// Apaga o arquivo baixado de uma mensagem removida, se estiver na pasta de
/// mídia (arquivos enviados podem apontar para o original do usuário) e nada mais o usar.
pub(crate) async fn remove_media_file(ctx: &Ctx, path: PathBuf) {
    crate::storage::release(ctx, path).await;
}

/// Grava num arquivo temporário e renomeia, para a interface nunca ler um
/// arquivo pela metade.
pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("não foi possível criar {}", dir.display()))?;
    }
    let partial = partial_path(path);
    std::fs::write(&partial, bytes)
        .with_context(|| format!("não foi possível gravar {}", partial.display()))?;
    std::fs::rename(&partial, path)
        .with_context(|| format!("não foi possível gravar {}", path.display()))
}

pub(crate) fn partial_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

/// Use pela fila de `autodownload` (`request`), que evita downloads repetidos.
pub(crate) async fn download_media(ctx: &Ctx, key: MessageKey) -> Result<()> {
    // A versão HD de uma foto chega ~1 s depois da normal e troca a mídia da mesma mensagem
    // (`upgrade_media`); se isso acontecer no meio do download, baixa de novo a nova.
    for _ in 0..3 {
        if download_once(ctx, &key).await? {
            return Ok(());
        }
        log::info!("a mídia mudou durante o download (versão HD); baixando a nova");
    }
    Ok(())
}

/// `false` = a mídia da mensagem foi trocada enquanto baixava; nada foi gravado.
async fn download_once(ctx: &Ctx, key: &MessageKey) -> Result<bool> {
    let key = key.clone();
    let message = load_message(ctx, &key).await?;
    let MessageContent::Media(media) = &message.content else {
        bail!("a mensagem não tem mídia");
    };

    if let Some(existing) = media.local_path.clone() {
        let probe = existing.clone();
        if blocking(move || Ok(probe.is_file())).await? {
            ctx.emit(Event::MediaDownloaded {
                key: key.clone(),
                path: existing,
            });
            ctx.emit(Event::MessagesChanged { chat: key.chat });
            return Ok(true);
        }
    }

    let opaque = media.opaque.clone();
    let proto = decode_media_opaque(&media.opaque)?;
    let mime = if media.mime.is_empty() {
        media::proto_mime(&proto).unwrap_or_default().to_owned()
    } else {
        media.mime.clone()
    };
    let name = media::media_file_name(&key.id, &mime, media.file_name.as_deref());
    let sha256 = media::proto_downloadable(&proto)
        .file_sha256()
        .filter(|h| !h.is_empty())
        .map(<[u8]>::to_vec);
    let (store, media_dir, chat, kind, hash) = (
        ctx.store.clone(),
        ctx.media_dir.clone(),
        key.chat.clone(),
        media.kind,
        sha256.clone(),
    );
    let (path, ready) = blocking(move || {
        crate::storage::place(&*store, &media_dir, &chat, kind, &name, hash.as_deref())
    })
    .await?;
    if ready {
        return finish_download(ctx, &key, path, sha256)
            .await
            .map(|()| true);
    }
    let partial = partial_path(&path);

    let create_at = partial.clone();
    let file = blocking(move || {
        if let Some(dir) = create_at.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("não foi possível criar {}", dir.display()))?;
        }
        std::fs::File::create(&create_at)
            .with_context(|| format!("não foi possível criar {}", create_at.display()))
    })
    .await?;

    let downloaded = ctx
        .client
        .download_to_writer(media::proto_downloadable(&proto), file)
        .await;
    let file = match downloaded {
        Ok(file) => file,
        Err(err) => {
            let cleanup = partial.clone();
            let _ = blocking(move || Ok(std::fs::remove_file(cleanup))).await;
            return Err(err).context(crate::autodownload::RemoteFailure);
        }
    };
    let (from, to) = (partial, path.clone());
    blocking(move || {
        file.sync_all().context("falha ao gravar a mídia")?;
        drop(file);
        std::fs::rename(&from, &to)
            .with_context(|| format!("não foi possível gravar {}", to.display()))
    })
    .await?;

    let current = load_message(ctx, &key).await?;
    if !matches!(&current.content, MessageContent::Media(m) if m.opaque == opaque) {
        return Ok(false);
    }
    finish_download(ctx, &key, path, sha256).await?;
    Ok(true)
}

/// Grava o arquivo (e o hash dele, para outras conversas reaproveitarem) e avisa a interface.
async fn finish_download(
    ctx: &Ctx,
    key: &MessageKey,
    path: PathBuf,
    sha256: Option<Vec<u8>>,
) -> Result<()> {
    let (stored_key, stored_path) = (key.clone(), path.clone());
    with_store(ctx, move |store| {
        store.set_media_path(&stored_key, &stored_path)?;
        if let Some(sha) = sha256 {
            store.set_media_sha256(&stored_key, &crate::storage::hex(&sha))?;
        }
        Ok(())
    })
    .await?;
    ctx.emit(Event::MediaDownloaded {
        key: key.clone(),
        path,
    });
    ctx.emit(Event::MessagesChanged {
        chat: key.chat.clone(),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::MediaProto;
    use std::io::Cursor;

    /// Só precisa compilar: o laço de comandos pode rodar `handle` em
    /// `tokio::spawn`, que exige um future `Send`.
    #[allow(dead_code)]
    fn handle_future_is_send(ctx: Ctx, command: Command) {
        drop(tokio::spawn(async move { handle(&ctx, command).await }));
    }

    fn stored(content: MessageContent, from_me: bool, sender: &str) -> Message {
        Message {
            key: MessageKey {
                chat: "1203630@g.us".into(),
                id: "3EB0QUOTED".into(),
                from_me,
            },
            sender: sender.into(),
            sender_name: None,
            timestamp: 1,
            content,
            status: MessageStatus::Sent,
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        }
    }

    fn image_media() -> Media {
        let proto = media::build_proto(
            MediaKind::Image,
            UploadedBlob {
                url: "u".into(),
                direct_path: "/d".into(),
                media_key: vec![1; 32],
                file_sha256: vec![2; 32],
                file_enc_sha256: vec![3; 32],
                file_length: 10,
                media_key_timestamp: 5,
                streaming_sidecar: None,
            },
            OutgoingMedia {
                mime: "image/jpeg".into(),
                caption: Some("antes".into()),
                thumbnail: Some(vec![0xFF, 0xD8]),
                ..Default::default()
            },
        );
        Media {
            kind: MediaKind::Image,
            mime: "image/jpeg".into(),
            file_name: None,
            size: Some(10),
            caption: Some("antes".into()),
            duration_secs: None,
            width: None,
            height: None,
            thumbnail: None,
            local_path: None,
            opaque: encode_media_opaque(&proto),
        }
    }

    #[test]
    fn quote_of_text_carries_id_participant_and_body() {
        let original = stored(
            MessageContent::Text("olá\nmundo".into()),
            false,
            "5511988887777@s.whatsapp.net",
        );
        let (context, quoted) = quote_parts(&original, "1203630@g.us");
        assert_eq!(context.stanza_id.as_deref(), Some("3EB0QUOTED"));
        assert_eq!(
            context.participant.as_deref(),
            Some("5511988887777@s.whatsapp.net")
        );
        let body = context.quoted_message.as_option().unwrap();
        assert_eq!(body.conversation.as_deref(), Some("olá\nmundo"));
        assert_eq!(quoted.preview, "olá");
        assert_eq!(quoted.sender, "5511988887777@s.whatsapp.net");

        let message = wa::Message::text_with_context("resposta", context);
        let ext = message.extended_text_message.as_option().unwrap();
        assert_eq!(ext.text.as_deref(), Some("resposta"));
        assert!(ext.context_info.is_set());
    }

    #[test]
    fn mentions_come_from_at_numbers_in_the_text() {
        assert_eq!(
            mention_users("@5511988887777 e @123456789012345, de novo @5511988887777"),
            ["5511988887777", "123456789012345"]
        );
        // E-mail, número curto e "@" colado em texto não são menções.
        assert!(mention_users("ana@5511988887777 @12 @551199a 50@").is_empty());
    }

    #[test]
    fn private_reply_quote_points_to_the_group() {
        let original = stored(
            MessageContent::Text("alguém tem o .env?".into()),
            false,
            "5511988887777@s.whatsapp.net",
        );
        // Mesma conversa: sem remote_jid.
        let (context, quoted) = quote_parts(&original, "1203630@g.us");
        assert_eq!(context.remote_jid, None);
        assert_eq!(quoted.chat, None);
        // No particular de quem escreveu: a citação leva o grupo.
        let (context, quoted) = quote_parts(&original, "5511988887777@s.whatsapp.net");
        assert_eq!(context.remote_jid.as_deref(), Some("1203630@g.us"));
        assert_eq!(context.stanza_id.as_deref(), Some("3EB0QUOTED"));
        assert_eq!(quoted.chat.as_deref(), Some("1203630@g.us"));
    }

    #[test]
    fn quote_of_media_rebuilds_submessage() {
        let original = stored(
            MessageContent::Media(image_media()),
            true,
            "5511900001111@s.whatsapp.net",
        );
        let (context, quoted) = quote_parts(&original, "1203630@g.us");
        let body = context.quoted_message.as_option().unwrap();
        let image = body.image_message.as_option().unwrap();
        assert_eq!(image.jpeg_thumbnail.as_deref(), Some(&[0xFF, 0xD8][..]));
        assert_eq!(quoted.preview, "📷 Foto: antes");
    }

    #[test]
    fn quote_of_unreadable_media_falls_back_to_preview_text() {
        let mut media = image_media();
        media.opaque.clear();
        let body = quoted_body(&MessageContent::Media(media));
        assert_eq!(body.conversation.as_deref(), Some("📷 Foto: antes"));
    }

    #[test]
    fn target_key_has_participant_only_in_groups() {
        let message = stored(
            MessageContent::Text("x".into()),
            false,
            "5511988887777@s.whatsapp.net",
        );
        let group: Jid = "1203630@g.us".parse().unwrap();
        let key = target_key(&group, &message);
        assert_eq!(
            key.participant.as_deref(),
            Some("5511988887777@s.whatsapp.net")
        );
        assert_eq!(key.from_me, Some(false));
        assert_eq!(key.remote_jid.as_deref(), Some("1203630@g.us"));

        let direct: Jid = "5511988887777@s.whatsapp.net".parse().unwrap();
        assert_eq!(target_key(&direct, &message).participant, None);
    }

    #[test]
    fn edit_of_text_and_caption() {
        let (wire, content) = edited_content(&MessageContent::Text("a".into()), "b").unwrap();
        assert_eq!(wire.conversation.as_deref(), Some("b"));
        assert_eq!(content, MessageContent::Text("b".into()));

        let (wire, content) =
            edited_content(&MessageContent::Media(image_media()), "depois").unwrap();
        let image = wire.image_message.as_option().unwrap();
        assert_eq!(image.caption.as_deref(), Some("depois"));
        assert_eq!(image.direct_path.as_deref(), Some("/d"));
        let MessageContent::Media(media) = content else {
            panic!("esperava mídia");
        };
        assert_eq!(media.caption.as_deref(), Some("depois"));
        let MediaProto::Image(back) = decode_media_opaque(&media.opaque).unwrap() else {
            panic!("esperava imagem");
        };
        assert_eq!(back.caption.as_deref(), Some("depois"));

        assert!(edited_content(&MessageContent::Revoked, "x").is_err());
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("emberzap-wa-test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn prepare_image_and_fallbacks() {
        let dir = temp_dir("prepare");
        let png = dir.join("foto.png");
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::new(300, 200))
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&png, &bytes).unwrap();

        let prepared = prepare_media(&png, MediaKind::Image, Some("  ".into())).unwrap();
        assert_eq!(prepared.kind, MediaKind::Image);
        assert_eq!(prepared.meta.mime, "image/png");
        assert_eq!(
            (prepared.meta.width, prepared.meta.height),
            (Some(300), Some(200))
        );
        assert!(prepared.meta.thumbnail.is_some());
        assert_eq!(prepared.meta.caption, None);
        assert_eq!(prepared.meta.file_name, None);

        let sticker = prepare_media(&png, MediaKind::Sticker, Some("x".into())).unwrap();
        assert_eq!(sticker.meta.mime, "image/webp");
        assert_eq!(sticker.meta.caption, None);

        let broken = dir.join("nao-e-imagem.jpg");
        std::fs::write(&broken, b"texto").unwrap();
        let doc = prepare_media(&broken, MediaKind::Image, None).unwrap();
        assert_eq!(doc.kind, MediaKind::Document);
        assert_eq!(doc.meta.file_name.as_deref(), Some("nao-e-imagem.jpg"));

        let mp3 = dir.join("a.mp3");
        std::fs::write(&mp3, b"ID3....").unwrap();
        assert_eq!(
            prepare_media(&mp3, MediaKind::Voice, None).unwrap().kind,
            MediaKind::Audio
        );

        let gif = dir.join("a.gif");
        std::fs::write(&gif, b"GIF89a").unwrap();
        assert_eq!(
            prepare_media(&gif, MediaKind::Gif, None).unwrap().kind,
            MediaKind::Document
        );

        let empty = dir.join("vazio.txt");
        std::fs::write(&empty, b"").unwrap();
        assert!(prepare_media(&empty, MediaKind::Document, None).is_err());
        assert!(prepare_media(&dir.join("nao-existe"), MediaKind::Document, None).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_replaces_existing_file() {
        let dir = temp_dir("atomic");
        let path = dir.join("sub").join("a.jpg");
        write_atomically(&path, b"um").unwrap();
        write_atomically(&path, b"dois").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"dois");
        assert!(!partial_path(&path).exists());
        assert_eq!(partial_path(&path).file_name().unwrap(), "a.jpg.part");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
