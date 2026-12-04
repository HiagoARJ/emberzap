//! Status (24 h): recebidos ao vivo e pelo histórico, recibo de visto, publicar e apagar,
//! responder e reagir, silenciar, download da mídia e limpeza dos expirados.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use emberzap_core::{
    Contact, Event, Media, MediaKind, Message, MessageContent, MessageKey, MessageStatus, Quoted,
    Reply, STATUS_BROADCAST, STATUS_TTL_SECS, StatusCommand, StatusContent, StatusItem,
};
use tokio::runtime::Handle;
use whatsapp_rust::proto_helpers::{MessageBuilderExt as _, build_quote_context};
use whatsapp_rust::types::events::{InboundMessage, Receipt};
use whatsapp_rust::types::presence::ReceiptType;
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::wacore::request::InfoQuery;
use whatsapp_rust::wacore_binary::NodeContent;
use whatsapp_rust::waproto::buffa::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{Jid, NodeBuilder, Server, StatusPrivacySetting, StatusSendOptions};

use crate::convert::{self, Converted, decode_media_opaque, encode_media_opaque};
use crate::ctx::Ctx;
use crate::jids::{LidMap, OwnIds, parse_bare};
use crate::media::{self, OutgoingMedia, UploadedBlob};
use crate::outbound::{
    blocking, deliver, now_secs, outgoing_message, own_jid, parse_jid, partial_path,
    remove_media_file, store_pending, with_store,
};
use crate::storage;

type FontType = wa::message::extended_text_message::FontType;

/// A cada quanto os status expirados são apagados enquanto o app fica aberto.
const CLEANUP_EVERY: Duration = Duration::from_secs(10 * 60);
/// Consulta de LIDs desconhecidos antes de publicar, em lotes.
const LID_LOOKUP_CHUNK: usize = 100;

// ---------------------------------------------------------------------------
// Conversão

/// Fonte do protocolo → índice da interface (Padrão, Serifada, Manuscrita, Máquina, Cursiva,
/// Cartaz).
fn font_index(font: FontType) -> u8 {
    match font {
        FontType::SYSTEM_TEXT => 1,
        FontType::FB_SCRIPT => 2,
        FontType::COURIERPRIME_BOLD => 3,
        FontType::MORNINGBREEZE_REGULAR => 4,
        FontType::CALISTOGA_REGULAR | FontType::EXO2_EXTRABOLD => 5,
        _ => 0,
    }
}

fn font_type(index: u8) -> FontType {
    match index {
        1 => FontType::SYSTEM_TEXT,
        2 => FontType::FB_SCRIPT,
        3 => FontType::COURIERPRIME_BOLD,
        4 => FontType::MORNINGBREEZE_REGULAR,
        5 => FontType::EXO2_EXTRABOLD,
        _ => FontType::SYSTEM,
    }
}

/// Conteúdo de um status; `None` para o que não é exibível como status (protocolo, tipos
/// sem suporte).
pub(crate) fn status_content(message: &wa::Message) -> Option<StatusContent> {
    let base = convert::unwrap_message(message);
    if let Some(ext) = base.extended_text_message.as_option() {
        let text = ext.text.clone().unwrap_or_default();
        return (!text.trim().is_empty()).then(|| StatusContent::Text {
            text,
            background_argb: ext.background_argb,
            font: ext.font.map(font_index),
        });
    }
    if let Some(text) = base
        .conversation
        .as_deref()
        .filter(|t| !t.trim().is_empty())
    {
        return Some(StatusContent::Text {
            text: text.to_owned(),
            background_argb: None,
            font: None,
        });
    }
    let proto = convert::media_proto_of(base)?;
    let media = convert::media_from_proto(&proto);
    matches!(
        media.kind,
        MediaKind::Image | MediaKind::Video | MediaKind::Gif | MediaKind::Audio | MediaKind::Voice
    )
    .then_some(StatusContent::Media(media))
}

fn status_key(id: &str, from_me: bool) -> MessageKey {
    MessageKey {
        chat: STATUS_BROADCAST.to_owned(),
        id: id.to_owned(),
        from_me,
    }
}

/// Resumo exibido na citação da resposta.
fn quote_preview(content: &StatusContent) -> String {
    let inner = match content {
        StatusContent::Text { text, .. } => MessageContent::Text(text.clone()).preview(),
        StatusContent::Media(media) => MessageContent::Media(media.clone()).preview(),
    };
    format!("Status · {inner}")
}

/// Corpo citado na resposta: o próprio status (cor e fonte, ou a mídia com miniatura).
fn quote_body(content: &StatusContent) -> wa::Message {
    match content {
        StatusContent::Text {
            text,
            background_argb,
            font,
        } => wa::Message {
            extended_text_message: MessageField::some(wa::message::ExtendedTextMessage {
                text: Some(text.clone()),
                background_argb: *background_argb,
                font: font.map(font_type),
                ..Default::default()
            }),
            ..Default::default()
        },
        StatusContent::Media(media) => match decode_media_opaque(&media.opaque) {
            Ok(proto) => media::proto_message(proto, None),
            Err(_) => wa::Message::text(quote_preview(content)),
        },
    }
}

// ---------------------------------------------------------------------------
// Entrada

/// Status recebido ao vivo ou pela fila offline (`chat = status@broadcast`). Síncrono no
/// SQLite, como o resto do tratamento de mensagens. Retorna `true` se algo mudou.
pub(crate) async fn on_message(
    ctx: &Ctx,
    inbound: &InboundMessage,
    lids: &LidMap,
    own: &OwnIds,
) -> bool {
    let info = &inbound.info;
    let from_me = info.source.is_from_me;
    let sender = if from_me {
        own.me_string()
    } else {
        lids.normalize(&info.source.sender)
    };
    if sender.is_empty() {
        return false;
    }
    match convert::convert_message(&inbound.message) {
        // Só quem publicou revoga: o status é da mesma autoria da revogação.
        Converted::Revoke(target) => remove(ctx, &status_key(&target.id, from_me)).await,
        Converted::Content { .. } => {
            let Some(content) = status_content(&inbound.message) else {
                return false;
            };
            let item = StatusItem {
                key: status_key(&info.id, from_me),
                sender: sender.clone(),
                timestamp: info.timestamp.timestamp(),
                content,
                viewed: from_me,
            };
            if !from_me {
                let push_name = info.push_name.trim();
                if !push_name.is_empty() {
                    remember_push_name(ctx, &sender, push_name);
                }
            }
            let stored = store_item(ctx, &item);
            // Só ao vivo/fila offline: o histórico de status (import) não baixa sozinho.
            if stored {
                crate::autodownload::on_new_status(ctx, &item);
            }
            stored
        }
        // Reações aos próprios status e mensagens de protocolo não aparecem.
        _ => false,
    }
}

fn store_item(ctx: &Ctx, item: &StatusItem) -> bool {
    if item.is_expired(now_secs()) {
        return false;
    }
    match ctx.store.upsert_status(item) {
        Ok(_) => true,
        Err(e) => {
            log::warn!("status não gravado: {e:#}");
            false
        }
    }
}

fn remember_push_name(ctx: &Ctx, jid: &str, push_name: &str) {
    if matches!(ctx.store.get_contact(jid), Ok(Some(c)) if c.push_name.as_deref() == Some(push_name))
    {
        return;
    }
    let contact = Contact {
        jid: jid.to_owned(),
        name: None,
        push_name: Some(push_name.to_owned()),
        avatar_path: None,
    };
    match ctx.store.upsert_contact(&contact) {
        Ok(()) => ctx.emit(Event::ContactsChanged),
        Err(e) => log::warn!("contato do status não gravado: {e:#}"),
    }
}

/// Apaga o status (revogado pela pessoa) e o arquivo baixado. Um status salvo fica.
async fn remove(ctx: &Ctx, key: &MessageKey) -> bool {
    if ctx.store.status_saved(key).unwrap_or(false) {
        return false;
    }
    match ctx.store.delete_status(key) {
        Ok(Some(item)) => {
            if !item.key.from_me
                && let Some(path) = item.media().and_then(|m| m.local_path.clone())
            {
                remove_media_file(ctx, path).await;
            }
            true
        }
        Ok(None) => false,
        Err(e) => {
            log::warn!("status revogado não apagado: {e:#}");
            false
        }
    }
}

/// Recibos em `status@broadcast`. Só o "lido em outro aparelho da conta" interessa: o status
/// visto no celular fica visto aqui também.
pub(crate) fn on_receipt(ctx: &Ctx, receipt: &Receipt) {
    if receipt.r#type != ReceiptType::ReadSelf {
        return;
    }
    let mut changed = false;
    for id in &receipt.message_ids {
        match ctx.store.set_status_viewed(&status_key(id, false)) {
            Ok(true) => changed = true,
            Ok(false) => {}
            Err(e) => log::warn!("status visto não gravado: {e:#}"),
        }
    }
    if changed {
        ctx.emit(Event::StatusChanged);
    }
}

/// Status de alguém silenciado ou reativado em outro aparelho (app state `userStatusMute`).
pub(crate) fn on_mute_update(ctx: &Ctx, jid: &str, muted: bool) {
    match ctx.store.set_status_muted(jid, muted) {
        Ok(()) => ctx.emit(Event::StatusChanged),
        Err(e) => log::warn!("silêncio de status não gravado: {e:#}"),
    }
}

/// Status do history sync (`statusV3Messages` e a conversa `status@broadcast`). Roda dentro
/// do `spawn_blocking` da importação.
pub(crate) fn import_history(
    ctx: &Ctx,
    runtime: &Handle,
    own: &OwnIds,
    messages: &[&wa::WebMessageInfo],
) -> usize {
    let now = now_secs();
    let mut lids = LidMap::default();
    own.teach(&mut lids);
    let raws: Vec<&str> = messages
        .iter()
        .flat_map(|wmi| {
            wmi.key
                .as_option()
                .and_then(|k| k.participant.as_deref())
                .into_iter()
                .chain(wmi.participant.as_deref())
        })
        .collect();
    runtime.block_on(lids.resolve_strs(&ctx.client, &raws));

    let me = own.me_string();
    let mut imported = 0;
    for wmi in messages {
        let (Some(key), Some(message)) = (wmi.key.as_option(), wmi.message.as_option()) else {
            continue;
        };
        let Some(id) = key.id.clone().filter(|id| !id.is_empty()) else {
            continue;
        };
        let timestamp = wmi.message_timestamp.map_or(0, |t| t as i64);
        if emberzap_core::status::is_expired(timestamp, now) {
            continue;
        }
        let from_me = key.from_me.unwrap_or(false);
        let sender = if from_me {
            me.clone()
        } else {
            match key.participant.as_deref().or(wmi.participant.as_deref()) {
                Some(raw) => lids.normalize_str(raw),
                None => continue,
            }
        };
        let Some(content) = status_content(message) else {
            continue;
        };
        // Recebido conta como visto só se o histórico o trouxe marcado como lido.
        let viewed = from_me || convert::status_from_history(wmi.status) >= MessageStatus::Read;
        let item = StatusItem {
            key: status_key(&id, from_me),
            sender,
            timestamp,
            content,
            viewed,
        };
        if store_item(ctx, &item) {
            imported += 1;
        }
    }
    if imported > 0 {
        ctx.emit(Event::StatusChanged);
    }
    imported
}

// ---------------------------------------------------------------------------
// Limpeza periódica

/// A sessão (pelo `alive` dela) cujas tarefas de fundo já começaram.
static CLEANUP_SESSION: Mutex<Option<Weak<AtomicBool>>> = Mutex::new(None);

/// `true` só na primeira chamada para esta sessão (reconexões emitem `Connected` de novo).
pub(crate) fn first_for_session(
    slot: &Mutex<Option<Weak<AtomicBool>>>,
    alive: &Arc<AtomicBool>,
) -> bool {
    let mut current = slot.lock().unwrap_or_else(PoisonError::into_inner);
    if current
        .as_ref()
        .and_then(Weak::upgrade)
        .is_some_and(|running| Arc::ptr_eq(&running, alive))
    {
        return false;
    }
    *current = Some(Arc::downgrade(alive));
    true
}

/// Chamado a cada `Connected`: na primeira vez da sessão, sobe a limpeza dos expirados.
pub(crate) fn on_connected(ctx: &Ctx) {
    if !first_for_session(&CLEANUP_SESSION, &ctx.alive) {
        return;
    }
    let ctx = ctx.clone();
    tokio::spawn(async move {
        while ctx.is_alive() {
            if let Err(e) = purge_expired(&ctx).await {
                log::warn!("limpeza de status falhou: {e:#}");
            }
            tokio::time::sleep(CLEANUP_EVERY).await;
        }
    });
}

/// Status com mais de 24 h saem, com o arquivo baixado, menos os que o usuário salvou (aba
/// "Salvos" da interface).
async fn purge_expired(ctx: &Ctx) -> Result<()> {
    let before = now_secs() - STATUS_TTL_SECS;
    let removed = with_store(ctx, move |store| store.purge_statuses(before)).await?;
    if removed.is_empty() {
        return Ok(());
    }
    for item in removed {
        if let Some(path) = item.media().and_then(|m| m.local_path.clone()) {
            remove_media_file(ctx, path).await;
        }
    }
    ctx.emit(Event::StatusChanged);
    Ok(())
}

// ---------------------------------------------------------------------------
// Download

/// Downloads de status em andamento (pedidos repetidos enquanto baixa são ignorados).
static DOWNLOADING: Mutex<BTreeSet<(String, bool)>> = Mutex::new(BTreeSet::new());

/// `DownloadMedia` com a chave de um status. A falha vira só `MediaFailed`.
pub(crate) fn request_download(ctx: &Ctx, key: MessageKey) {
    let slot = (key.id.clone(), key.from_me);
    if !DOWNLOADING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(slot.clone())
    {
        return;
    }
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let result = download(&ctx, &key).await;
        DOWNLOADING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&slot);
        if let Err(e) = result {
            log::warn!("download de status {} falhou: {e:#}", key.id);
            ctx.emit(Event::MediaFailed {
                key,
                message: format!("{e:#}"),
            });
        }
    });
}

async fn load(ctx: &Ctx, key: &MessageKey) -> Result<StatusItem> {
    let lookup = key.clone();
    with_store(ctx, move |store| store.get_status(&lookup))
        .await?
        .filter(|item| !item.is_expired(now_secs()))
        .ok_or_else(|| anyhow!("Esse status expirou."))
}

async fn download(ctx: &Ctx, key: &MessageKey) -> Result<()> {
    let item = load(ctx, key).await?;
    let Some(media) = item.media() else {
        bail!("o status não tem mídia");
    };
    if let Some(existing) = media.local_path.clone() {
        let probe = existing.clone();
        if blocking(move || Ok(probe.is_file())).await? {
            ctx.emit(Event::MediaDownloaded {
                key: key.clone(),
                path: existing,
            });
            ctx.emit(Event::StatusChanged);
            return Ok(());
        }
    }
    let proto = decode_media_opaque(&media.opaque)?;
    let mime = if media.mime.is_empty() {
        media::proto_mime(&proto).unwrap_or_default().to_owned()
    } else {
        media.mime.clone()
    };
    let name = media::media_file_name(&format!("status-{}", key.id), &mime, None);
    let (store, media_dir, sender) = (
        ctx.store.clone(),
        ctx.media_dir.clone(),
        item.sender.clone(),
    );
    let path =
        blocking(move || Ok(storage::status_dir(&*store, &media_dir, &sender).join(name))).await?;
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
    let file = match ctx
        .client
        .download_to_writer(media::proto_downloadable(&proto), file)
        .await
    {
        Ok(file) => file,
        Err(err) => {
            let cleanup = partial.clone();
            let _ = blocking(move || Ok(std::fs::remove_file(cleanup))).await;
            return Err(err).context("download ou descriptografia falhou");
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

    let (stored_key, stored_path) = (key.clone(), path.clone());
    with_store(ctx, move |store| {
        store.set_status_media_path(&stored_key, &stored_path)
    })
    .await?;
    ctx.emit(Event::MediaDownloaded {
        key: key.clone(),
        path,
    });
    ctx.emit(Event::StatusChanged);
    Ok(())
}

// ---------------------------------------------------------------------------
// Comandos

fn answer(reply: &Reply<()>, result: Result<()>) {
    if let Err(err) = &result {
        log::warn!("comando de status falhou: {err:#}");
    }
    reply.send(result.map_err(|err| format!("{err:#}")));
}

pub(crate) async fn handle(ctx: &Ctx, command: StatusCommand) {
    match command {
        StatusCommand::MarkViewed { key, reply } => answer(&reply, mark_viewed(ctx, key).await),
        StatusCommand::PostText {
            text,
            background_argb,
            font,
            reply,
        } => answer(&reply, post_text(ctx, text, background_argb, font).await),
        StatusCommand::PostMedia {
            path,
            caption,
            reply,
        } => answer(&reply, post_media(ctx, path, caption).await),
        StatusCommand::Delete { key, reply } => answer(&reply, delete(ctx, key).await),
        StatusCommand::Mute { jid, muted, reply } => answer(&reply, mute(ctx, jid, muted).await),
        StatusCommand::Reply { key, text, reply } => {
            answer(&reply, reply_to(ctx, key, text).await);
        }
        StatusCommand::React { key, emoji, reply } => {
            answer(&reply, react(ctx, key, emoji).await);
        }
        StatusCommand::Save { key, saved, reply } => answer(&reply, save(ctx, key, saved).await),
    }
}

/// Salvar guarda o status em `media\status\salvos\<pessoa>\` e ele fica depois das 24 h;
/// desfazer volta a deixá-lo expirar.
async fn save(ctx: &Ctx, key: MessageKey, saved: bool) -> Result<()> {
    let lookup = key.clone();
    let stored = with_store(ctx, move |store| store.get_status(&lookup))
        .await?
        .ok_or_else(|| anyhow!("Esse status não existe mais."))?;
    let missing = stored
        .media()
        .is_some_and(|m| m.local_path.as_ref().is_none_or(|p| !p.is_file()));
    if saved && missing {
        download(ctx, &key).await?;
    }
    let media_dir = ctx.media_dir.clone();
    with_store(ctx, move |store| {
        let item = store
            .get_status(&key)?
            .ok_or_else(|| anyhow!("Esse status não existe mais."))?;
        storage::save_status(store, &media_dir, &item, saved)
    })
    .await?;
    ctx.emit(Event::StatusChanged);
    Ok(())
}

/// JID de quem publicou como o protocolo o endereça: status são endereçados por LID, então o
/// LID conhecido vence o número.
async fn author_jid(ctx: &Ctx, sender: &str) -> Result<Jid> {
    let jid = parse_jid(sender)?;
    if jid.is_pn()
        && let Ok(Some(entry)) = ctx.client.get_lid_pn_entry(&jid).await
    {
        return Ok(Jid::lid(&*entry.lid));
    }
    Ok(jid)
}

async fn mark_viewed(ctx: &Ctx, key: MessageKey) -> Result<()> {
    let item = load(ctx, &key).await?;
    if item.key.from_me {
        return Ok(());
    }
    let lookup = key.clone();
    if with_store(ctx, move |store| store.set_status_viewed(&lookup)).await? {
        ctx.emit(Event::StatusChanged);
    }
    // Como no WhatsApp: com a confirmação de leitura desligada, quem publicou não fica
    // sabendo que você viu (e você também não vê quem viu os seus).
    let receipts_off = ctx
        .client
        .persistence_manager()
        .get_device_snapshot()
        .read_receipts_disabled;
    if receipts_off {
        return Ok(());
    }
    let author = author_jid(ctx, &item.sender).await?;
    ctx.client
        .mark_as_read(&Jid::status_broadcast(), Some(&author), &[key.id.as_str()])
        .await
        .context("recibo de visualização não enviado")
}

/// Quem recebe os próprios status, segundo a privacidade de status da conta.
struct Audience {
    recipients: Vec<Jid>,
    privacy: StatusPrivacySetting,
}

/// Lista padrão da privacidade de status (`<iq xmlns="status"><privacy/>`): o tipo e os
/// usuários da lista escolhida.
async fn status_privacy(ctx: &Ctx) -> Result<(StatusPrivacySetting, Vec<String>)> {
    let query = InfoQuery::get(
        "status",
        Jid::new("", Server::Pn),
        Some(NodeContent::Nodes(vec![
            NodeBuilder::new("privacy").build(),
        ])),
    );
    let response = ctx
        .client
        .send_iq(query)
        .await
        .context("o WhatsApp não respondeu a privacidade do status")?;
    let node = response.get();
    let privacy = node
        .get_optional_child("privacy")
        .ok_or_else(|| anyhow!("resposta sem <privacy>"))?;
    let lists: Vec<_> = privacy
        .children()
        .map(|children| {
            children
                .iter()
                .filter(|n| n.tag.as_ref() == "list")
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let chosen = lists
        .iter()
        .find(|list| {
            list.get_attr("default")
                .is_some_and(|v| v.as_str() == "true")
        })
        .or_else(|| lists.first());
    let Some(list) = chosen else {
        return Ok((StatusPrivacySetting::Contacts, Vec::new()));
    };
    let kind = list
        .get_attr("type")
        .map(|v| v.as_str().into_owned())
        .unwrap_or_default();
    let users = list
        .children()
        .map(|children| {
            children
                .iter()
                .filter(|n| n.tag.as_ref() == "user")
                .filter_map(|n| n.get_attr("jid").map(|v| v.as_str().into_owned()))
                .collect()
        })
        .unwrap_or_default();
    let setting = match kind.as_str() {
        "allowlist" | "whitelist" => StatusPrivacySetting::AllowList,
        "denylist" | "blacklist" => StatusPrivacySetting::DenyList,
        _ => StatusPrivacySetting::Contacts,
    };
    Ok((setting, users))
}

/// Contatos salvos na agenda (os que têm nome do telefone), sem a própria conta.
fn address_book(ctx: &Ctx, own: &OwnIds) -> Result<Vec<String>> {
    Ok(ctx
        .store
        .list_contacts()?
        .into_iter()
        .filter(|c| c.name.is_some())
        .map(|c| c.jid)
        .filter(|jid| jid.ends_with("@s.whatsapp.net") || jid.ends_with("@lid"))
        .filter(|jid| !own.is_me(jid))
        .collect())
}

async fn audience(ctx: &Ctx) -> Result<Audience> {
    let own = OwnIds::from_client(&ctx.client);
    let (privacy, listed) = match status_privacy(ctx).await {
        Ok(found) => found,
        Err(e) => {
            // Sem a lista, o padrão do WhatsApp: todos os contatos.
            log::warn!("privacidade do status indisponível, usando contatos: {e:#}");
            (StatusPrivacySetting::Contacts, Vec::new())
        }
    };
    let lookup_ctx = ctx.clone();
    let book = blocking(move || address_book(&lookup_ctx, &own)).await?;
    let mut lids = LidMap::default();
    OwnIds::from_client(&ctx.client).teach(&mut lids);
    let listed_raw: Vec<&str> = listed.iter().map(String::as_str).collect();
    lids.resolve_strs(&ctx.client, &listed_raw).await;
    let listed: HashSet<String> = listed.iter().map(|raw| lids.normalize_str(raw)).collect();
    let chosen: Vec<String> = match privacy {
        StatusPrivacySetting::AllowList => listed.into_iter().collect(),
        StatusPrivacySetting::DenyList => book
            .into_iter()
            .filter(|jid| !listed.contains(jid))
            .collect(),
        _ => book,
    };
    let mut seen = HashSet::new();
    let recipients: Vec<Jid> = chosen
        .iter()
        .filter_map(|raw| parse_bare(raw))
        .filter(|jid| jid.is_pn() || jid.is_lid())
        .filter(|jid| seen.insert(jid.to_string()))
        .collect();
    if recipients.is_empty() {
        bail!(
            "Ninguém pode ver seus status: salve contatos na agenda do celular ou revise a \
             privacidade do status."
        );
    }
    learn_missing_lids(ctx, &recipients).await;
    Ok(Audience {
        recipients,
        privacy,
    })
}

/// O envio de status só alcança números cujo LID a sessão já conhece; os demais são
/// consultados antes (o `usync` grava o par).
async fn learn_missing_lids(ctx: &Ctx, recipients: &[Jid]) {
    let mut missing = Vec::new();
    for jid in recipients.iter().filter(|jid| jid.is_pn()) {
        if !matches!(ctx.client.get_lid_pn_entry(jid).await, Ok(Some(_))) {
            missing.push(jid.clone());
        }
    }
    for chunk in missing.chunks(LID_LOOKUP_CHUNK) {
        if let Err(e) = ctx.client.contacts().is_on_whatsapp(chunk).await {
            log::debug!("consulta de LIDs para o status falhou: {e}");
        }
    }
}

fn options(audience: &Audience, id: &str) -> StatusSendOptions {
    StatusSendOptions {
        privacy: audience.privacy,
        message_id: Some(id.to_owned()),
        ..Default::default()
    }
}

async fn save_mine(ctx: &Ctx, id: String, content: StatusContent) -> Result<()> {
    let item = StatusItem {
        key: status_key(&id, true),
        sender: own_jid(ctx)?,
        timestamp: now_secs(),
        content,
        viewed: true,
    };
    with_store(ctx, move |store| store.upsert_status(&item).map(|_| ())).await?;
    ctx.emit(Event::StatusChanged);
    Ok(())
}

async fn post_text(ctx: &Ctx, text: String, background_argb: u32, font: u8) -> Result<()> {
    if text.trim().is_empty() {
        bail!("Digite um texto para o status.");
    }
    let audience = audience(ctx).await?;
    let id = ctx.client.generate_message_id();
    ctx.client
        .status()
        .send_text(
            &text,
            background_argb,
            font_type(font),
            &audience.recipients,
            options(&audience, &id),
        )
        .await
        .context("o WhatsApp não aceitou o status")?;
    log::info!(
        "status de texto publicado para {} contatos",
        audience.recipients.len()
    );
    save_mine(
        ctx,
        id,
        StatusContent::Text {
            text,
            background_argb: Some(background_argb),
            font: Some(font),
        },
    )
    .await
}

/// Lê e analisa a foto ou o vídeo (bloqueante).
fn prepare_media(
    path: &Path,
    caption: Option<String>,
) -> Result<(MediaKind, Vec<u8>, OutgoingMedia)> {
    let bytes =
        std::fs::read(path).with_context(|| format!("não foi possível ler {}", path.display()))?;
    if bytes.is_empty() {
        bail!("o arquivo está vazio");
    }
    let mime = media::mime_for_path(path);
    let mut meta = OutgoingMedia {
        mime: mime.to_owned(),
        caption: caption.filter(|c| !c.trim().is_empty()),
        ..Default::default()
    };
    let kind = if mime.starts_with("image/") {
        let info = media::inspect_image(&bytes).context("imagem inválida")?;
        meta.width = Some(info.width);
        meta.height = Some(info.height);
        meta.thumbnail = info.thumbnail;
        MediaKind::Image
    } else if mime.starts_with("video/") {
        let info = media::mp4_info(&bytes);
        meta.duration_secs = info.duration_secs;
        meta.width = info.width;
        meta.height = info.height;
        MediaKind::Video
    } else {
        bail!(
            "Esse tipo de arquivo não pode ser publicado no status: escolha uma foto ou um vídeo."
        );
    };
    Ok((kind, bytes, meta))
}

async fn post_media(ctx: &Ctx, path: PathBuf, caption: Option<String>) -> Result<()> {
    let source = path.clone();
    let (kind, bytes, meta) = blocking(move || prepare_media(&source, caption)).await?;
    let size = bytes.len() as u64;
    let audience = audience(ctx).await?;
    let upload = ctx
        .client
        .upload(
            bytes,
            media::upload_media_type(kind),
            UploadOptions::default(),
        )
        .await
        .context("falha no upload")?;
    let proto = media::build_proto(kind, UploadedBlob::from(upload), meta.clone());
    let opaque = encode_media_opaque(&proto);
    let id = ctx.client.generate_message_id();
    ctx.client
        .status()
        .send_raw(
            media::proto_message(proto, None),
            &audience.recipients,
            options(&audience, &id),
        )
        .await
        .context("o WhatsApp não aceitou o status")?;
    log::info!(
        "status com mídia publicado para {} contatos",
        audience.recipients.len()
    );
    let media = Media {
        kind,
        mime: meta.mime,
        file_name: None,
        size: Some(size),
        caption: meta.caption,
        duration_secs: meta.duration_secs,
        width: meta.width,
        height: meta.height,
        thumbnail: meta.thumbnail,
        local_path: Some(path),
        opaque,
    };
    save_mine(ctx, id, StatusContent::Media(media)).await
}

async fn delete(ctx: &Ctx, key: MessageKey) -> Result<()> {
    if !key.from_me {
        bail!("Só dá para apagar os próprios status.");
    }
    let lookup = key.clone();
    if with_store(ctx, move |store| store.get_status(&lookup))
        .await?
        .is_none()
    {
        bail!("Esse status não existe mais.");
    }
    // A revogação precisa chegar aos mesmos aparelhos que receberam o status.
    let audience = audience(ctx).await?;
    let revoke_id = ctx.client.generate_message_id();
    ctx.client
        .status()
        .revoke(
            key.id.clone(),
            &audience.recipients,
            options(&audience, &revoke_id),
        )
        .await
        .context("o WhatsApp não aceitou apagar o status")?;
    with_store(ctx, move |store| store.delete_status(&key).map(|_| ())).await?;
    ctx.emit(Event::StatusChanged);
    Ok(())
}

async fn mute(ctx: &Ctx, jid: String, muted: bool) -> Result<()> {
    let target = parse_jid(&jid)?;
    let stored = jid.clone();
    with_store(ctx, move |store| store.set_status_muted(&stored, muted)).await?;
    ctx.emit(Event::StatusChanged);
    if let Err(err) = ctx
        .client
        .chat_actions()
        .set_user_status_mute(&target, muted)
        .await
    {
        with_store(ctx, move |store| store.set_status_muted(&jid, !muted)).await?;
        ctx.emit(Event::StatusChanged);
        return Err(err).context("o WhatsApp não aceitou silenciar os status");
    }
    Ok(())
}

async fn reply_to(ctx: &Ctx, key: MessageKey, text: String) -> Result<()> {
    if text.trim().is_empty() {
        bail!("Digite uma resposta.");
    }
    let item = load(ctx, &key).await?;
    if item.key.from_me {
        bail!("Não dá para responder ao próprio status.");
    }
    let chat = item.sender.clone();
    let to = parse_jid(&chat)?;
    let mut context = build_quote_context(
        key.id.clone(),
        item.sender.clone(),
        &quote_body(&item.content),
    );
    // É isto que faz o WhatsApp mostrar a resposta como "respondeu ao seu status".
    context.remote_jid = Some(STATUS_BROADCAST.to_owned());

    let reply_key = MessageKey {
        chat,
        id: ctx.client.generate_message_id(),
        from_me: true,
    };
    let mut pending: Message = outgoing_message(
        reply_key.clone(),
        own_jid(ctx)?,
        MessageContent::Text(text.clone()),
    );
    pending.quoted = Some(Quoted {
        id: key.id.clone(),
        sender: item.sender.clone(),
        preview: quote_preview(&item.content),
        chat: None,
    });
    store_pending(ctx, pending).await?;
    deliver(
        ctx,
        to,
        wa::Message::text_with_context(text, context),
        &reply_key,
    )
    .await
}

async fn react(ctx: &Ctx, key: MessageKey, emoji: String) -> Result<()> {
    let item = load(ctx, &key).await?;
    if item.key.from_me {
        bail!("Não dá para reagir ao próprio status.");
    }
    let author = author_jid(ctx, &item.sender).await?;
    let message = wa::Message {
        reaction_message: MessageField::some(wa::message::ReactionMessage {
            key: MessageField::some(wa::MessageKey {
                remote_jid: Some(STATUS_BROADCAST.to_owned()),
                from_me: Some(false),
                id: Some(key.id.clone()),
                participant: Some(author.to_string()),
            }),
            text: Some(emoji),
            sender_timestamp_ms: Some(now_secs().saturating_mul(1000)),
            ..Default::default()
        }),
        ..Default::default()
    };
    // Reação a status vai só para quem publicou (e para os aparelhos da conta).
    ctx.client
        .status()
        .send_raw(
            message,
            std::slice::from_ref(&author),
            StatusSendOptions::default(),
        )
        .await
        .context("reação ao status não enviada")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_round_trip_for_every_ui_font() {
        for index in 0..emberzap_core::status::STATUS_FONTS {
            assert_eq!(font_index(font_type(index)), index);
        }
        assert_eq!(font_index(FontType::SYSTEM_BOLD), 0);
        assert_eq!(font_index(FontType::CALISTOGA_REGULAR), 5);
        assert_eq!(font_type(200), FontType::SYSTEM);
    }

    #[test]
    fn text_and_media_statuses_are_recognized() {
        let text = wa::Message {
            extended_text_message: MessageField::some(wa::message::ExtendedTextMessage {
                text: Some("bom dia".into()),
                background_argb: Some(0xFF1E88E5),
                font: Some(FontType::FB_SCRIPT),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            status_content(&text),
            Some(StatusContent::Text {
                text: "bom dia".into(),
                background_argb: Some(0xFF1E88E5),
                font: Some(2),
            })
        );
        let image = wa::Message {
            image_message: MessageField::some(wa::message::ImageMessage {
                caption: Some("praia".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let Some(StatusContent::Media(media)) = status_content(&image) else {
            panic!("esperava mídia");
        };
        assert_eq!(media.kind, MediaKind::Image);
        assert_eq!(media.caption.as_deref(), Some("praia"));
        let document = wa::Message {
            document_message: MessageField::some(Default::default()),
            ..Default::default()
        };
        assert_eq!(status_content(&document), None);
        assert_eq!(status_content(&wa::Message::text("  ")), None);
    }

    #[test]
    fn reply_quotes_the_status() {
        let content = StatusContent::Text {
            text: "alguém indica um livro?".into(),
            background_argb: Some(0xFF5C6BC0),
            font: Some(1),
        };
        let body = quote_body(&content);
        let ext = body.extended_text_message.as_option().unwrap();
        assert_eq!(ext.background_argb, Some(0xFF5C6BC0));
        assert_eq!(ext.font, Some(FontType::SYSTEM_TEXT));
        assert_eq!(quote_preview(&content), "Status · alguém indica um livro?");
    }

    #[test]
    fn background_tasks_start_once_per_session() {
        let slot = Mutex::new(None);
        let first = Arc::new(AtomicBool::new(true));
        assert!(first_for_session(&slot, &first));
        assert!(!first_for_session(&slot, &first));
        let second = Arc::new(AtomicBool::new(true));
        assert!(first_for_session(&slot, &second));
        drop(second);
        // Sessão anterior encerrada (Arc solto): a próxima começa de novo.
        assert!(first_for_session(&slot, &Arc::new(AtomicBool::new(true))));
    }
}
