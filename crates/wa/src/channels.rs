//! Canais (newsletters): metadados, seguir/deixar de seguir, convite, criação, diretório e a
//! sincronização dos canais seguidos (o history sync não traz as mensagens deles).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, Weak};

use anyhow::{Context, Result, anyhow, bail};
use emberzap_core::{
    CHANNEL_SEARCH_UNAVAILABLE, ChannelCommand, ChannelInfo, ChannelRole, ChatKind, ChatPatch,
    Contact, Event, LinkPreview, Message, MessageKey, MessageStatus, Reply,
};
use whatsapp_rust::http::HttpRequest;
use whatsapp_rust::serde_json::Value;
use whatsapp_rust::wacore::iq::mex_operations::{
    create_newsletter, fetch_newsletter_directory_list, fetch_newsletter_directory_search_results,
    fetch_recommended_newsletters,
};
use whatsapp_rust::{
    Jid, MexRequest, NewsletterMessage, NewsletterMetadata, NewsletterRole, NewsletterVerification,
};

use crate::convert::{self, Converted};
use crate::ctx::Ctx;
use crate::media;
use crate::outbound::{blocking, own_jid, parse_jid, with_store, write_atomically};
use crate::status::first_for_session;

/// Mensagens recentes buscadas de cada canal seguido.
const RECENT_MESSAGES: u32 = 30;
/// Páginas mais antigas pedidas para completar prévias de link, e quantas no máximo.
const BACKFILL_PAGE: u32 = 100;
const MAX_BACKFILL_PAGES: usize = 5;
/// Resultados pedidos ao diretório.
const DIRECTORY_LIMIT: i64 = 30;
/// Servidor das fotos de canal (o metadado traz só o `direct_path`).
const MEDIA_HOST: &str = "https://mmg.whatsapp.net";

static SYNC_SESSION: Mutex<Option<Weak<AtomicBool>>> = Mutex::new(None);

fn answer<T>(reply: &Reply<T>, result: Result<T>) {
    if let Err(err) = &result {
        log::warn!("comando de canal falhou: {err:#}");
    }
    reply.send(result.map_err(|err| format!("{err:#}")));
}

pub(crate) async fn handle(ctx: &Ctx, command: ChannelCommand) {
    match command {
        ChannelCommand::Info { jid, reply } => answer(&reply, info(ctx, &jid).await),
        ChannelCommand::Search { query, reply } => answer(&reply, search(ctx, &query).await),
        ChannelCommand::Recommended { reply } => answer(&reply, recommended(ctx).await),
        ChannelCommand::Follow { jid, reply } => answer(&reply, follow(ctx, &jid).await),
        ChannelCommand::Unfollow { jid, reply } => answer(&reply, unfollow(ctx, &jid).await),
        ChannelCommand::FromInvite { code, reply } => {
            answer(&reply, from_invite(ctx, &code).await);
        }
        ChannelCommand::Create {
            name,
            description,
            picture_jpeg,
            reply,
        } => answer(&reply, create(ctx, name, description, picture_jpeg).await),
    }
}

fn newsletter_jid(jid: &str) -> Result<Jid> {
    let parsed = parse_jid(jid)?;
    if !jid.ends_with("@newsletter") {
        bail!("Esse JID não é de um canal.");
    }
    Ok(parsed)
}

fn role_from(role: Option<&NewsletterRole>) -> Option<ChannelRole> {
    role.map(|role| match role {
        NewsletterRole::Owner => ChannelRole::Owner,
        NewsletterRole::Admin => ChannelRole::Admin,
        NewsletterRole::Subscriber => ChannelRole::Subscriber,
        _ => ChannelRole::Guest,
    })
}

fn role_from_text(role: &str) -> Option<ChannelRole> {
    match role.to_ascii_lowercase().as_str() {
        "owner" => Some(ChannelRole::Owner),
        "admin" => Some(ChannelRole::Admin),
        "subscriber" => Some(ChannelRole::Subscriber),
        "guest" => Some(ChannelRole::Guest),
        _ => None,
    }
}

/// Canal já seguido neste aparelho (a conversa existe).
async fn is_followed_locally(ctx: &Ctx, jid: &str) -> bool {
    let lookup = jid.to_owned();
    matches!(
        with_store(ctx, move |store| store.get_chat(&lookup)).await,
        Ok(Some(chat)) if chat.kind == ChatKind::Newsletter
    )
}

/// Metadados brutos de um canal, da biblioteca ou do JSON do diretório.
struct RawChannel {
    jid: String,
    name: String,
    description: Option<String>,
    subscribers: Option<u64>,
    verified: bool,
    picture: Option<String>,
    invite_code: Option<String>,
    role: Option<ChannelRole>,
}

impl From<NewsletterMetadata> for RawChannel {
    fn from(meta: NewsletterMetadata) -> Self {
        Self {
            jid: meta.jid.to_string(),
            name: meta.name,
            description: meta.description,
            subscribers: Some(meta.subscriber_count),
            verified: meta.verification == NewsletterVerification::Verified,
            // A prévia é bem menor; a foto inteira só se não houver prévia.
            picture: meta.preview_url.or(meta.picture_url),
            invite_code: meta.invite_code,
            role: role_from(meta.role.as_ref()),
        }
    }
}

/// Número que o GraphQL manda ora como texto, ora como número.
fn json_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
}

fn json_text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Um item do diretório/criação (`{ id, thread_metadata: {...}, viewer_metadata: {...} }`).
fn raw_from_json(value: &Value) -> Option<RawChannel> {
    let jid = json_text(&value["id"]).filter(|id| id.ends_with("@newsletter"))?;
    let thread = &value["thread_metadata"];
    Some(RawChannel {
        jid,
        name: json_text(&thread["name"]["text"]).unwrap_or_default(),
        description: json_text(&thread["description"]["text"]),
        subscribers: json_u64(&thread["subscribers_count"]),
        verified: thread["verification"]
            .as_str()
            .is_some_and(|v| v.eq_ignore_ascii_case("verified")),
        picture: json_text(&thread["preview"]["direct_path"])
            .or_else(|| json_text(&thread["picture"]["direct_path"])),
        invite_code: json_text(&thread["invite"]),
        role: value["viewer_metadata"]["role"]
            .as_str()
            .and_then(role_from_text),
    })
}

fn hash_hex(bytes: &[u8]) -> String {
    let hash = bytes
        .iter()
        .copied()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// Baixa a foto do canal para a pasta de avatares (uma vez por foto). Com `remember`, grava
/// como foto do contato com o JID do canal, que a lista de conversas usa.
async fn channel_avatar(
    ctx: &Ctx,
    jid: &str,
    direct_path: Option<&str>,
    remember: bool,
) -> Option<PathBuf> {
    let direct_path = direct_path.filter(|p| !p.is_empty())?;
    let path = ctx.avatar_dir.join(media::avatar_file_name(
        jid,
        &hash_hex(direct_path.as_bytes()),
    ));
    let probe = path.clone();
    let cached = blocking(move || Ok(probe.is_file())).await.unwrap_or(false);
    if !cached {
        let url = if direct_path.starts_with("https://") {
            direct_path.to_owned()
        } else {
            format!("{MEDIA_HOST}{direct_path}")
        };
        let response = match ctx.client.http_client.execute(HttpRequest::get(url)).await {
            Ok(response) if (200..300).contains(&response.status_code) => response,
            Ok(response) => {
                log::debug!("foto do canal: status {}", response.status_code);
                return None;
            }
            Err(e) => {
                log::debug!("foto do canal não baixada: {e}");
                return None;
            }
        };
        let target = path.clone();
        if let Err(e) = blocking(move || write_atomically(&target, &response.body)).await {
            log::debug!("foto do canal não gravada: {e:#}");
            return None;
        }
    }
    if remember {
        remember_avatar(ctx, jid, &path).await;
    }
    Some(path)
}

async fn remember_avatar(ctx: &Ctx, jid: &str, path: &std::path::Path) {
    let lookup = jid.to_owned();
    let previous = with_store(ctx, move |store| store.get_contact(&lookup))
        .await
        .ok()
        .flatten()
        .and_then(|c| c.avatar_path);
    if previous.as_deref() == Some(path) {
        return;
    }
    let contact = Contact {
        jid: jid.to_owned(),
        name: None,
        push_name: None,
        avatar_path: Some(path.to_owned()),
    };
    if let Err(e) = with_store(ctx, move |store| store.upsert_contact(&contact)).await {
        log::warn!("foto do canal não gravada no contato: {e:#}");
        return;
    }
    if let Some(old) = previous.filter(|old| old.starts_with(&ctx.avatar_dir)) {
        let _ = blocking(move || Ok(std::fs::remove_file(old))).await;
    }
    ctx.emit(Event::ContactsChanged);
}

/// Monta o `ChannelInfo`; o papel desconhecido vira "seguidor" se a conversa existe aqui.
async fn to_info(ctx: &Ctx, raw: RawChannel) -> ChannelInfo {
    let followed = is_followed_locally(ctx, &raw.jid).await;
    let role = raw.role.unwrap_or(if followed {
        ChannelRole::Subscriber
    } else {
        ChannelRole::Guest
    });
    let avatar_path = channel_avatar(ctx, &raw.jid, raw.picture.as_deref(), followed).await;
    if followed && !raw.name.is_empty() {
        let (jid, name) = (raw.jid.clone(), raw.name.clone());
        let renamed = with_store(ctx, move |store| {
            let current = store.get_chat(&jid)?.and_then(|c| c.name);
            if current.as_deref() == Some(name.as_str()) {
                return Ok(false);
            }
            let patch = ChatPatch {
                name: Some(name),
                ..Default::default()
            };
            store.patch_chat(&jid, &patch).map(|()| true)
        })
        .await;
        if matches!(renamed, Ok(true)) {
            ctx.emit(Event::ChatsChanged);
        }
    }
    ChannelInfo {
        jid: raw.jid,
        name: raw.name,
        description: raw.description,
        avatar_path,
        subscribers: raw.subscribers,
        verified: raw.verified,
        role,
        invite_code: raw.invite_code,
    }
}

async fn info(ctx: &Ctx, jid: &str) -> Result<ChannelInfo> {
    let target = newsletter_jid(jid)?;
    let meta = ctx
        .client
        .newsletter()
        .get_metadata(&target)
        .await
        .context("o WhatsApp não devolveu os dados do canal")?;
    Ok(to_info(ctx, meta.into()).await)
}

async fn from_invite(ctx: &Ctx, code: &str) -> Result<ChannelInfo> {
    let meta = ctx
        .client
        .newsletter()
        .get_metadata_by_invite(code)
        .await
        .map_err(|e| {
            log::warn!("canal pelo convite: {e}");
            anyhow!("Canal não encontrado. O link pode estar errado ou ter expirado.")
        })?;
    Ok(to_info(ctx, meta.into()).await)
}

/// Lista do diretório (busca, recomendados) a partir do JSON `{ result: [...] }`.
async fn directory_results(ctx: &Ctx, list: &Value) -> Vec<ChannelInfo> {
    let raws: Vec<RawChannel> = list["result"]
        .as_array()
        .map(|items| items.iter().filter_map(raw_from_json).collect())
        .unwrap_or_default();
    let mut out = Vec::with_capacity(raws.len());
    // Em sequência: cada foto já baixada antes é só uma consulta ao disco.
    for raw in raws {
        out.push(to_info(ctx, raw).await);
    }
    out
}

async fn search(ctx: &Ctx, query: &str) -> Result<Vec<ChannelInfo>> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    use fetch_newsletter_directory_search_results as op;
    let variables = op::Variables {
        fetch_status_metadata: Some(false),
        input: Some(op::Input {
            search_text: Some(query.to_owned()),
            limit: Some(DIRECTORY_LIMIT),
            categories: None,
            start_cursor: None,
        }),
    };
    let response = ctx
        .client
        .mex()
        .query(MexRequest::new(op::NAME, op::DOC_ID, variables))
        .await
        .map_err(|e| {
            log::warn!("busca no diretório de canais falhou: {e}");
            anyhow!(CHANNEL_SEARCH_UNAVAILABLE)
        })?;
    let data = response.data.unwrap_or(Value::Null);
    let list = &data["xwa2_newsletters_directory_search"];
    if list.is_null() {
        log::warn!("busca no diretório de canais sem resultado reconhecível");
        bail!(CHANNEL_SEARCH_UNAVAILABLE);
    }
    Ok(directory_results(ctx, list).await)
}

async fn recommended(ctx: &Ctx) -> Result<Vec<ChannelInfo>> {
    use fetch_recommended_newsletters as op;
    let variables = op::Variables {
        fetch_status_metadata: Some(false),
        input: Some(op::Input {
            limit: Some(DIRECTORY_LIMIT),
            country_codes: None,
        }),
    };
    let first = ctx
        .client
        .mex()
        .query(MexRequest::new(op::NAME, op::DOC_ID, variables))
        .await;
    let data = match first {
        Ok(response) => response.data.unwrap_or(Value::Null),
        Err(e) => {
            log::warn!("canais recomendados falharam, tentando a lista do diretório: {e}");
            Value::Null
        }
    };
    let list = &data["xwa2_newsletters_recommended"];
    if !list.is_null() {
        return Ok(without_followed(directory_results(ctx, list).await));
    }
    // Plano B: a lista geral do diretório.
    use fetch_newsletter_directory_list as list_op;
    let variables = list_op::Variables {
        fetch_status_metadata: Some(false),
        input: Some(list_op::Input {
            filters: None,
            limit: Some(DIRECTORY_LIMIT),
            start_cursor: None,
            view: None,
        }),
    };
    let response = ctx
        .client
        .mex()
        .query(MexRequest::new(list_op::NAME, list_op::DOC_ID, variables))
        .await
        .map_err(|e| {
            log::warn!("lista do diretório de canais falhou: {e}");
            anyhow!(CHANNEL_SEARCH_UNAVAILABLE)
        })?;
    let data = response.data.unwrap_or(Value::Null);
    let list = &data["xwa2_newsletters_directory_list"];
    if list.is_null() {
        bail!(CHANNEL_SEARCH_UNAVAILABLE);
    }
    Ok(without_followed(directory_results(ctx, list).await))
}

fn without_followed(channels: Vec<ChannelInfo>) -> Vec<ChannelInfo> {
    channels.into_iter().filter(|c| !c.role.follows()).collect()
}

async fn follow(ctx: &Ctx, jid: &str) -> Result<()> {
    let target = newsletter_jid(jid)?;
    let meta = ctx
        .client
        .newsletter()
        .join(&target)
        .await
        .context("o WhatsApp não aceitou seguir o canal")?;
    adopt(ctx, &target, meta.into()).await;
    ctx.emit(Event::ChatsChanged);
    Ok(())
}

/// Cria (ou atualiza) a conversa do canal seguido: nome, foto e mensagens recentes.
async fn adopt(ctx: &Ctx, target: &Jid, raw: RawChannel) {
    let jid = raw.jid.clone();
    let patch = ChatPatch {
        name: Some(raw.name.clone()).filter(|n| !n.is_empty()),
        ..Default::default()
    };
    let chat = jid.clone();
    if let Err(e) = with_store(ctx, move |store| store.patch_chat(&chat, &patch)).await {
        log::warn!("conversa do canal não gravada: {e:#}");
        return;
    }
    if channel_avatar(ctx, &jid, raw.picture.as_deref(), true)
        .await
        .is_none()
    {
        avatar_fallback(ctx, &jid).await;
    }
    sync_messages(ctx, target, &jid).await;
}

/// Foto do canal pelo caminho da foto de perfil (quando os metadados não trazem a imagem).
async fn avatar_fallback(ctx: &Ctx, jid: &str) {
    if let Err(e) = crate::outbound::fetch_avatar(ctx, jid.to_owned()).await {
        log::debug!("foto do canal indisponível: {e:#}");
    }
}

async fn unfollow(ctx: &Ctx, jid: &str) -> Result<()> {
    let target = newsletter_jid(jid)?;
    if let Ok(meta) = ctx.client.newsletter().get_metadata(&target).await
        && matches!(meta.role, Some(NewsletterRole::Owner))
    {
        bail!("Você é o dono deste canal: para sair, exclua o canal no celular.");
    }
    ctx.client
        .newsletter()
        .leave(&target)
        .await
        .context("o WhatsApp não aceitou deixar de seguir o canal")?;
    let chat = jid.to_owned();
    with_store(ctx, move |store| store.delete_chat(&chat)).await?;
    ctx.emit(Event::MessagesChanged {
        chat: jid.to_owned(),
    });
    ctx.emit(Event::ChatsChanged);
    Ok(())
}

/// Base64 padrão (com `=`), como o GraphQL espera a foto.
fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(char::from(TABLE[((n >> shift) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

async fn create(
    ctx: &Ctx,
    name: String,
    description: Option<String>,
    picture_jpeg: Option<Vec<u8>>,
) -> Result<ChannelInfo> {
    use create_newsletter as op;
    let variables = op::Variables {
        input: Some(op::Input {
            name: Some(name.clone()),
            description: description.clone(),
            picture: picture_jpeg.as_deref().map(base64),
        }),
    };
    let response = ctx
        .client
        .mex()
        .mutate(MexRequest::new(op::NAME, op::DOC_ID, variables))
        .await
        .context("o WhatsApp não aceitou criar o canal")?;
    let data = response.data.unwrap_or(Value::Null);
    let mut raw = raw_from_json(&data["xwa2_newsletter_create"])
        .ok_or_else(|| anyhow!("o WhatsApp não devolveu o canal criado"))?;
    raw.role = raw.role.or(Some(ChannelRole::Owner));
    if raw.name.is_empty() {
        raw.name = name;
    }
    if raw.description.is_none() {
        raw.description = description;
    }
    let jid = raw.jid.clone();
    let patch = ChatPatch {
        name: Some(raw.name.clone()),
        ..Default::default()
    };
    let chat = jid.clone();
    with_store(ctx, move |store| store.patch_chat(&chat, &patch)).await?;
    if let Some(jpeg) = picture_jpeg {
        let path = ctx
            .avatar_dir
            .join(media::avatar_file_name(&jid, &hash_hex(&jpeg)));
        let target = path.clone();
        match blocking(move || write_atomically(&target, &jpeg)).await {
            Ok(()) => remember_avatar(ctx, &jid, &path).await,
            Err(e) => log::warn!("foto do canal novo não gravada: {e:#}"),
        }
        // A foto local vale; a do servidor (mesma imagem) não precisa ser baixada.
        raw.picture = None;
    }
    ctx.emit(Event::ChatsChanged);
    let mut info = to_info(ctx, raw).await;
    if info.avatar_path.is_none() {
        let lookup = jid.clone();
        info.avatar_path = with_store(ctx, move |store| store.get_contact(&lookup))
            .await
            .ok()
            .flatten()
            .and_then(|c| c.avatar_path);
    }
    Ok(info)
}

/// Mensagem de canal (do histórico do servidor) no modelo do app, com a prévia do link.
fn message_from_newsletter(
    chat: &str,
    me: &str,
    item: &NewsletterMessage,
) -> Option<(Message, Option<LinkPreview>)> {
    let proto = item.message.as_ref()?;
    let Converted::Content {
        content,
        quoted,
        link,
        ..
    } = convert::convert_message(proto)
    else {
        return None;
    };
    let id = if item.message_id.is_empty() {
        item.server_id.to_string()
    } else {
        item.message_id.clone()
    };
    let from_me = item.is_sender;
    let message = Message {
        key: MessageKey {
            chat: chat.to_owned(),
            id,
            from_me,
        },
        sender: if from_me {
            me.to_owned()
        } else {
            chat.to_owned()
        },
        sender_name: None,
        timestamp: i64::try_from(item.timestamp).unwrap_or_default(),
        content,
        status: if from_me {
            MessageStatus::Sent
        } else {
            MessageStatus::Delivered
        },
        quoted: quoted.map(|mut q| {
            if q.sender.is_empty() {
                q.sender = chat.to_owned();
            }
            q
        }),
        reactions: Vec::new(),
        edited: false,
    };
    Some((message, link))
}

/// Uma página do histórico do canal gravada: quantas eram novas, quantas já existiam sem a
/// prévia do link (agora completadas), o tamanho e o `server_id` mais antigo (para a próxima).
struct Page {
    new: usize,
    repaired: usize,
    len: usize,
    oldest: Option<u64>,
}

async fn fetch_page(
    ctx: &Ctx,
    target: &Jid,
    chat: &str,
    count: u32,
    before: Option<u64>,
) -> Result<Page> {
    let items = ctx
        .client
        .newsletter()
        .get_messages(target.clone(), count, before)
        .await
        .context("o WhatsApp não devolveu as mensagens do canal")?;
    let oldest = items.iter().map(|i| i.server_id).min();
    let len = items.len();
    let me = own_jid(ctx).unwrap_or_default();
    let (messages, links): (Vec<Message>, Vec<Option<LinkPreview>>) = items
        .iter()
        .filter_map(|item| message_from_newsletter(chat, &me, item))
        .unzip();
    if messages.is_empty() {
        return Ok(Page {
            new: 0,
            repaired: 0,
            len,
            oldest,
        });
    }
    let (new, repaired) = with_store(ctx, move |store| {
        let mut repaired = 0;
        for (message, link) in messages.iter().zip(&links) {
            if link.is_some()
                && store.get_message(&message.key)?.is_some()
                && store.link_preview(&message.key)?.is_none()
            {
                repaired += 1;
            }
        }
        let new = store.upsert_messages(&messages)?;
        for (message, link) in messages.iter().zip(&links) {
            if let Some(link) = link {
                store.set_link_preview(&message.key, link)?;
            }
        }
        Ok((new, repaired))
    })
    .await?;
    Ok(Page {
        new,
        repaired,
        len,
        oldest,
    })
}

/// Mensagens recentes do canal e, voltando página por página, as antigas gravadas antes de o
/// app guardar a prévia do link (para de voltar quando uma página não tem nada a completar).
async fn sync_messages(ctx: &Ctx, target: &Jid, chat: &str) {
    let mut before = None;
    let mut changed = false;
    for page in 0..=MAX_BACKFILL_PAGES {
        let count = if page == 0 {
            RECENT_MESSAGES
        } else {
            BACKFILL_PAGE
        };
        match fetch_page(ctx, target, chat, count, before).await {
            Ok(p) => {
                changed |= p.new > 0 || p.repaired > 0;
                if p.repaired > 0 {
                    log::info!("{} prévias de link completadas num canal", p.repaired);
                }
                if p.repaired == 0 || p.len < count as usize || p.oldest.is_none() {
                    break;
                }
                before = p.oldest;
            }
            Err(e) => {
                log::warn!("mensagens do canal não buscadas: {e:#}");
                break;
            }
        }
        if !ctx.is_alive() {
            break;
        }
    }
    if changed {
        ctx.emit(Event::MessagesChanged {
            chat: chat.to_owned(),
        });
    }
}
/// Canais cujo nome já foi buscado nesta execução (um pedido por canal, não um por mensagem).
static NAMED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Mensagem de canal ao vivo: se a conversa ainda não tem nome (canal seguido pelo celular
/// depois da última sincronização), busca nome e foto pelos metadados.
pub(crate) fn on_message(ctx: &Ctx, chat: &str) {
    {
        let mut named = NAMED.lock().unwrap_or_else(|e| e.into_inner());
        if !named.get_or_insert_default().insert(chat.to_owned()) {
            return;
        }
    }
    let (ctx, chat) = (ctx.clone(), chat.to_owned());
    tokio::spawn(async move {
        let lookup = chat.clone();
        let unnamed = matches!(
            with_store(&ctx, move |store| store.get_chat(&lookup)).await,
            Ok(Some(c)) if c.name.is_none()
        );
        if !unnamed {
            return;
        }
        let Ok(target) = newsletter_jid(&chat) else {
            return;
        };
        match ctx.client.newsletter().get_metadata(&target).await {
            Ok(meta) => {
                let raw = RawChannel::from(meta);
                let patch = ChatPatch {
                    name: Some(raw.name.clone()).filter(|n| !n.is_empty()),
                    ..Default::default()
                };
                let jid = chat.clone();
                if with_store(&ctx, move |store| store.patch_chat(&jid, &patch))
                    .await
                    .is_ok()
                {
                    ctx.emit(Event::ChatsChanged);
                }
                if channel_avatar(&ctx, &chat, raw.picture.as_deref(), true)
                    .await
                    .is_none()
                {
                    avatar_fallback(&ctx, &chat).await;
                }
            }
            Err(e) => {
                log::warn!("nome do canal indisponível: {e}");
                avatar_fallback(&ctx, &chat).await;
            }
        }
    });
}

/// No primeiro `Connected` da sessão: os canais seguidos viram conversas com nome, foto e as
/// mensagens recentes; conversas de canais que deixaram de ser seguidos somem.
pub(crate) fn on_connected(ctx: &Ctx) {
    if !first_for_session(&SYNC_SESSION, &ctx.alive) {
        return;
    }
    let ctx = ctx.clone();
    tokio::spawn(async move {
        if let Err(e) = sync_followed(&ctx).await {
            log::warn!("sincronização dos canais falhou: {e:#}");
        }
    });
}

async fn sync_followed(ctx: &Ctx) -> Result<()> {
    let subscribed = match ctx.client.newsletter().list_subscribed().await {
        Ok(subscribed) => subscribed,
        Err(e) => {
            // O servidor passou a recusar essa consulta (MEX 400). Sem a lista, segue com os
            // canais que já são conversas aqui, um por um, e não apaga nenhum.
            log::warn!(
                "lista de canais seguidos indisponível ({e}); usando os canais já conhecidos"
            );
            return sync_known(ctx).await;
        }
    };
    log::info!("{} canais seguidos", subscribed.len());
    let mut followed = HashSet::new();
    for meta in subscribed {
        if !ctx.is_alive() {
            return Ok(());
        }
        let target = meta.jid.clone();
        let raw = RawChannel::from(meta);
        followed.insert(raw.jid.clone());
        adopt(ctx, &target, raw).await;
    }
    // Lista vazia pode ser falha do servidor: aí não se apaga nada.
    if !followed.is_empty() {
        let stale = with_store(ctx, move |store| {
            let stale: Vec<String> = store
                .list_chats()?
                .into_iter()
                .filter(|c| c.kind == ChatKind::Newsletter && !followed.contains(&c.jid))
                .map(|c| c.jid)
                .collect();
            for jid in &stale {
                store.delete_chat(jid)?;
            }
            Ok(stale)
        })
        .await?;
        if !stale.is_empty() {
            log::info!("{} conversas de canais não seguidos removidas", stale.len());
        }
    }
    ctx.emit(Event::ChatsChanged);
    Ok(())
}

/// Canais que já são conversas aqui: nome e foto pelos metadados de cada um (ou a foto pelo
/// caminho de foto de perfil, se nem os metadados vierem) e as mensagens.
async fn sync_known(ctx: &Ctx) -> Result<()> {
    let known: Vec<String> = with_store(ctx, |store| {
        Ok(store
            .list_chats()?
            .into_iter()
            .filter(|c| c.kind == ChatKind::Newsletter)
            .map(|c| c.jid)
            .collect())
    })
    .await?;
    log::info!("{} canais conhecidos para sincronizar", known.len());
    for jid in known {
        if !ctx.is_alive() {
            return Ok(());
        }
        let Ok(target) = newsletter_jid(&jid) else {
            continue;
        };
        match ctx.client.newsletter().get_metadata(&target).await {
            Ok(meta) => adopt(ctx, &target, meta.into()).await,
            Err(e) => {
                log::warn!("dados do canal indisponíveis: {e}");
                avatar_fallback(ctx, &jid).await;
                sync_messages(ctx, &target, &jid).await;
            }
        }
    }
    ctx.emit(Event::ChatsChanged);
    ctx.emit(Event::ContactsChanged);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsapp_rust::serde_json::json;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xFF, 0xD8, 0xFF, 0xE0]), "/9j/4A==");
    }

    #[test]
    fn directory_json_is_parsed_leniently() {
        let item = json!({
            "id": "120363000000000001@newsletter",
            "thread_metadata": {
                "name": { "text": "Canal de Teste" },
                "description": { "text": "" },
                "subscribers_count": "1234",
                "verification": "VERIFIED",
                "preview": { "direct_path": "/v/t61/preview" },
                "picture": { "direct_path": "/v/t61/full" },
                "invite": "0029VaTESTE0000000000000"
            },
            "viewer_metadata": { "role": "SUBSCRIBER" }
        });
        let raw = raw_from_json(&item).unwrap();
        assert_eq!(raw.jid, "120363000000000001@newsletter");
        assert_eq!(raw.name, "Canal de Teste");
        assert_eq!(raw.description, None);
        assert_eq!(raw.subscribers, Some(1234));
        assert!(raw.verified);
        assert_eq!(raw.picture.as_deref(), Some("/v/t61/preview"));
        assert_eq!(raw.invite_code.as_deref(), Some("0029VaTESTE0000000000000"));
        assert_eq!(raw.role, Some(ChannelRole::Subscriber));

        let numeric = json!({
            "id": "120363000000000002@newsletter",
            "thread_metadata": { "subscribers_count": 99 }
        });
        let raw = raw_from_json(&numeric).unwrap();
        assert_eq!(raw.subscribers, Some(99));
        assert!(!raw.verified);
        assert_eq!(raw.role, None);

        assert!(raw_from_json(&json!({ "id": "5511@s.whatsapp.net" })).is_none());
        assert!(raw_from_json(&json!(null)).is_none());
    }

    #[test]
    fn newsletter_messages_become_channel_messages() {
        let chat = "120363000000000001@newsletter";
        let item = NewsletterMessage {
            message_id: "ABC".into(),
            server_id: 42,
            timestamp: 1_700_000_000,
            message_type: whatsapp_rust::NewsletterMessageType::Text,
            is_sender: false,
            message: Some(whatsapp_rust::waproto::whatsapp::Message {
                conversation: Some("novidade".into()),
                ..Default::default()
            }),
            reactions: Vec::new(),
        };
        let (message, link) = message_from_newsletter(chat, "me@s.whatsapp.net", &item).unwrap();
        assert!(link.is_none(), "texto sem link não tem prévia");
        assert_eq!(message.key.id, "ABC");
        assert_eq!(message.sender, chat);
        assert_eq!(message.timestamp, 1_700_000_000);
        assert_eq!(
            message.content,
            emberzap_core::MessageContent::Text("novidade".into())
        );

        let no_id = NewsletterMessage {
            message_id: String::new(),
            is_sender: true,
            ..item.clone()
        };
        let (message, _) = message_from_newsletter(chat, "me@s.whatsapp.net", &no_id).unwrap();
        assert_eq!(message.key.id, "42");
        assert!(message.key.from_me);
        assert_eq!(message.sender, "me@s.whatsapp.net");

        let empty = NewsletterMessage {
            message: None,
            ..item
        };
        assert!(message_from_newsletter(chat, "me", &empty).is_none());
    }
}
