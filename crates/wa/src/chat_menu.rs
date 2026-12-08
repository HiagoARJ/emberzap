//! Menu da conversa: denunciar, encaminhar, estrela, listas (etiquetas do app state) e o
//! download das mídias para exportar. Também trata as mesmas ações vindas do celular.

use std::collections::BTreeSet;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use emberzap_core::chat_menu::{
    LIST_TYPE_CUSTOM, list_color_index, next_forward_score, next_list_id,
};
use emberzap_core::{
    ChatKind, ChatList, ChatListRecord, ChatMenuCommand, Event, FetchReport, Jid as JidText, Media,
    MediaKind, Message, MessageContent, MessageKey, Reply,
};
use whatsapp_rust::buffa::{Enumeration as _, Message as _, MessageField};
use whatsapp_rust::proto_helpers::MessageBuilderExt as _;
use whatsapp_rust::types::events::{
    Event as WaEvent, LabelAssociationUpdate, LabelEditUpdate, StarUpdate,
};
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::wacore_binary::JidExt as _;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{Jid, SpamFlow, SpamReportRequest, schemas};

use crate::convert::{decode_media_opaque, encode_media_opaque};
use crate::ctx::Ctx;
use crate::jids::{LidMap, OwnIds};
use crate::media::{self, MediaProto, OutgoingMedia, UploadedBlob};
use crate::outbound::{
    blocking, deliver, outgoing_message, own_jid, parse_jid, store_pending, with_store,
};

use wa::sync_action_value::label_edit_action::ListType;

/// Downloads simultâneos ao preparar uma exportação.
const FETCH_CONCURRENCY: usize = 3;

pub(crate) async fn handle(ctx: &Ctx, command: ChatMenuCommand) {
    match command {
        ChatMenuCommand::Report { chat, block, reply } => {
            answer(&reply, report(ctx, &chat, block).await);
        }
        ChatMenuCommand::Forward { keys, to, reply } => {
            answer(&reply, forward(ctx, keys, to).await);
        }
        ChatMenuCommand::Star {
            keys,
            starred,
            reply,
        } => answer(&reply, star(ctx, keys, starred).await),
        ChatMenuCommand::CreateList { name, color, reply } => {
            answer(&reply, create_list(ctx, name, color).await);
        }
        ChatMenuCommand::RenameList { id, name, reply } => {
            answer(&reply, rename_list(ctx, &id, name).await);
        }
        ChatMenuCommand::DeleteList { id, reply } => {
            answer(&reply, delete_list(ctx, &id).await);
        }
        ChatMenuCommand::SetChatInList {
            chat,
            list_id,
            in_list,
            reply,
        } => answer(
            &reply,
            set_chat_in_list(ctx, &chat, &list_id, in_list).await,
        ),
        ChatMenuCommand::FetchMedia { keys, reply } => {
            answer(&reply, Ok(fetch_media(ctx, keys).await));
        }
        ChatMenuCommand::GroupMembers { chat, reply } => {
            answer(&reply, group_members(ctx, chat.as_deref()).await);
        }
    }
}

// ---------------------------------------------------------------------------
// Participantes de grupos

/// Participantes de um grupo (ou de todos), com o número de telefone no lugar do LID
/// quando o servidor informa ou o mapeamento já é conhecido; sem a própria conta.
async fn group_members(ctx: &Ctx, chat: Option<&str>) -> Result<Vec<(JidText, Vec<JidText>)>> {
    let groups: Vec<(Jid, Vec<whatsapp_rust::GroupParticipant>)> = match chat {
        Some(chat) => {
            let jid = parse_jid(chat)?;
            if !jid.is_group() {
                bail!("não é um grupo");
            }
            let meta = ctx
                .client
                .groups()
                .get_metadata(&jid)
                .await
                .context("o WhatsApp não devolveu os participantes do grupo")?;
            vec![(jid, meta.participants)]
        }
        None => ctx
            .client
            .groups()
            .get_participating()
            .await
            .context("o WhatsApp não devolveu os grupos")?
            .into_iter()
            .map(|(jid, meta)| (jid, meta.participants))
            .collect(),
    };
    let own = OwnIds::from_client(&ctx.client);
    let mut lids = LidMap::default();
    own.teach(&mut lids);
    for (_, members) in &groups {
        for p in members {
            for alt in [&p.phone_number, &p.lid].into_iter().flatten() {
                lids.learn_pair(&p.jid, alt);
            }
        }
    }
    let unknown: Vec<&Jid> = groups
        .iter()
        .flat_map(|(_, m)| m.iter().map(|p| &p.jid))
        .collect();
    lids.resolve(&ctx.client, &unknown).await;
    Ok(groups
        .iter()
        .map(|(jid, members)| {
            let mut out: Vec<JidText> = members
                .iter()
                .map(|p| lids.normalize(&p.jid))
                .filter(|j| !own.is_me(j))
                .collect();
            out.dedup();
            (jid.to_non_ad_string(), out)
        })
        .collect())
}

fn answer<T>(reply: &Reply<T>, result: Result<T>) {
    if let Err(err) = &result {
        log::warn!("menu da conversa: {err:#}");
    }
    reply.send(result.map_err(|err| format!("{err:#}")));
}

async fn load(ctx: &Ctx, key: &MessageKey) -> Result<Option<Message>> {
    let lookup = key.clone();
    with_store(ctx, move |store| store.get_message(&lookup)).await
}

/// Participante da chave do app state: o autor, em grupo, quando não é a conta.
fn participant(chat: &Jid, message: &Message) -> Result<Option<Jid>> {
    if chat.is_group() && !message.key.from_me {
        Ok(Some(parse_jid(&message.sender)?))
    } else {
        Ok(None)
    }
}

// ---------------------------------------------------------------------------
// Conteúdo para o protocolo

/// O conteúdo gravado não tem os dados do arquivo no CDN (ex.: envio que não terminou o
/// upload): só reenviando o arquivo.
#[derive(Debug)]
struct NeedsUpload;

impl std::fmt::Display for NeedsUpload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a mídia não tem os dados do arquivo no WhatsApp")
    }
}

impl std::error::Error for NeedsUpload {}

/// Mensagem do protocolo a partir do conteúdo gravado, com `context` (encaminhamento).
/// Mídia reaproveita o arquivo já no CDN (o submessage guardado em `opaque`).
fn wire_message(content: &MessageContent, context: Option<wa::ContextInfo>) -> Result<wa::Message> {
    let field =
        |context: Option<wa::ContextInfo>| context.map(MessageField::some).unwrap_or_default();
    Ok(match content {
        MessageContent::Text(text) => match context {
            None => wa::Message::text(text.clone()),
            Some(context) => wa::Message {
                extended_text_message: MessageField::some(wa::message::ExtendedTextMessage {
                    text: Some(text.clone()),
                    context_info: MessageField::some(context),
                    ..Default::default()
                }),
                ..Default::default()
            },
        },
        MessageContent::Media(media) => match decode_media_opaque(&media.opaque) {
            Ok(proto) => media::proto_message(proto, context),
            Err(_) => return Err(NeedsUpload.into()),
        },
        MessageContent::Location {
            latitude,
            longitude,
            name,
        } => wa::Message {
            location_message: MessageField::some(wa::message::LocationMessage {
                degrees_latitude: Some(*latitude),
                degrees_longitude: Some(*longitude),
                name: name.clone(),
                context_info: field(context),
                ..Default::default()
            }),
            ..Default::default()
        },
        MessageContent::ContactCard {
            display_name,
            vcard,
        } => wa::Message {
            contact_message: MessageField::some(wa::message::ContactMessage {
                display_name: Some(display_name.clone()),
                vcard: Some(vcard.clone()),
                context_info: field(context),
                ..Default::default()
            }),
            ..Default::default()
        },
        MessageContent::Revoked => bail!("mensagem apagada não pode ser encaminhada"),
        MessageContent::System(_) => bail!("aviso do sistema não pode ser encaminhado"),
        MessageContent::Unsupported(_) => {
            bail!("este tipo de mensagem ainda não pode ser encaminhado pelo EmberZap")
        }
    })
}

fn forward_context(score: u32) -> wa::ContextInfo {
    wa::ContextInfo {
        is_forwarded: Some(true),
        forwarding_score: Some(score),
        ..Default::default()
    }
}

/// `forwardingScore` de uma mensagem recebida; `None` se ela não veio encaminhada.
pub(crate) fn forward_score_of(message: &wa::Message) -> Option<u32> {
    let context = crate::convert::context_info(crate::convert::unwrap_message(message))?;
    let score = context.forwarding_score.unwrap_or(0);
    (context.is_forwarded == Some(true) || score > 0).then_some(score)
}

// ---------------------------------------------------------------------------
// Entrada: mensagens novas e histórico

/// Grava o encaminhamento de uma mensagem recebida ao vivo (síncrono, já fora do executor
/// como o resto da gravação da mensagem).
pub(crate) fn record_forwarded(ctx: &Ctx, key: &MessageKey, message: &wa::Message) {
    if let Some(score) = forward_score_of(message)
        && let Err(e) = ctx.store.set_message_forwarded(key, Some(score))
    {
        log::warn!("falha ao gravar mensagem encaminhada: {e:#}");
    }
}

/// Estrela e encaminhamento das mensagens do histórico (`WebMessageInfo.starred`).
pub(crate) fn record_history_marks(ctx: &Ctx, marks: &[(MessageKey, bool, Option<u32>)]) {
    for (key, starred, score) in marks {
        let result = (|| -> Result<()> {
            if *starred {
                ctx.store.set_message_starred(key, true)?;
            }
            if score.is_some() {
                ctx.store.set_message_forwarded(key, *score)?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            log::warn!("histórico: falha ao gravar estrela/encaminhada: {e:#}");
        }
    }
}

/// Estrela e listas mudadas em outro aparelho (app state).
pub(crate) async fn on_event(ctx: &Ctx, event: &WaEvent) {
    match event {
        WaEvent::StarUpdate(update) => on_star(ctx, update).await,
        WaEvent::LabelEditUpdate(update) => on_label_edit(ctx, update).await,
        WaEvent::LabelAssociationUpdate(update) => on_label_association(ctx, update).await,
        _ => {}
    }
}

async fn normalize(ctx: &Ctx, jid: &Jid) -> String {
    let mut lids = LidMap::default();
    OwnIds::from_client(&ctx.client).teach(&mut lids);
    lids.resolve(&ctx.client, &[jid]).await;
    lids.normalize(jid)
}

async fn on_star(ctx: &Ctx, update: &StarUpdate) {
    let chat = normalize(ctx, &update.chat_jid).await;
    let starred = update.action.starred.unwrap_or(false);
    let id = update.message_id.clone();
    let from_me = update.from_me;
    let result = with_store(ctx, move |store| {
        // O `from_me` do app state nem sempre bate com o gravado em grupos LID: vale a
        // autoria que existir; se nenhuma existe ainda (estrela antes do histórico), a dada.
        let key = |from_me| MessageKey {
            chat: chat.clone(),
            id: id.clone(),
            from_me,
        };
        let target = [from_me, !from_me]
            .into_iter()
            .map(key)
            .find(|k| matches!(store.get_message(k), Ok(Some(_))))
            .unwrap_or_else(|| key(from_me));
        store.set_message_starred(&target, starred)?;
        Ok(target.chat)
    })
    .await;
    match result {
        Ok(chat) => ctx.emit(Event::MessagesChanged { chat }),
        Err(e) => log::warn!("estrela vinda do celular não gravada: {e:#}"),
    }
}

async fn on_label_edit(ctx: &Ctx, update: &LabelEditUpdate) {
    let id = update.label_id.clone();
    let action = (*update.action).clone();
    let result = with_store(ctx, move |store| {
        let existing = store.list_chat_lists()?.into_iter().find(|l| l.id == id);
        let record = ChatListRecord {
            name: action
                .name
                .clone()
                .or_else(|| existing.as_ref().map(|l| l.name.clone()))
                .unwrap_or_default(),
            color: action.color.or(existing.as_ref().and_then(|l| l.color)),
            list_type: action
                .r#type
                .map(|t| t.to_i32())
                .or(existing.as_ref().map(|l| l.list_type))
                .unwrap_or(0),
            deleted: action.deleted == Some(true),
            id,
        };
        store.upsert_chat_list(&record)
    })
    .await;
    match result {
        Ok(()) => ctx.emit(Event::ChatsChanged),
        Err(e) => log::warn!("lista vinda do celular não gravada: {e:#}"),
    }
}

async fn on_label_association(ctx: &Ctx, update: &LabelAssociationUpdate) {
    let chat = normalize(ctx, &update.chat_jid).await;
    let id = update.label_id.clone();
    let labeled = update.action.labeled == Some(true);
    match with_store(ctx, move |store| {
        store.set_chat_in_list(&id, &chat, labeled)
    })
    .await
    {
        Ok(()) => ctx.emit(Event::ChatsChanged),
        Err(e) => log::warn!("conversa da lista vinda do celular não gravada: {e:#}"),
    }
}

// ---------------------------------------------------------------------------
// Estrela

async fn star(ctx: &Ctx, keys: Vec<MessageKey>, starred: bool) -> Result<()> {
    let mut chats = BTreeSet::new();
    let mut failures = 0usize;
    let mut last_error = None;
    let total = keys.len();
    for key in keys {
        let result = async {
            let message = load(ctx, &key)
                .await?
                .ok_or_else(|| anyhow!("a mensagem não está mais neste computador"))?;
            let chat = parse_jid(&key.chat)?;
            let participant = participant(&chat, &message)?;
            let actions = ctx.client.chat_actions();
            let sent = if starred {
                actions
                    .star_message(&chat, participant.as_ref(), &key.id, key.from_me)
                    .await
            } else {
                actions
                    .unstar_message(&chat, participant.as_ref(), &key.id, key.from_me)
                    .await
            };
            sent.context("o WhatsApp não aceitou favoritar a mensagem")?;
            let target = key.clone();
            with_store(ctx, move |store| {
                store.set_message_starred(&target, starred)
            })
            .await
        }
        .await;
        match result {
            Ok(()) => {
                chats.insert(key.chat);
            }
            Err(err) => {
                failures += 1;
                last_error = Some(err);
            }
        }
    }
    for chat in chats {
        ctx.emit(Event::MessagesChanged { chat });
    }
    match last_error {
        Some(err) if total > 1 => Err(err.context(format!(
            "{failures} de {total} mensagens não foram {}",
            if starred {
                "favoritadas"
            } else {
                "desfavoritadas"
            }
        ))),
        Some(err) => Err(err),
        None => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// Encaminhar

/// Reenvia o arquivo de uma mídia sem dados no CDN (o upload original não terminou).
async fn upload_again(ctx: &Ctx, media: &Media) -> Result<(MediaProto, Vec<u8>)> {
    let path = media
        .local_path
        .clone()
        .ok_or_else(|| anyhow!("a mídia não foi baixada e não tem os dados para reenviar"))?;
    let bytes = blocking(move || {
        std::fs::read(&path).with_context(|| format!("não foi possível ler {}", path.display()))
    })
    .await?;
    let animated = media.kind == MediaKind::Sticker && media::webp_is_animated(&bytes);
    let upload = ctx
        .client
        .upload(
            bytes,
            media::upload_media_type(media.kind),
            UploadOptions::default(),
        )
        .await
        .context("falha no upload")?;
    let proto = media::build_proto(
        media.kind,
        UploadedBlob::from(upload),
        OutgoingMedia {
            mime: media.mime.clone(),
            caption: media.caption.clone(),
            file_name: media.file_name.clone(),
            width: media.width,
            height: media.height,
            duration_secs: media.duration_secs,
            thumbnail: media.thumbnail.clone(),
            waveform: None,
            animated,
        },
    );
    let opaque = encode_media_opaque(&proto);
    Ok((proto, opaque))
}

async fn forward_one(
    ctx: &Ctx,
    me: &str,
    to: &str,
    original: &Message,
    previous: Option<u32>,
) -> Result<()> {
    let to_jid = parse_jid(to)?;
    let score = next_forward_score(previous);
    let mut content = original.content.clone();
    let wire = match wire_message(&content, Some(forward_context(score))) {
        Ok(wire) => wire,
        Err(err) if err.is::<NeedsUpload>() => {
            let MessageContent::Media(media) = &mut content else {
                return Err(err);
            };
            let (proto, opaque) = upload_again(ctx, media).await?;
            media.opaque = opaque;
            media::proto_message(proto, Some(forward_context(score)))
        }
        Err(err) => return Err(err),
    };

    let key = MessageKey {
        chat: to.to_owned(),
        id: ctx.client.generate_message_id(),
        from_me: true,
    };
    // A marca vem antes da bolha, para ela já aparecer como encaminhada.
    let mark = key.clone();
    with_store(ctx, move |store| {
        store.set_message_forwarded(&mark, Some(score))
    })
    .await?;
    store_pending(ctx, outgoing_message(key.clone(), me.to_owned(), content)).await?;
    deliver(ctx, to_jid, wire, &key).await
}

async fn forward(ctx: &Ctx, keys: Vec<MessageKey>, to: Vec<JidText>) -> Result<()> {
    if keys.is_empty() || to.is_empty() {
        return Ok(());
    }
    let me = own_jid(ctx)?;
    let mut originals = Vec::with_capacity(keys.len());
    for key in &keys {
        let message = load(ctx, key)
            .await?
            .ok_or_else(|| anyhow!("uma das mensagens não está mais neste computador"))?;
        let chat = key.chat.clone();
        let marks = with_store(ctx, move |store| store.message_marks(&chat)).await?;
        let previous = marks
            .into_iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, m)| m.forward_score);
        originals.push((message, previous));
    }
    // Na ordem da conversa, como o WhatsApp encaminha uma seleção.
    originals.sort_by(|(a, _), (b, _)| (a.timestamp, &a.key.id).cmp(&(b.timestamp, &b.key.id)));

    let total = originals.len() * to.len();
    let mut failures = 0usize;
    let mut last_error = None;
    for target in &to {
        for (message, previous) in &originals {
            if let Err(err) = forward_one(ctx, &me, target, message, *previous).await {
                failures += 1;
                last_error = Some(err);
            }
        }
    }
    match last_error {
        Some(err) if total > 1 => {
            Err(err.context(format!("{failures} de {total} encaminhamentos falharam")))
        }
        Some(err) => Err(err),
        None => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// Denunciar

fn report_media_type(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Image => "image",
        MediaKind::Video | MediaKind::Gif => "video",
        MediaKind::Audio => "audio",
        MediaKind::Voice => "ptt",
        MediaKind::Document => "document",
        MediaKind::Sticker => "sticker",
    }
}

/// Mensagens que o WhatsApp olha numa denúncia: as recebidas, as mais recentes primeiro.
const REPORT_WINDOW: usize = 50;

async fn report(ctx: &Ctx, chat: &str, block: bool) -> Result<()> {
    let jid = parse_jid(chat)?;
    let kind = ChatKind::from_jid(chat);
    if !matches!(kind, ChatKind::Direct | ChatKind::Group) {
        bail!("só é possível denunciar conversas e grupos");
    }
    let lookup = chat.to_owned();
    let (recent, subject) = with_store(ctx, move |store| {
        let recent = store.list_messages(&lookup, None, REPORT_WINDOW)?;
        let subject = store.get_chat(&lookup)?.and_then(|c| c.name);
        Ok((recent, subject))
    })
    .await?;
    // A denúncia leva a última mensagem recebida (a biblioteca manda uma por pedido); o
    // WhatsApp recusa denúncia sem mensagem da outra pessoa.
    let last = recent
        .iter()
        .rev()
        .find(|m| {
            !m.key.from_me
                && !matches!(
                    m.content,
                    MessageContent::System(_) | MessageContent::Revoked
                )
        })
        .ok_or_else(|| {
            anyhow!("não há mensagem recebida nesta conversa para enviar com a denúncia")
        })?;
    let raw = wire_message(&last.content, None)
        .ok()
        .map(|m| m.encode_to_vec());
    let media_type = match &last.content {
        MessageContent::Media(media) => Some(report_media_type(media.kind).to_owned()),
        _ => None,
    };
    let is_group = kind == ChatKind::Group;
    let request = SpamReportRequest {
        message_id: last.key.id.clone(),
        message_timestamp: u64::try_from(last.timestamp).unwrap_or(0),
        from_jid: Some(jid.clone()),
        participant_jid: if is_group {
            Some(parse_jid(&last.sender)?)
        } else {
            None
        },
        group_jid: is_group.then(|| jid.clone()),
        group_subject: subject.filter(|_| is_group),
        spam_flow: if is_group {
            SpamFlow::GroupInfoReport
        } else {
            SpamFlow::ContactInfo
        },
        raw_message: raw,
        media_type,
        local_message_type: None,
    };
    ctx.client
        .send_spam_report(request)
        .await
        .map_err(|e| anyhow!("o WhatsApp não aceitou a denúncia: {e}"))?;
    log::info!(
        "denúncia enviada ({})",
        if is_group { "grupo" } else { "contato" }
    );

    if block {
        if is_group {
            // No grupo o WhatsApp oferece sair em vez de bloquear.
            ctx.client.groups().leave(jid).await.map_err(|e| {
                anyhow!("a denúncia foi enviada, mas não deu para sair do grupo: {e}")
            })?;
        } else {
            ctx.client
                .blocking()
                .block(&jid)
                .await
                .map_err(|e| anyhow!("a denúncia foi enviada, mas não deu para bloquear: {e}"))?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Listas (etiquetas do app state)

fn clean_list_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        bail!("o nome da lista não pode ficar vazio");
    }
    if name.chars().count() > emberzap_core::chat_menu::MAX_LIST_NAME {
        bail!(
            "o nome da lista pode ter até {} caracteres",
            emberzap_core::chat_menu::MAX_LIST_NAME
        );
    }
    Ok(name.to_owned())
}

fn list_type_of(code: i32) -> ListType {
    ListType::from_i32(code).unwrap_or(ListType::CUSTOM)
}

async fn send_label_edit(ctx: &Ctx, record: &ChatListRecord) -> Result<()> {
    let value = wa::SyncActionValue {
        label_edit_action: MessageField::some(wa::sync_action_value::LabelEditAction {
            name: (!record.deleted).then(|| record.name.clone()),
            color: record.color.filter(|_| !record.deleted),
            deleted: Some(record.deleted),
            r#type: (!record.deleted).then(|| list_type_of(record.list_type)),
            ..Default::default()
        }),
        timestamp: Some(wacore_now_millis()),
        ..Default::default()
    };
    ctx.client
        .send_app_state_action(&schemas::LABEL_EDIT, &[record.id.as_str()], &value)
        .await
        .map_err(|e| anyhow!("o WhatsApp não aceitou a mudança na lista: {e}"))
}

fn wacore_now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

async fn known_list(ctx: &Ctx, id: &str) -> Result<ChatListRecord> {
    let id = id.to_owned();
    with_store(ctx, move |store| {
        store
            .list_chat_lists()?
            .into_iter()
            .find(|l| l.id == id && !l.deleted)
            .ok_or_else(|| anyhow!("a lista não existe mais"))
    })
    .await
}

async fn create_list(ctx: &Ctx, name: String, color: Option<String>) -> Result<ChatList> {
    let name = clean_list_name(&name)?;
    let all = with_store(ctx, |store| store.list_chat_lists()).await?;
    if all
        .iter()
        .any(|l| l.is_user_list() && l.name.eq_ignore_ascii_case(&name))
    {
        bail!("já existe uma lista com esse nome");
    }
    let palette = emberzap_core::chat_menu::LIST_COLORS.len() as i32;
    let color = match color.as_deref() {
        Some(hex) => Some(list_color_index(hex).ok_or_else(|| anyhow!("cor inválida: {hex}"))?),
        None => Some(i32::try_from(all.len()).unwrap_or(0) % palette),
    };
    let record = ChatListRecord {
        id: next_list_id(all.iter().map(|l| l.id.as_str())),
        name,
        color,
        list_type: LIST_TYPE_CUSTOM,
        deleted: false,
    };
    send_label_edit(ctx, &record).await?;
    let stored = record.clone();
    with_store(ctx, move |store| store.upsert_chat_list(&stored)).await?;
    ctx.emit(Event::ChatsChanged);
    Ok(ChatList::from_record(&record, 0))
}

async fn rename_list(ctx: &Ctx, id: &str, name: String) -> Result<()> {
    let mut record = known_list(ctx, id).await?;
    record.name = clean_list_name(&name)?;
    send_label_edit(ctx, &record).await?;
    with_store(ctx, move |store| store.upsert_chat_list(&record)).await?;
    ctx.emit(Event::ChatsChanged);
    Ok(())
}

async fn delete_list(ctx: &Ctx, id: &str) -> Result<()> {
    let mut record = known_list(ctx, id).await?;
    record.deleted = true;
    send_label_edit(ctx, &record).await?;
    with_store(ctx, move |store| store.upsert_chat_list(&record)).await?;
    ctx.emit(Event::ChatsChanged);
    Ok(())
}

async fn set_chat_in_list(ctx: &Ctx, chat: &str, list_id: &str, in_list: bool) -> Result<()> {
    known_list(ctx, list_id).await?;
    let jid = parse_jid(chat)?;
    let labels = ctx.client.labels();
    let sent = if in_list {
        labels.add_chat_label(list_id, &jid).await
    } else {
        labels.remove_chat_label(list_id, &jid).await
    };
    sent.map_err(|e| anyhow!("o WhatsApp não aceitou mudar a lista da conversa: {e}"))?;
    let (list_id, chat) = (list_id.to_owned(), chat.to_owned());
    with_store(ctx, move |store| {
        store.set_chat_in_list(&list_id, &chat, in_list)
    })
    .await?;
    ctx.emit(Event::ChatsChanged);
    Ok(())
}

// ---------------------------------------------------------------------------
// Mídias de uma exportação

async fn fetch_media(ctx: &Ctx, keys: Vec<MessageKey>) -> FetchReport {
    let semaphore = Arc::new(tokio::sync::Semaphore::new(FETCH_CONCURRENCY));
    let mut tasks = tokio::task::JoinSet::new();
    for key in keys {
        let ctx = ctx.clone();
        let semaphore = semaphore.clone();
        tasks.spawn(async move {
            let _permit = semaphore.acquire_owned().await.ok()?;
            if !ctx.is_alive() {
                return None;
            }
            match crate::outbound::download_media(&ctx, key.clone()).await {
                Ok(()) => {
                    let lookup = key.clone();
                    let message = with_store(&ctx, move |store| store.get_message(&lookup))
                        .await
                        .ok()
                        .flatten()?;
                    match message.content {
                        MessageContent::Media(media) => media.local_path.map(|p| (key, p)),
                        _ => None,
                    }
                }
                Err(err) => {
                    log::warn!("mídia da exportação não baixada: {err:#}");
                    None
                }
            }
        });
    }
    let mut report = FetchReport::default();
    while let Some(done) = tasks.join_next().await {
        match done {
            Ok(Some(item)) => report.downloaded.push(item),
            _ => report.failed += 1,
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwarded_marker_is_read_from_any_submessage() {
        let plain = wa::Message::text("oi");
        assert_eq!(forward_score_of(&plain), None);

        let forwarded =
            wire_message(&MessageContent::Text("oi".into()), Some(forward_context(0))).unwrap();
        assert_eq!(forward_score_of(&forwarded), Some(0));

        let location = wire_message(
            &MessageContent::Location {
                latitude: 1.0,
                longitude: 2.0,
                name: None,
            },
            Some(forward_context(127)),
        )
        .unwrap();
        assert_eq!(forward_score_of(&location), Some(127));

        // Só o score, sem `isForwarded`, também conta.
        let only_score = wa::Message {
            extended_text_message: MessageField::some(wa::message::ExtendedTextMessage {
                text: Some("x".into()),
                context_info: MessageField::some(wa::ContextInfo {
                    forwarding_score: Some(2),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(forward_score_of(&only_score), Some(2));
    }

    #[test]
    fn media_without_cdn_data_needs_upload() {
        let media = Media {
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
            opaque: Vec::new(),
        };
        let err = wire_message(&MessageContent::Media(media), None).unwrap_err();
        assert!(err.is::<NeedsUpload>());
        assert!(wire_message(&MessageContent::Revoked, None).is_err());
    }

    #[test]
    fn forwarded_media_reuses_the_blob() {
        let proto = media::build_proto(
            MediaKind::Document,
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
                mime: "application/pdf".into(),
                file_name: Some("a.pdf".into()),
                ..Default::default()
            },
        );
        let mut content = crate::convert::media_from_proto(&proto);
        content.local_path = None;
        let wire = wire_message(&MessageContent::Media(content), Some(forward_context(0))).unwrap();
        let doc = wire.document_message.as_option().unwrap();
        assert_eq!(doc.direct_path.as_deref(), Some("/d"));
        assert_eq!(
            doc.context_info.as_option().and_then(|c| c.is_forwarded),
            Some(true)
        );
    }

    #[test]
    fn list_types_round_trip() {
        assert_eq!(list_type_of(LIST_TYPE_CUSTOM), ListType::CUSTOM);
        assert_eq!(ListType::CUSTOM.to_i32(), LIST_TYPE_CUSTOM);
        assert_eq!(list_type_of(9999), ListType::CUSTOM);
    }
}
