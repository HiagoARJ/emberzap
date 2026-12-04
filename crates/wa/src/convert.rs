//! Conversão entre os tipos do protocolo e o modelo do ferrozap.
//!
//! Tudo aqui é puro: nenhum acesso a rede ou armazenamento. JIDs que saem
//! daqui (remetente da citação, participante da chave alvo) vêm crus, como
//! estavam no protobuf; quem chama normaliza (LID → telefone, sem dispositivo).
//!
//! # Formato de `Media.opaque`
//!
//! `opaque` = 1 byte de tag + o submessage protobuf serializado
//! (`buffa::Message::encode_to_vec`), sem nenhum envelope extra:
//!
//! | tag | submessage                                                   |
//! |-----|--------------------------------------------------------------|
//! | `1` | `wa::message::ImageMessage`                                  |
//! | `2` | `wa::message::VideoMessage` (inclui GIF e vídeo-recado/PTV)  |
//! | `3` | `wa::message::AudioMessage` (inclui mensagem de voz)         |
//! | `4` | `wa::message::DocumentMessage`                               |
//! | `5` | `wa::message::StickerMessage`                                |
//!
//! O enum é o `MediaProto` de `media.rs`. O `context_info` do submessage é
//! zerado antes de serializar: ele só carrega citação/menções (que podem
//! conter outra mensagem inteira) e não serve para baixar o arquivo. Os campos de download (`url`,
//! `direct_path`, `media_key`, `file_sha256`, `file_enc_sha256`,
//! `file_length`, `mimetype`) ficam intactos.

use anyhow::{Context, Result, bail};
use ferrozap_core::{
    LinkPreview, Media, MediaKind, MessageContent, MessageStatus, Quoted, first_url, jid_user,
};
use whatsapp_rust::buffa::{Message as _, MessageField};
use whatsapp_rust::types::presence::ReceiptType;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::jids::LidMap;
use crate::media::MediaProto;

use wa::message::pin_in_chat_message::Type as PinType;
use wa::message::protocol_message::Type as ProtocolType;
use wa::web_message_info::{Status as WmiStatus, StubType};

const TAG_IMAGE: u8 = 1;
const TAG_VIDEO: u8 = 2;
const TAG_AUDIO: u8 = 3;
const TAG_DOCUMENT: u8 = 4;
const TAG_STICKER: u8 = 5;

/// Serializa a mídia para `Media.opaque` (veja o topo do módulo).
pub(crate) fn encode_media_opaque(media: &MediaProto) -> Vec<u8> {
    fn tagged(tag: u8, body: Vec<u8>) -> Vec<u8> {
        let mut out = Vec::with_capacity(body.len() + 1);
        out.push(tag);
        out.extend(body);
        out
    }
    match media {
        MediaProto::Image(m) => {
            let mut m = m.clone();
            m.context_info = MessageField::default();
            tagged(TAG_IMAGE, m.encode_to_vec())
        }
        MediaProto::Video(m) => {
            let mut m = m.clone();
            m.context_info = MessageField::default();
            tagged(TAG_VIDEO, m.encode_to_vec())
        }
        MediaProto::Audio(m) => {
            let mut m = m.clone();
            m.context_info = MessageField::default();
            tagged(TAG_AUDIO, m.encode_to_vec())
        }
        MediaProto::Document(m) => {
            let mut m = m.clone();
            m.context_info = MessageField::default();
            tagged(TAG_DOCUMENT, m.encode_to_vec())
        }
        MediaProto::Sticker(m) => {
            let mut m = m.clone();
            m.context_info = MessageField::default();
            tagged(TAG_STICKER, m.encode_to_vec())
        }
    }
}

pub(crate) fn decode_media_opaque(bytes: &[u8]) -> Result<MediaProto> {
    let Some((&tag, body)) = bytes.split_first() else {
        bail!("mídia sem dados para download");
    };
    Ok(match tag {
        TAG_IMAGE => MediaProto::Image(
            wa::message::ImageMessage::decode_from_slice(body).context("dados de imagem")?,
        ),
        TAG_VIDEO => MediaProto::Video(
            wa::message::VideoMessage::decode_from_slice(body).context("dados de vídeo")?,
        ),
        TAG_AUDIO => MediaProto::Audio(
            wa::message::AudioMessage::decode_from_slice(body).context("dados de áudio")?,
        ),
        TAG_DOCUMENT => MediaProto::Document(
            wa::message::DocumentMessage::decode_from_slice(body).context("dados de documento")?,
        ),
        TAG_STICKER => MediaProto::Sticker(
            wa::message::StickerMessage::decode_from_slice(body).context("dados de figurinha")?,
        ),
        other => bail!("tipo de mídia desconhecido nos dados guardados: {other}"),
    })
}

/// Chave da mensagem alvo de uma revogação, edição ou reação, como veio no
/// protobuf. `from_me` é relativo a quem enviou a mensagem de protocolo.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TargetKey {
    pub id: String,
    pub from_me: Option<bool>,
    pub participant: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Converted {
    /// Mensagem visível. `quoted.sender` vem cru (pode estar vazio quando o
    /// protobuf não diz quem foi citado).
    Content {
        content: MessageContent,
        quoted: Option<Quoted>,
        /// JIDs citados com "@" no texto (`ContextInfo.mentionedJid`), crus — em grupos
        /// costumam vir como LID, e o texto traz `@<usuário do LID>`.
        mentions: Vec<String>,
        /// Cartão do link (texto com prévia), gravado à parte (`ChatStore::set_link_preview`).
        link: Option<LinkPreview>,
    },
    Revoke(TargetKey),
    Edit {
        target: TargetKey,
        content: MessageContent,
        /// Menções do texto editado (o mesmo que em `Content`).
        mentions: Vec<String>,
    },
    /// `emoji = None` remove a reação.
    Reaction {
        target: TargetKey,
        emoji: Option<String>,
        ts_ms: Option<i64>,
    },
    /// Versão HD (ou o vídeo de uma foto com movimento) de uma mídia já enviada: substitui a
    /// mídia da mensagem `parent` em vez de virar outra mensagem.
    HdUpgrade {
        parent: TargetKey,
        content: MessageContent,
    },
    /// Mensagem fixada (`duration_secs` = por quanto tempo) ou desafixada no topo da conversa.
    Pin {
        target: TargetKey,
        pinned: bool,
        duration_secs: Option<u32>,
        ts_ms: Option<i64>,
    },
    /// Alguém ligou/desligou as mensagens temporárias da conversa; segundos,
    /// `0` = desligadas.
    Ephemeral(u32),
    /// Mensagem de serviço que não aparece na conversa.
    Ignore,
}

/// Prazo padrão de uma fixação sem duração no protobuf (o padrão do WhatsApp: 7 dias).
const DEFAULT_PIN_SECS: u32 = 7 * 86_400;

/// Até quando vale uma fixação feita em `at` (segundos Unix).
pub(crate) fn pin_until(at: i64, duration_secs: Option<u32>) -> i64 {
    at + i64::from(duration_secs.filter(|d| *d > 0).unwrap_or(DEFAULT_PIN_SECS))
}

/// Aviso exibido quando as mensagens temporárias mudam.
pub(crate) fn ephemeral_notice(seconds: u32) -> String {
    const DAY: u32 = 86_400;
    let label = match seconds {
        0 => return "Mensagens temporárias desativadas".to_owned(),
        DAY => "24 horas".to_owned(),
        s if s == 7 * DAY => "7 dias".to_owned(),
        s if s == 90 * DAY => "90 dias".to_owned(),
        s if s % DAY == 0 => format!("{} dias", s / DAY),
        s if s % 3600 == 0 => format!("{} h", s / 3600),
        s => format!("{s} s"),
    };
    format!("Mensagens temporárias ativadas: {label}")
}

/// Forma de onda guardada no `AudioMessage` (64 valores 0–100). Outros
/// tamanhos são reamostrados para 64; vazio ou ausente dá `None`.
pub(crate) fn waveform_from_proto(raw: Option<&[u8]>) -> Option<[u8; 64]> {
    let raw = raw.filter(|r| !r.is_empty())?;
    let mut out = [0u8; 64];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = raw[i * raw.len() / 64].min(100);
    }
    Some(out)
}

/// Tira os envelopes (enviada por outro aparelho, temporária, visualização
/// única, documento com legenda, menção de grupo...) em qualquer ordem de
/// aninhamento.
pub(crate) fn unwrap_message(msg: &wa::Message) -> &wa::Message {
    let mut current = msg;
    // Limite só para não girar para sempre num protobuf malicioso.
    for _ in 0..16 {
        let next = current
            .device_sent_message
            .as_option()
            .and_then(|m| m.message.as_option())
            .or_else(|| future_proof_inner(current));
        match next {
            Some(inner) => current = inner,
            None => break,
        }
    }
    current
}

fn future_proof_inner(msg: &wa::Message) -> Option<&wa::Message> {
    [
        &msg.ephemeral_message,
        &msg.view_once_message,
        &msg.view_once_message_v2,
        &msg.view_once_message_v2_extension,
        &msg.document_with_caption_message,
        &msg.edited_message,
        &msg.group_mentioned_message,
        &msg.lottie_sticker_message,
        // Figurinha com som: a figurinha (com o áudio no campo 26) vem dentro deste envelope.
        &msg.audio_sticker_message,
        &msg.spoiler_message,
        &msg.associated_child_message,
        &msg.bot_forwarded_message,
    ]
    .into_iter()
    .find_map(|field| field.as_option().and_then(|w| w.message.as_option()))
}

pub(crate) fn convert_message(msg: &wa::Message) -> Converted {
    let base = unwrap_message(msg);

    if let Some(pm) = base.protocol_message.as_option() {
        let target = pm.key.as_option().and_then(target_key);
        return match (pm.r#type, target) {
            (Some(ProtocolType::EPHEMERAL_SETTING), _) => {
                Converted::Ephemeral(pm.ephemeral_expiration.unwrap_or(0))
            }
            (Some(ProtocolType::REVOKE), Some(target)) => Converted::Revoke(target),
            (Some(ProtocolType::MESSAGE_EDIT), Some(target)) | (None, Some(target))
                if pm.edited_message.is_set() =>
            {
                let edited = pm.edited_message.as_option().map(unwrap_message);
                match edited.and_then(content_of) {
                    Some(content) => Converted::Edit {
                        target,
                        content,
                        mentions: edited.map(mentions_of).unwrap_or_default(),
                    },
                    None => Converted::Ignore,
                }
            }
            _ => Converted::Ignore,
        };
    }

    if let Some(reaction) = base.reaction_message.as_option() {
        let Some(target) = reaction.key.as_option().and_then(target_key) else {
            return Converted::Ignore;
        };
        return Converted::Reaction {
            target,
            emoji: reaction.text.clone().filter(|t| !t.is_empty()),
            ts_ms: reaction.sender_timestamp_ms,
        };
    }

    if let Some(pin) = base.pin_in_chat_message.as_option() {
        let Some(target) = pin.key.as_option().and_then(target_key) else {
            return Converted::Ignore;
        };
        // O prazo vem no `messageContextInfo` da mensagem de fora (ou do envelope).
        let duration_secs = [msg, base].into_iter().find_map(|m| {
            m.message_context_info
                .as_option()
                .and_then(|info| info.message_add_on_duration_in_secs)
        });
        return Converted::Pin {
            target,
            pinned: pin.r#type != Some(PinType::UNPIN_FOR_ALL),
            duration_secs,
            ts_ms: pin.sender_timestamp_ms,
        };
    }

    match (content_of(base), dual_upload(msg)) {
        (Some(content @ MessageContent::Media(_)), Some(DualUpload::Hd(parent))) => {
            Converted::HdUpgrade { parent, content }
        }
        // O vídeo de uma foto com movimento: a foto já está na conversa.
        (_, Some(DualUpload::MotionVideo)) => Converted::Ignore,
        (Some(content), _) => Converted::Content {
            content,
            quoted: context_info(base).and_then(quoted_from_context),
            mentions: mentions_of(base),
            link: link_preview_of(base),
        },
        (None, _) => Converted::Ignore,
    }
}

#[derive(Debug, PartialEq)]
enum DualUpload {
    /// Versão HD da mídia da mensagem principal.
    Hd(TargetKey),
    MotionVideo,
}

/// Segunda metade de um "envio duplo": o celular manda a foto/vídeo normal e logo depois a
/// versão HD (ou o vídeo de uma foto com movimento), ligada à primeira por
/// `messageAssociation`. O WhatsApp oficial mostra uma mensagem só. A ligação pode estar em
/// qualquer envelope.
fn dual_upload(msg: &wa::Message) -> Option<DualUpload> {
    use wa::message_association::AssociationType as A;
    let mut current = msg;
    for _ in 0..16 {
        let assoc = current
            .message_context_info
            .as_option()
            .and_then(|c| c.message_association.as_option());
        match assoc.and_then(|a| a.association_type) {
            Some(A::HD_IMAGE_DUAL_UPLOAD | A::HD_VIDEO_DUAL_UPLOAD | A::HEVC_VIDEO_DUAL_UPLOAD) => {
                return assoc
                    .and_then(|a| a.parent_message_key.as_option())
                    .and_then(target_key)
                    .map(DualUpload::Hd);
            }
            Some(A::MOTION_PHOTO) => return Some(DualUpload::MotionVideo),
            _ => {}
        }
        current = current
            .device_sent_message
            .as_option()
            .and_then(|m| m.message.as_option())
            .or_else(|| future_proof_inner(current))?;
    }
    None
}

/// JIDs citados com "@" (`ContextInfo.mentionedJid`), crus.
fn mentions_of(base: &wa::Message) -> Vec<String> {
    context_info(base)
        .map(|c| {
            c.mentioned_jid
                .iter()
                .filter(|j| !j.is_empty())
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// Troca no texto (ou legenda) as menções `@<usuário do LID>` por `@<telefone>` quando o
/// mapeamento é conhecido, para a interface conseguir mostrar o nome salvo do contato.
pub(crate) fn rewrite_mentions(content: &mut MessageContent, mentions: &[String], lids: &LidMap) {
    let text = match content {
        MessageContent::Text(text) => text,
        MessageContent::Media(media) => match media.caption.as_mut() {
            Some(caption) => caption,
            None => return,
        },
        _ => return,
    };
    for raw in mentions {
        let lid_user = jid_user(raw);
        let normalized = lids.normalize_str(raw);
        let pn_user = jid_user(&normalized);
        if lid_user.is_empty() || pn_user == lid_user {
            continue;
        }
        *text = replace_mention(text, lid_user, pn_user);
    }
}

/// Substitui `@antigo` por `@novo` só quando o número não continua (evita trocar o começo
/// de um número maior).
fn replace_mention(text: &str, old: &str, new: &str) -> String {
    let needle = format!("@{old}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find(&needle) {
        let after = &rest[pos + needle.len()..];
        out.push_str(&rest[..pos]);
        if after.starts_with(|c: char| c.is_ascii_digit()) {
            out.push_str(&needle);
        } else {
            out.push('@');
            out.push_str(new);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

fn target_key(key: &wa::MessageKey) -> Option<TargetKey> {
    let id = key.id.clone().filter(|id| !id.is_empty())?;
    Some(TargetKey {
        id,
        from_me: key.from_me,
        participant: key.participant.clone().filter(|p| !p.is_empty()),
    })
}

/// Prévia de um texto com link: título, descrição, miniatura embutida e, se o remetente
/// mandou, a referência da imagem grande no CDN (o próprio `ExtendedTextMessage` sem texto nem
/// contexto, lido de volta por `link_image_ref`). `None` sem nada para mostrar além do link.
pub(crate) fn link_preview_of(base: &wa::Message) -> Option<LinkPreview> {
    let ext = base.extended_text_message.as_option()?;
    let url = non_empty(ext.matched_text.as_deref())
        .or_else(|| ext.text.as_deref().and_then(first_url).map(str::to_owned))?;
    let title = non_empty(ext.title.as_deref());
    let description = non_empty(ext.description.as_deref());
    let thumbnail = ext.jpeg_thumbnail.clone().filter(|t| !t.is_empty());
    let has_hq = ext
        .thumbnail_direct_path
        .as_deref()
        .is_some_and(|p| !p.is_empty());
    if title.is_none() && thumbnail.is_none() && !has_hq {
        return None;
    }
    let hq = if has_hq {
        let mut slim = ext.clone();
        slim.text = None;
        slim.jpeg_thumbnail = None;
        slim.context_info = MessageField::default();
        slim.encode_to_vec()
    } else {
        Vec::new()
    };
    Some(LinkPreview {
        url,
        title,
        description,
        thumbnail,
        hq,
        hq_path: None,
    })
}

/// Onde baixar a imagem grande de uma prévia (`LinkPreview.hq`): caminho no CDN, o SHA-256 que
/// o corpo baixado deve ter e, em conversas cifradas, a chave (em canais vem aberta).
pub(crate) struct LinkImageRef {
    pub direct_path: String,
    pub body_sha256: Vec<u8>,
    pub media_key: Option<Vec<u8>>,
}

pub(crate) fn link_image_ref(hq: &[u8]) -> Option<LinkImageRef> {
    let ext = wa::message::ExtendedTextMessage::decode_from_slice(hq).ok()?;
    let direct_path = ext.thumbnail_direct_path.filter(|p| !p.is_empty())?;
    let media_key = ext.media_key.filter(|k| k.len() == 32);
    // Cifrada: o corpo é o cifrado (hash `thumbnail_enc_sha256`); aberta: o próprio JPEG.
    let body_sha256 = if media_key.is_some() {
        ext.thumbnail_enc_sha256
    } else {
        ext.thumbnail_sha256
    }
    .filter(|h| !h.is_empty())?;
    Some(LinkImageRef {
        direct_path,
        body_sha256,
        media_key,
    })
}

/// Conteúdo visível de uma mensagem já sem envelopes; `None` para mensagens
/// de serviço que não devem aparecer na conversa.
pub(crate) fn content_of(base: &wa::Message) -> Option<MessageContent> {
    if let Some(text) = base.conversation.as_deref()
        && !text.is_empty()
    {
        return Some(MessageContent::Text(text.to_owned()));
    }
    if let Some(ext) = base.extended_text_message.as_option() {
        return Some(MessageContent::Text(ext.text.clone().unwrap_or_default()));
    }
    if let Some(proto) = media_proto_of(base) {
        return Some(MessageContent::Media(media_from_proto(&proto)));
    }
    if let Some(loc) = base.location_message.as_option() {
        return Some(MessageContent::Location {
            latitude: loc.degrees_latitude.unwrap_or_default(),
            longitude: loc.degrees_longitude.unwrap_or_default(),
            name: non_empty(loc.name.as_deref()).or_else(|| non_empty(loc.address.as_deref())),
        });
    }
    if let Some(loc) = base.live_location_message.as_option() {
        return Some(MessageContent::Location {
            latitude: loc.degrees_latitude.unwrap_or_default(),
            longitude: loc.degrees_longitude.unwrap_or_default(),
            name: Some(
                non_empty(loc.caption.as_deref())
                    .unwrap_or_else(|| "Localização em tempo real".to_owned()),
            ),
        });
    }
    if let Some(contact) = base.contact_message.as_option() {
        return Some(MessageContent::ContactCard {
            display_name: contact.display_name.clone().unwrap_or_default(),
            vcard: contact.vcard.clone().unwrap_or_default(),
        });
    }
    if let Some(array) = base.contacts_array_message.as_option() {
        let display_name = non_empty(array.display_name.as_deref())
            .unwrap_or_else(|| format!("{} contatos", array.contacts.len()));
        let vcard = array
            .contacts
            .iter()
            .filter_map(|c| c.vcard.as_deref())
            .collect::<Vec<_>>()
            .join("\n");
        return Some(MessageContent::ContactCard {
            display_name,
            vcard,
        });
    }
    let poll = [
        &base.poll_creation_message,
        &base.poll_creation_message_v2,
        &base.poll_creation_message_v3,
        &base.poll_creation_message_v5,
        &base.poll_creation_message_v6,
    ]
    .into_iter()
    .find_map(MessageField::as_option);
    if let Some(poll) = poll {
        let name = poll.name.as_deref().unwrap_or_default();
        return Some(MessageContent::Unsupported(format!("Enquete: {name}")));
    }
    if base.event_message.is_set() {
        return Some(MessageContent::Unsupported("Evento".to_owned()));
    }
    if base.call.is_set() || base.call_log_messsage.is_set() || base.bcall_message.is_set() {
        return Some(MessageContent::System("Chamada de voz ou vídeo".to_owned()));
    }
    if base.group_invite_message.is_set() {
        return Some(MessageContent::Unsupported("Convite para grupo".to_owned()));
    }
    if base.buttons_message.is_set()
        || base.template_message.is_set()
        || base.list_message.is_set()
        || base.interactive_message.is_set()
    {
        return Some(MessageContent::Unsupported(
            "Mensagem interativa".to_owned(),
        ));
    }
    if base.buttons_response_message.is_set()
        || base.list_response_message.is_set()
        || base.template_button_reply_message.is_set()
        || base.interactive_response_message.is_set()
    {
        return Some(MessageContent::Unsupported(
            "Resposta a mensagem interativa".to_owned(),
        ));
    }
    if base.product_message.is_set() || base.order_message.is_set() {
        return Some(MessageContent::Unsupported("Produto ou pedido".to_owned()));
    }
    if base.send_payment_message.is_set()
        || base.request_payment_message.is_set()
        || base.payment_invite_message.is_set()
    {
        return Some(MessageContent::Unsupported("Pagamento".to_owned()));
    }
    None
}

/// Submessage de mídia de uma mensagem já sem envelopes.
pub(crate) fn media_proto_of(base: &wa::Message) -> Option<MediaProto> {
    if let Some(m) = base.image_message.as_option() {
        return Some(MediaProto::Image(m.clone()));
    }
    if let Some(m) = base.video_message.as_option() {
        return Some(MediaProto::Video(m.clone()));
    }
    if let Some(m) = base.ptv_message.as_option() {
        return Some(MediaProto::Video(m.clone()));
    }
    if let Some(m) = base.audio_message.as_option() {
        return Some(MediaProto::Audio(m.clone()));
    }
    if let Some(m) = base.document_message.as_option() {
        return Some(MediaProto::Document(m.clone()));
    }
    base.sticker_message
        .as_option()
        .map(|m| MediaProto::Sticker(m.clone()))
}

pub(crate) fn media_from_proto(proto: &MediaProto) -> Media {
    let opaque = encode_media_opaque(proto);
    match proto {
        MediaProto::Image(m) => Media {
            kind: MediaKind::Image,
            mime: mime_or(m.mimetype.as_deref(), "image/jpeg"),
            file_name: None,
            size: m.file_length,
            caption: non_empty(m.caption.as_deref()),
            duration_secs: None,
            width: m.width,
            height: m.height,
            thumbnail: m.jpeg_thumbnail.clone().filter(|t| !t.is_empty()),
            local_path: None,
            opaque,
        },
        MediaProto::Video(m) => Media {
            kind: if m.gif_playback == Some(true) {
                MediaKind::Gif
            } else {
                MediaKind::Video
            },
            mime: mime_or(m.mimetype.as_deref(), "video/mp4"),
            file_name: None,
            size: m.file_length,
            caption: non_empty(m.caption.as_deref()),
            duration_secs: m.seconds,
            width: m.width,
            height: m.height,
            thumbnail: m.jpeg_thumbnail.clone().filter(|t| !t.is_empty()),
            local_path: None,
            opaque,
        },
        MediaProto::Audio(m) => Media {
            kind: if m.ptt == Some(true) {
                MediaKind::Voice
            } else {
                MediaKind::Audio
            },
            mime: mime_or(m.mimetype.as_deref(), "audio/ogg; codecs=opus"),
            file_name: None,
            size: m.file_length,
            caption: None,
            duration_secs: m.seconds,
            width: None,
            height: None,
            thumbnail: None,
            local_path: None,
            opaque,
        },
        MediaProto::Document(m) => Media {
            kind: MediaKind::Document,
            mime: mime_or(m.mimetype.as_deref(), "application/octet-stream"),
            file_name: non_empty(m.file_name.as_deref()).or_else(|| non_empty(m.title.as_deref())),
            size: m.file_length,
            caption: non_empty(m.caption.as_deref()),
            duration_secs: None,
            width: None,
            height: None,
            thumbnail: m.jpeg_thumbnail.clone().filter(|t| !t.is_empty()),
            local_path: None,
            opaque,
        },
        MediaProto::Sticker(m) => Media {
            kind: MediaKind::Sticker,
            mime: mime_or(m.mimetype.as_deref(), "image/webp"),
            file_name: None,
            size: m.file_length,
            caption: None,
            duration_secs: None,
            width: m.width,
            height: m.height,
            thumbnail: m.png_thumbnail.clone().filter(|t| !t.is_empty()),
            local_path: None,
            opaque,
        },
    }
}

/// `ContextInfo` do primeiro submessage que o carrega.
pub(crate) fn context_info(base: &wa::Message) -> Option<&wa::ContextInfo> {
    macro_rules! first_context {
        ($($field:ident),+ $(,)?) => {
            None$(.or_else(|| base.$field.as_option().and_then(|m| m.context_info.as_option())))+
        };
    }
    first_context!(
        extended_text_message,
        image_message,
        video_message,
        ptv_message,
        audio_message,
        document_message,
        sticker_message,
        location_message,
        live_location_message,
        contact_message,
        contacts_array_message,
        poll_creation_message,
        poll_creation_message_v2,
        poll_creation_message_v3,
    )
}

fn quoted_from_context(ctx: &wa::ContextInfo) -> Option<Quoted> {
    let id = ctx.stanza_id.clone().filter(|id| !id.is_empty())?;
    let preview = ctx
        .quoted_message
        .as_option()
        .map(unwrap_message)
        .and_then(content_of)
        .map(|c| c.preview())
        .unwrap_or_default();
    Some(Quoted {
        id,
        sender: ctx.participant.clone().unwrap_or_default(),
        preview,
        // Só vem preenchido em citação de outra conversa (o WhatsApp omite na mesma);
        // quem grava ainda descarta se for igual à conversa atual.
        chat: ctx.remote_jid.clone().filter(|jid| !jid.is_empty()),
    })
}

/// Se a mensagem alvo de uma reação/edição/revogação foi enviada pela conta.
///
/// `key_from_me` vem da perspectiva de quem mandou a mensagem de protocolo:
/// quando foi outra pessoa, `true` significa "a mensagem é dela".
pub(crate) fn target_from_me(
    carrier_from_me: bool,
    key_from_me: Option<bool>,
    participant_is_me: bool,
    is_group: bool,
) -> bool {
    let key_from_me = key_from_me.unwrap_or(false);
    if carrier_from_me {
        return key_from_me;
    }
    if key_from_me {
        return false;
    }
    if is_group { participant_is_me } else { true }
}

pub(crate) fn status_from_history(status: Option<WmiStatus>) -> MessageStatus {
    match status {
        Some(WmiStatus::ERROR) => MessageStatus::Failed,
        Some(WmiStatus::PENDING) => MessageStatus::Pending,
        Some(WmiStatus::DELIVERY_ACK) => MessageStatus::Delivered,
        Some(WmiStatus::READ) => MessageStatus::Read,
        Some(WmiStatus::PLAYED) => MessageStatus::Played,
        Some(WmiStatus::SERVER_ACK) | None => MessageStatus::Sent,
    }
}

/// Status que um recibo dá às mensagens enviadas pela conta.
pub(crate) fn receipt_status(receipt: &ReceiptType) -> Option<MessageStatus> {
    match receipt {
        ReceiptType::Sent => Some(MessageStatus::Sent),
        ReceiptType::Delivered => Some(MessageStatus::Delivered),
        ReceiptType::Read => Some(MessageStatus::Read),
        ReceiptType::Played => Some(MessageStatus::Played),
        _ => None,
    }
}

/// Conteúdo de um "stub" do histórico (aviso do sistema sem protobuf de
/// mensagem). `name` converte um JID dos parâmetros em algo exibível.
pub(crate) fn stub_content(
    stub: StubType,
    params: &[String],
    name: &dyn Fn(&str) -> String,
) -> Option<MessageContent> {
    let who = || {
        let names: Vec<String> = params.iter().map(|p| name(p)).collect();
        if names.is_empty() {
            "Alguém".to_owned()
        } else {
            names.join(", ")
        }
    };
    let text = match stub {
        StubType::REVOKE => return Some(MessageContent::Revoked),
        StubType::GROUP_CREATE => "Grupo criado".to_owned(),
        StubType::GROUP_CHANGE_SUBJECT => match params.first() {
            Some(subject) => format!("Nome do grupo alterado para \"{subject}\""),
            None => "Nome do grupo alterado".to_owned(),
        },
        StubType::GROUP_CHANGE_ICON => "Imagem do grupo alterada".to_owned(),
        StubType::GROUP_CHANGE_DESCRIPTION => "Descrição do grupo alterada".to_owned(),
        StubType::GROUP_PARTICIPANT_ADD => format!("{} entrou no grupo", who()),
        StubType::GROUP_PARTICIPANT_INVITE => format!("{} entrou pelo link de convite", who()),
        StubType::GROUP_PARTICIPANT_REMOVE => format!("{} foi removido do grupo", who()),
        StubType::GROUP_PARTICIPANT_LEAVE => format!("{} saiu do grupo", who()),
        StubType::GROUP_PARTICIPANT_CHANGE_NUMBER => format!("{} mudou de número", who()),
        StubType::CALL_MISSED_VOICE | StubType::CALL_MISSED_GROUP_VOICE => {
            "Chamada de voz perdida".to_owned()
        }
        StubType::CALL_MISSED_VIDEO | StubType::CALL_MISSED_GROUP_VIDEO => {
            "Chamada de vídeo perdida".to_owned()
        }
        StubType::CHANGE_EPHEMERAL_SETTING => "Mensagens temporárias alteradas".to_owned(),
        StubType::CIPHERTEXT => {
            return Some(MessageContent::Unsupported(
                "Aguardando mensagem".to_owned(),
            ));
        }
        _ => return None,
    };
    Some(MessageContent::System(text))
}

/// Converte o fim do silêncio do protocolo (`-1` ou valores negativos =
/// para sempre, `0` = não silenciado) no formato do `Chat`.
pub(crate) fn mute_until(end: i64) -> Option<i64> {
    match end {
        0 => None,
        e if e < 0 => Some(i64::MAX),
        // Alguns caminhos mandam milissegundos.
        e if e > 100_000_000_000 => Some(e / 1000),
        e => Some(e),
    }
}

/// Timestamp do app state em segundos; alguns caminhos mandam milissegundos.
pub(crate) fn seconds_from_ts(ts: i64) -> i64 {
    if ts > 100_000_000_000 { ts / 1000 } else { ts }
}

fn mime_or(mime: Option<&str>, default: &str) -> String {
    non_empty(mime).unwrap_or_else(|| default.to_owned())
}

fn non_empty(s: Option<&str>) -> Option<String> {
    s.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mention_rewrite_keeps_longer_numbers() {
        assert_eq!(
            replace_mention("oi @123 e @1234", "123", "55"),
            "oi @55 e @1234"
        );
        assert_eq!(replace_mention("@123", "123", "55"), "@55");
        assert_eq!(replace_mention("sem menção", "123", "55"), "sem menção");
    }

    fn text(s: &str) -> wa::Message {
        wa::Message {
            conversation: Some(s.to_owned()),
            ..Default::default()
        }
    }

    fn future_proof(inner: wa::Message) -> MessageField<wa::message::FutureProofMessage> {
        MessageField::some(wa::message::FutureProofMessage {
            message: MessageField::some(inner),
        })
    }

    fn content(msg: &wa::Message) -> MessageContent {
        match convert_message(msg) {
            Converted::Content { content, .. } => content,
            other => panic!("esperava conteúdo, veio {other:?}"),
        }
    }

    fn media(msg: &wa::Message) -> Media {
        match content(msg) {
            MessageContent::Media(m) => m,
            other => panic!("esperava mídia, veio {other:?}"),
        }
    }

    #[test]
    fn plain_and_extended_text() {
        assert_eq!(content(&text("oi")), MessageContent::Text("oi".into()));
        let ext = wa::Message {
            extended_text_message: MessageField::some(wa::message::ExtendedTextMessage {
                text: Some("link https://x".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(content(&ext), MessageContent::Text("link https://x".into()));
    }

    /// Foto ligada a outra por `messageAssociation`, dentro de `associatedChildMessage`.
    fn associated(kind: wa::message_association::AssociationType, video: bool) -> wa::Message {
        let mut inner = wa::Message {
            message_context_info: MessageField::some(wa::MessageContextInfo {
                message_association: MessageField::some(wa::MessageAssociation {
                    association_type: Some(kind),
                    parent_message_key: MessageField::some(wa::MessageKey {
                        id: Some("PAI".into()),
                        from_me: Some(true),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        if video {
            inner.video_message = MessageField::some(wa::message::VideoMessage {
                mimetype: Some("video/mp4".into()),
                ..Default::default()
            });
        } else {
            inner.image_message = MessageField::some(wa::message::ImageMessage {
                mimetype: Some("image/jpeg".into()),
                caption: Some("Treinado e já em casa".into()),
                width: Some(2252),
                height: Some(4000),
                ..Default::default()
            });
        }
        wa::Message {
            associated_child_message: future_proof(inner),
            ..Default::default()
        }
    }

    #[test]
    fn hd_copy_upgrades_the_parent_and_motion_video_is_dropped() {
        use wa::message_association::AssociationType as A;
        match convert_message(&associated(A::HD_IMAGE_DUAL_UPLOAD, false)) {
            Converted::HdUpgrade {
                parent,
                content: MessageContent::Media(m),
            } => {
                assert_eq!(parent.id, "PAI");
                assert_eq!(parent.from_me, Some(true));
                assert_eq!((m.width, m.height), (Some(2252), Some(4000)));
            }
            other => panic!("esperava HdUpgrade, veio {other:?}"),
        }
        assert_eq!(
            convert_message(&associated(A::MOTION_PHOTO, true)),
            Converted::Ignore
        );
        // Álbum não é envio duplo: cada foto continua sendo uma mensagem.
        assert!(matches!(
            convert_message(&associated(A::MEDIA_ALBUM, false)),
            Converted::Content { .. }
        ));
    }

    #[test]
    fn link_preview_is_read_with_its_large_image_reference() {
        let msg = wa::Message {
            extended_text_message: MessageField::some(wa::message::ExtendedTextMessage {
                text: Some("Kit 3 camisetas https://go.promozone.ai/x".into()),
                matched_text: Some("https://go.promozone.ai/x".into()),
                title: Some("3 CAMISAS TÉRMICAS".into()),
                description: Some("Toque para ver".into()),
                jpeg_thumbnail: Some(vec![0xFF, 0xD8]),
                thumbnail_direct_path: Some("/o1/v/t24/abc".into()),
                thumbnail_sha256: Some(vec![9; 32]),
                ..Default::default()
            }),
            ..Default::default()
        };
        let Converted::Content {
            content,
            link: Some(link),
            ..
        } = convert_message(&msg)
        else {
            panic!("esperava texto com prévia");
        };
        assert!(matches!(content, MessageContent::Text(t) if t.starts_with("Kit 3")));
        assert_eq!(link.url, "https://go.promozone.ai/x");
        assert_eq!(link.title.as_deref(), Some("3 CAMISAS TÉRMICAS"));
        assert_eq!(link.thumbnail.as_deref(), Some(&[0xFF, 0xD8][..]));
        assert!(link.is_large());
        // Canal: sem chave, o corpo baixado é o próprio JPEG (hash `thumbnail_sha256`).
        let r = link_image_ref(&link.hq).unwrap();
        assert_eq!(r.direct_path, "/o1/v/t24/abc");
        assert_eq!(r.body_sha256, vec![9; 32]);
        assert!(r.media_key.is_none());

        // Texto com link mas sem título nem imagem: sem cartão.
        let plain = wa::Message {
            extended_text_message: MessageField::some(wa::message::ExtendedTextMessage {
                text: Some("veja https://x.com".into()),
                matched_text: Some("https://x.com".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(matches!(
            convert_message(&plain),
            Converted::Content { link: None, .. }
        ));
    }

    #[test]
    fn sound_sticker_is_a_sticker_with_audio() {
        let msg = wa::Message {
            audio_sticker_message: future_proof(wa::Message {
                sticker_message: MessageField::some(wa::message::StickerMessage {
                    mimetype: Some("image/webp".into()),
                    is_animated: Some(true),
                    audio_message: MessageField::some(wa::message::AudioMessage {
                        mimetype: Some("audio/ogg; codecs=opus".into()),
                        seconds: Some(4),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let sticker = media(&msg);
        assert_eq!(sticker.kind, MediaKind::Sticker);
        assert!(crate::sticker_has_audio(&sticker));
        // Sem o som, continua figurinha comum.
        let plain = wa::Message {
            sticker_message: MessageField::some(wa::message::StickerMessage::default()),
            ..Default::default()
        };
        assert!(!crate::sticker_has_audio(&media(&plain)));
    }

    #[test]
    fn empty_message_is_ignored() {
        assert_eq!(convert_message(&wa::Message::default()), Converted::Ignore);
        assert_eq!(convert_message(&text("")), Converted::Ignore);
    }

    #[test]
    fn unwraps_nested_wrappers() {
        let inner = text("escondida");
        let msg = wa::Message {
            device_sent_message: MessageField::some(wa::message::DeviceSentMessage {
                destination_jid: Some("5511999999999@s.whatsapp.net".into()),
                message: MessageField::some(wa::Message {
                    ephemeral_message: future_proof(wa::Message {
                        view_once_message_v2: future_proof(inner),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(content(&msg), MessageContent::Text("escondida".into()));
    }

    #[test]
    fn image_with_caption_and_quote() {
        let msg = wa::Message {
            image_message: MessageField::some(wa::message::ImageMessage {
                mimetype: Some("image/png".into()),
                caption: Some("legenda".into()),
                file_length: Some(42),
                width: Some(10),
                height: Some(20),
                jpeg_thumbnail: Some(vec![0xFF, 0xD8]),
                media_key: Some(vec![7; 32]),
                direct_path: Some("/v/abc".into()),
                context_info: MessageField::some(wa::ContextInfo {
                    stanza_id: Some("QUOTED1".into()),
                    participant: Some("5511888888888@s.whatsapp.net".into()),
                    quoted_message: MessageField::some(text("original\nsegunda linha")),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let Converted::Content {
            content, quoted, ..
        } = convert_message(&msg)
        else {
            panic!("esperava conteúdo");
        };
        let MessageContent::Media(m) = content else {
            panic!("esperava mídia");
        };
        assert_eq!(m.kind, MediaKind::Image);
        assert_eq!(m.mime, "image/png");
        assert_eq!(m.caption.as_deref(), Some("legenda"));
        assert_eq!(m.size, Some(42));
        assert_eq!((m.width, m.height), (Some(10), Some(20)));
        assert_eq!(m.thumbnail, Some(vec![0xFF, 0xD8]));
        assert_eq!(
            quoted,
            Some(Quoted {
                id: "QUOTED1".into(),
                sender: "5511888888888@s.whatsapp.net".into(),
                preview: "original".into(),
                chat: None,
            })
        );

        // O opaque volta ao submessage, sem o context_info.
        let MediaProto::Image(back) = decode_media_opaque(&m.opaque).expect("decodifica") else {
            panic!("tag errada");
        };
        assert_eq!(m.opaque[0], 1);
        assert_eq!(back.media_key, Some(vec![7; 32]));
        assert_eq!(back.direct_path.as_deref(), Some("/v/abc"));
        assert!(back.context_info.is_unset());
    }

    #[test]
    fn video_gif_and_ptv() {
        let video = |gif: bool| wa::Message {
            video_message: MessageField::some(wa::message::VideoMessage {
                gif_playback: Some(gif),
                seconds: Some(5),
                ..Default::default()
            }),
            ..Default::default()
        };
        let v = media(&video(false));
        assert_eq!(v.kind, MediaKind::Video);
        assert_eq!(v.mime, "video/mp4");
        assert_eq!(v.duration_secs, Some(5));
        assert_eq!(media(&video(true)).kind, MediaKind::Gif);

        let ptv = wa::Message {
            ptv_message: MessageField::some(wa::message::VideoMessage::default()),
            ..Default::default()
        };
        assert_eq!(media(&ptv).kind, MediaKind::Video);
        assert_eq!(media(&ptv).opaque[0], 2);
    }

    #[test]
    fn audio_and_voice() {
        let audio = |ptt: bool| wa::Message {
            audio_message: MessageField::some(wa::message::AudioMessage {
                ptt: Some(ptt),
                seconds: Some(12),
                mimetype: Some("audio/mpeg".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let a = media(&audio(false));
        assert_eq!(a.kind, MediaKind::Audio);
        assert_eq!(a.mime, "audio/mpeg");
        assert_eq!(a.duration_secs, Some(12));
        assert_eq!(media(&audio(true)).kind, MediaKind::Voice);
        assert_eq!(a.opaque[0], 3);
    }

    #[test]
    fn document_inside_caption_wrapper() {
        let doc = wa::Message {
            document_message: MessageField::some(wa::message::DocumentMessage {
                file_name: Some("relatorio.pdf".into()),
                mimetype: Some("application/pdf".into()),
                caption: Some("segue".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let msg = wa::Message {
            document_with_caption_message: future_proof(doc),
            ..Default::default()
        };
        let m = media(&msg);
        assert_eq!(m.kind, MediaKind::Document);
        assert_eq!(m.file_name.as_deref(), Some("relatorio.pdf"));
        assert_eq!(m.caption.as_deref(), Some("segue"));
        assert_eq!(m.opaque[0], 4);
    }

    #[test]
    fn sticker_defaults_to_webp() {
        let msg = wa::Message {
            sticker_message: MessageField::some(wa::message::StickerMessage {
                png_thumbnail: Some(vec![1]),
                ..Default::default()
            }),
            ..Default::default()
        };
        let m = media(&msg);
        assert_eq!(m.kind, MediaKind::Sticker);
        assert_eq!(m.mime, "image/webp");
        assert_eq!(m.thumbnail, Some(vec![1]));
        assert_eq!(m.opaque[0], 5);
    }

    #[test]
    fn location_and_contacts() {
        let loc = wa::Message {
            location_message: MessageField::some(wa::message::LocationMessage {
                degrees_latitude: Some(-23.5),
                degrees_longitude: Some(-46.6),
                name: Some("Paulista".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            content(&loc),
            MessageContent::Location {
                latitude: -23.5,
                longitude: -46.6,
                name: Some("Paulista".into()),
            }
        );

        let card = wa::Message {
            contact_message: MessageField::some(wa::message::ContactMessage {
                display_name: Some("Fulano".into()),
                vcard: Some("BEGIN:VCARD".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            content(&card),
            MessageContent::ContactCard {
                display_name: "Fulano".into(),
                vcard: "BEGIN:VCARD".into(),
            }
        );

        let array = wa::Message {
            contacts_array_message: MessageField::some(wa::message::ContactsArrayMessage {
                contacts: vec![
                    wa::message::ContactMessage {
                        vcard: Some("A".into()),
                        ..Default::default()
                    },
                    wa::message::ContactMessage {
                        vcard: Some("B".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            content(&array),
            MessageContent::ContactCard {
                display_name: "2 contatos".into(),
                vcard: "A\nB".into(),
            }
        );
    }

    fn key(id: &str, from_me: bool, participant: Option<&str>) -> MessageField<wa::MessageKey> {
        MessageField::some(wa::MessageKey {
            id: Some(id.into()),
            from_me: Some(from_me),
            participant: participant.map(str::to_owned),
            ..Default::default()
        })
    }

    #[test]
    fn revoke_edit_and_reaction() {
        let revoke = wa::Message {
            protocol_message: MessageField::some(wa::message::ProtocolMessage {
                key: key("ABC", true, None),
                r#type: Some(ProtocolType::REVOKE),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            convert_message(&revoke),
            Converted::Revoke(TargetKey {
                id: "ABC".into(),
                from_me: Some(true),
                participant: None,
            })
        );

        // Edição moderna: envelope editedMessage com protocolMessage dentro.
        let edit = wa::Message {
            edited_message: future_proof(wa::Message {
                protocol_message: MessageField::some(wa::message::ProtocolMessage {
                    key: key("ABC", true, None),
                    r#type: Some(ProtocolType::MESSAGE_EDIT),
                    edited_message: MessageField::some(text("corrigido")),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            convert_message(&edit),
            Converted::Edit {
                target: TargetKey {
                    id: "ABC".into(),
                    from_me: Some(true),
                    participant: None,
                },
                content: MessageContent::Text("corrigido".into()),
                mentions: Vec::new(),
            }
        );

        let react = |emoji: &str| wa::Message {
            reaction_message: MessageField::some(wa::message::ReactionMessage {
                key: key("XYZ", false, Some("5511777777777:3@s.whatsapp.net")),
                text: Some(emoji.into()),
                sender_timestamp_ms: Some(1_700_000_000_000),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            convert_message(&react("👍")),
            Converted::Reaction {
                target: TargetKey {
                    id: "XYZ".into(),
                    from_me: Some(false),
                    participant: Some("5511777777777:3@s.whatsapp.net".into()),
                },
                emoji: Some("👍".into()),
                ts_ms: Some(1_700_000_000_000),
            }
        );
        let Converted::Reaction { emoji, .. } = convert_message(&react("")) else {
            panic!("esperava reação");
        };
        assert_eq!(emoji, None);
    }

    #[test]
    fn pin_and_unpin_carry_the_target_and_duration() {
        let pin = |kind: PinType, duration: Option<u32>| wa::Message {
            pin_in_chat_message: MessageField::some(wa::message::PinInChatMessage {
                key: key("XYZ", false, Some("5511777777777@s.whatsapp.net")),
                r#type: Some(kind),
                sender_timestamp_ms: Some(1_700_000_000_000),
                ..Default::default()
            }),
            message_context_info: match duration {
                Some(secs) => MessageField::some(wa::MessageContextInfo {
                    message_add_on_duration_in_secs: Some(secs),
                    ..Default::default()
                }),
                None => MessageField::none(),
            },
            ..Default::default()
        };
        let Converted::Pin {
            target,
            pinned,
            duration_secs,
            ..
        } = convert_message(&pin(PinType::PIN_FOR_ALL, Some(86_400)))
        else {
            panic!("esperava fixação");
        };
        assert_eq!(target.id, "XYZ");
        assert!(pinned);
        assert_eq!(duration_secs, Some(86_400));
        let Converted::Pin { pinned, .. } = convert_message(&pin(PinType::UNPIN_FOR_ALL, None))
        else {
            panic!("esperava desafixação");
        };
        assert!(!pinned);
        // Sem prazo no protobuf: 7 dias, o padrão do WhatsApp.
        assert_eq!(pin_until(100, None), 100 + 7 * 86_400);
    }

    #[test]
    fn service_protocol_messages_are_ignored() {
        let msg = wa::Message {
            protocol_message: MessageField::some(wa::message::ProtocolMessage {
                r#type: Some(ProtocolType::HISTORY_SYNC_NOTIFICATION),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(convert_message(&msg), Converted::Ignore);
    }

    #[test]
    fn target_from_me_perspective() {
        // Eu reagi à minha própria mensagem.
        assert!(target_from_me(true, Some(true), false, false));
        // Eu reagi à mensagem do outro.
        assert!(!target_from_me(true, Some(false), false, false));
        // O outro reagiu à mensagem dele.
        assert!(!target_from_me(false, Some(true), false, false));
        // O outro reagiu à minha mensagem numa conversa direta.
        assert!(target_from_me(false, Some(false), false, false));
        // Em grupo depende de quem é o participante.
        assert!(target_from_me(false, Some(false), true, true));
        assert!(!target_from_me(false, Some(false), false, true));
    }

    #[test]
    fn statuses() {
        assert_eq!(
            status_from_history(Some(WmiStatus::READ)),
            MessageStatus::Read
        );
        assert_eq!(status_from_history(None), MessageStatus::Sent);
        assert_eq!(
            receipt_status(&ReceiptType::Delivered),
            Some(MessageStatus::Delivered)
        );
        assert_eq!(
            receipt_status(&ReceiptType::Played),
            Some(MessageStatus::Played)
        );
        assert_eq!(receipt_status(&ReceiptType::Retry), None);
    }

    #[test]
    fn stubs() {
        let name = |jid: &str| format!("+{}", ferrozap_core::jid_user(jid));
        assert_eq!(
            stub_content(StubType::REVOKE, &[], &name),
            Some(MessageContent::Revoked)
        );
        assert_eq!(
            stub_content(
                StubType::GROUP_PARTICIPANT_ADD,
                &["5511999999999@s.whatsapp.net".into()],
                &name
            ),
            Some(MessageContent::System(
                "+5511999999999 entrou no grupo".into()
            ))
        );
        assert_eq!(stub_content(StubType::E2E_ENCRYPTED, &[], &name), None);
    }

    #[test]
    fn mute_values() {
        assert_eq!(mute_until(0), None);
        assert_eq!(mute_until(-1), Some(i64::MAX));
        assert_eq!(mute_until(1_700_000_000), Some(1_700_000_000));
        assert_eq!(mute_until(1_700_000_000_000), Some(1_700_000_000));
        assert_eq!(seconds_from_ts(1_700_000_000), 1_700_000_000);
        assert_eq!(seconds_from_ts(1_700_000_000_123), 1_700_000_000);
    }

    #[test]
    fn ephemeral_setting_message() {
        let msg = |exp: Option<u32>| wa::Message {
            ephemeral_message: future_proof(wa::Message {
                protocol_message: MessageField::some(wa::message::ProtocolMessage {
                    r#type: Some(ProtocolType::EPHEMERAL_SETTING),
                    ephemeral_expiration: exp,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            convert_message(&msg(Some(604_800))),
            Converted::Ephemeral(604_800)
        );
        assert_eq!(convert_message(&msg(None)), Converted::Ephemeral(0));
        assert_eq!(
            ephemeral_notice(604_800),
            "Mensagens temporárias ativadas: 7 dias"
        );
        assert_eq!(
            ephemeral_notice(86_400),
            "Mensagens temporárias ativadas: 24 horas"
        );
        assert_eq!(ephemeral_notice(0), "Mensagens temporárias desativadas");
    }

    #[test]
    fn waveform_extraction() {
        assert_eq!(waveform_from_proto(None), None);
        assert_eq!(waveform_from_proto(Some(&[])), None);
        let exact: Vec<u8> = (0..64).collect();
        let wf = waveform_from_proto(Some(&exact)).unwrap();
        assert_eq!(wf.to_vec(), exact);
        // Tamanho diferente é reamostrado; valores acima de 100 são cortados.
        let wf = waveform_from_proto(Some(&[10, 200])).unwrap();
        assert_eq!(wf[0], 10);
        assert_eq!(wf[63], 100);
    }

    #[test]
    fn opaque_rejects_garbage() {
        assert!(decode_media_opaque(&[]).is_err());
        assert!(decode_media_opaque(&[9, 1, 2]).is_err());
    }
}
