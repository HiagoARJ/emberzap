//! Painel de figurinhas/GIFs: reenvio sem novo upload e favoritas no app state.

use anyhow::{Context as _, Result, bail};
use emberzap_core::{Media, MediaCommand, MediaKind, Message, MessageContent, MessageKey, Reply};
use whatsapp_rust::buffa::MessageField;
use whatsapp_rust::schemas;
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::convert::{decode_media_opaque, encode_media_opaque};
use crate::ctx::Ctx;
use crate::media::{self, MediaProto, UploadedBlob};
use crate::outbound;

/// Blob no CDN mais velho que isto é reenviado com upload novo: o WhatsApp apaga os
/// arquivos depois de algumas semanas e quem recebe não conseguiria baixar.
const BLOB_MAX_AGE_SECS: i64 = 7 * 24 * 60 * 60;

/// Dados da figurinha/GIF guardados no `opaque` que a interface usa no painel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PickerInfo {
    /// SHA-256 do arquivo (o mesmo para a mesma figurinha enviada por qualquer pessoa).
    pub file_sha256: Option<Vec<u8>>,
    pub emojis: Vec<String>,
    pub label: Option<String>,
}

pub fn picker_info(media: &Media) -> PickerInfo {
    match decode_media_opaque(&media.opaque) {
        Ok(MediaProto::Sticker(m)) => PickerInfo {
            file_sha256: m.file_sha256.filter(|h| !h.is_empty()),
            emojis: split_emojis(m.emojis.as_deref().unwrap_or_default()),
            label: m.accessibility_label.filter(|l| !l.trim().is_empty()),
        },
        Ok(MediaProto::Video(m)) => PickerInfo {
            file_sha256: m.file_sha256.filter(|h| !h.is_empty()),
            ..PickerInfo::default()
        },
        _ => PickerInfo::default(),
    }
}

/// O campo vem como texto ("😂,🤣" ou "😂 🤣"); sem separador fica um item só.
fn split_emojis(raw: &str) -> Vec<String> {
    raw.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|e| !e.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(crate) async fn handle(ctx: &Ctx, command: MediaCommand) {
    match command {
        MediaCommand::FetchThumbnails { keys } => crate::thumbnails::request(ctx, keys),
        MediaCommand::FetchLinkImages { keys } => crate::thumbnails::request_links(ctx, keys),
        MediaCommand::SendExisting {
            chat,
            source,
            quoted,
            reply,
        } => answer(&reply, send_existing(ctx, chat, source, quoted).await),
        MediaCommand::SetStickerFavorite {
            source,
            favorite,
            reply,
        } => answer(&reply, set_favorite(ctx, &source, favorite).await),
        MediaCommand::FetchStickerAudio { key, reply } => {
            let result = sticker_audio(ctx, &key).await;
            if let Err(e) = &result {
                log::warn!("som da figurinha: {e:#}");
            }
            reply.send(result.map_err(|e| format!("{e:#}")));
        }
    }
}

/// Áudio da figurinha com som, baixado uma vez para `media/stkaudio-<id>.ogg`.
async fn sticker_audio(ctx: &Ctx, key: &MessageKey) -> Result<std::path::PathBuf> {
    let path = ctx
        .media_dir
        .join(format!("stkaudio-{}.ogg", outbound::safe_file_id(&key.id)));
    let probe = path.clone();
    if outbound::blocking(move || Ok(probe.is_file())).await? {
        return Ok(path);
    }
    let message = load(ctx, key).await?;
    let MessageContent::Media(media) = message.content else {
        bail!("a mensagem não é uma figurinha");
    };
    let MediaProto::Sticker(sticker) = decode_media_opaque(&media.opaque)? else {
        bail!("a mensagem não é uma figurinha");
    };
    let audio = sticker
        .audio_message
        .as_option()
        .context("esta figurinha não tem som")?;
    let bytes = ctx
        .client
        .download(audio)
        .await
        .context("o som da figurinha não baixou")?;
    let target = path.clone();
    outbound::blocking(move || {
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&target, &bytes)
            .with_context(|| format!("não foi possível gravar {}", target.display()))
    })
    .await?;
    Ok(path)
}

fn answer(reply: &Reply<()>, result: Result<()>) {
    if let Err(e) = &result {
        log::warn!("painel de figurinhas: {e:#}");
    }
    reply.send(result.map_err(|e| format!("{e:#}")));
}

async fn load(ctx: &Ctx, key: &MessageKey) -> Result<Message> {
    let lookup = key.clone();
    outbound::with_store(ctx, move |s| s.get_message(&lookup))
        .await?
        .context("a figurinha não está mais no histórico deste computador")
}

fn picker_media(message: Message) -> Result<Media> {
    match message.content {
        MessageContent::Media(media)
            if matches!(media.kind, MediaKind::Sticker | MediaKind::Gif) =>
        {
            Ok(media)
        }
        _ => bail!("essa mensagem não é figurinha nem GIF"),
    }
}

async fn send_existing(
    ctx: &Ctx,
    chat: String,
    source: MessageKey,
    quoted: Option<MessageKey>,
) -> Result<()> {
    let to = outbound::parse_jid(&chat)?;
    let me = outbound::own_jid(ctx)?;
    let mut media = picker_media(load(ctx, &source).await?)?;
    let mut proto =
        decode_media_opaque(&media.opaque).context("os dados da figurinha não vieram com ela")?;
    strip_caption(&mut proto);

    if is_stale(&proto, outbound::now_secs()) {
        let path = local_file(ctx, &source, &media).await?;
        media.local_path = Some(path.clone());
        let bytes = outbound::blocking(move || {
            std::fs::read(&path).with_context(|| format!("não foi possível ler {}", path.display()))
        })
        .await?;
        let upload = ctx
            .client
            .upload(
                bytes,
                media::upload_media_type(media.kind),
                UploadOptions::default(),
            )
            .await
            .context("falha no upload")?;
        refresh_blob(&mut proto, UploadedBlob::from(upload));
        // O som também expira no CDN: sobe de novo a partir da cópia local (ou baixa antes,
        // se ainda der). Sem conseguir, a figurinha vai muda em vez de falhar.
        if let MediaProto::Sticker(sticker) = &mut proto
            && sticker.audio_message.is_set()
        {
            let fresh = match sticker_audio(ctx, &source).await {
                Ok(sound) => outbound::upload_sticker_sound(ctx, &source, &sound).await,
                Err(e) => Err(e),
            };
            match fresh {
                Ok(audio) => sticker.audio_message = MessageField::some(audio),
                Err(e) => {
                    log::warn!("figurinha reenviada sem o som: {e:#}");
                    sticker.audio_message = MessageField::default();
                }
            }
        }
    }

    let quote = match quoted {
        Some(key) => match load(ctx, &key).await {
            Ok(original) => Some(outbound::quote_parts(&original, &chat)),
            Err(e) => {
                log::warn!("citação ignorada: {e:#}");
                None
            }
        },
        None => None,
    };
    let key = MessageKey {
        chat,
        id: ctx.client.generate_message_id(),
        from_me: true,
    };
    media.caption = None;
    media.opaque = encode_media_opaque(&proto);
    let mut pending = outbound::outgoing_message(key.clone(), me, MessageContent::Media(media));
    pending.quoted = quote.as_ref().map(|(_, q)| q.clone());
    outbound::store_pending(ctx, pending).await?;
    let message = media::proto_message(proto, quote.map(|(context, _)| context));
    outbound::deliver(ctx, to, message, &key).await
}

/// Arquivo local da figurinha, baixando se preciso.
async fn local_file(ctx: &Ctx, key: &MessageKey, media: &Media) -> Result<std::path::PathBuf> {
    if let Some(path) = media.local_path.clone() {
        let probe = path.clone();
        if outbound::blocking(move || Ok(probe.is_file())).await? {
            return Ok(path);
        }
    }
    outbound::download_media(ctx, key.clone())
        .await
        .context("a figurinha expirou no WhatsApp e não está neste computador")?;
    let MessageContent::Media(fresh) = load(ctx, key).await?.content else {
        bail!("essa mensagem não é figurinha nem GIF");
    };
    fresh
        .local_path
        .context("a figurinha baixada não foi gravada")
}

fn strip_caption(proto: &mut MediaProto) {
    if let MediaProto::Video(m) = proto {
        m.caption = None;
    }
}

/// Sem data ou mais velho que [`BLOB_MAX_AGE_SECS`].
fn is_stale(proto: &MediaProto, now: i64) -> bool {
    let timestamp = match proto {
        MediaProto::Sticker(m) => m.media_key_timestamp,
        MediaProto::Video(m) => m.media_key_timestamp,
        MediaProto::Image(m) => m.media_key_timestamp,
        MediaProto::Audio(m) => m.media_key_timestamp,
        MediaProto::Document(m) => m.media_key_timestamp,
    };
    timestamp.is_none_or(|ts| now.saturating_sub(ts) > BLOB_MAX_AGE_SECS)
}

/// Troca os campos de CDN/criptografia pelos do upload novo, mantendo o resto (tamanho da
/// imagem, animação, emojis). A miniatura no CDN era cifrada com a chave antiga: sai.
fn refresh_blob(proto: &mut MediaProto, blob: UploadedBlob) {
    match proto {
        MediaProto::Sticker(m) => {
            m.url = Some(blob.url);
            m.direct_path = Some(blob.direct_path);
            m.media_key = Some(blob.media_key);
            m.file_sha256 = Some(blob.file_sha256);
            m.file_enc_sha256 = Some(blob.file_enc_sha256);
            m.file_length = Some(blob.file_length);
            m.media_key_timestamp = Some(blob.media_key_timestamp);
        }
        MediaProto::Video(m) => {
            m.url = Some(blob.url);
            m.direct_path = Some(blob.direct_path);
            m.media_key = Some(blob.media_key);
            m.file_sha256 = Some(blob.file_sha256);
            m.file_enc_sha256 = Some(blob.file_enc_sha256);
            m.file_length = Some(blob.file_length);
            m.media_key_timestamp = Some(blob.media_key_timestamp);
            m.streaming_sidecar = blob.streaming_sidecar;
            m.thumbnail_direct_path = None;
            m.thumbnail_sha256 = None;
            m.thumbnail_enc_sha256 = None;
        }
        // O painel só reenvia figurinhas e GIFs.
        MediaProto::Image(_) | MediaProto::Audio(_) | MediaProto::Document(_) => {}
    }
}

async fn set_favorite(ctx: &Ctx, source: &MessageKey, favorite: bool) -> Result<()> {
    let media = picker_media(load(ctx, source).await?)?;
    let MediaProto::Sticker(sticker) = decode_media_opaque(&media.opaque)? else {
        bail!("só figurinhas podem ser favoritas");
    };
    let hash = sticker
        .file_sha256
        .as_deref()
        .filter(|h| !h.is_empty())
        .context("a figurinha veio sem o hash do arquivo")?;
    let value = favorite_action(&sticker, favorite, outbound::now_secs() * 1000);
    ctx.client
        .send_app_state_action(&schemas::FAVORITE_STICKER, &[&base64(hash)], &value)
        .await
        .context("o WhatsApp não aceitou a favorita")?;
    Ok(())
}

/// O mesmo `StickerAction` que o WhatsApp Web grava (índice: hash do arquivo em base64).
fn favorite_action(
    sticker: &wa::message::StickerMessage,
    favorite: bool,
    now_ms: i64,
) -> wa::SyncActionValue {
    wa::SyncActionValue {
        sticker_action: MessageField::some(wa::sync_action_value::StickerAction {
            url: sticker.url.clone(),
            file_enc_sha256: sticker.file_enc_sha256.clone(),
            media_key: sticker.media_key.clone(),
            mimetype: sticker.mimetype.clone(),
            height: sticker.height,
            width: sticker.width,
            direct_path: sticker.direct_path.clone(),
            file_length: sticker.file_length,
            is_favorite: Some(favorite),
            is_lottie: sticker.is_lottie,
            is_avatar_sticker: sticker.is_avatar,
            ..Default::default()
        }),
        timestamp: Some(now_ms),
        ..Default::default()
    }
}

/// Base64 padrão com `=`: sem dependência só para isto.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn blob() -> UploadedBlob {
        UploadedBlob {
            url: "https://mmg/novo".into(),
            direct_path: "/v/novo".into(),
            media_key: vec![4; 32],
            file_sha256: vec![5; 32],
            file_enc_sha256: vec![6; 32],
            file_length: 99,
            media_key_timestamp: 1_000,
            streaming_sidecar: None,
        }
    }

    #[test]
    fn base64_matches_rfc4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xFB, 0xFF]), "+/8=");
    }

    #[test]
    fn picker_info_reads_hash_and_emojis() {
        let sticker = MediaProto::Sticker(wa::message::StickerMessage {
            file_sha256: Some(vec![1; 32]),
            emojis: Some("😂,🤣 ❤️".into()),
            accessibility_label: Some("rindo".into()),
            ..Default::default()
        });
        let media = crate::convert::media_from_proto(&sticker);
        let info = picker_info(&media);
        assert_eq!(info.file_sha256, Some(vec![1; 32]));
        assert_eq!(info.emojis, ["😂", "🤣", "❤️"]);
        assert_eq!(info.label.as_deref(), Some("rindo"));
        let mut broken = media;
        broken.opaque.clear();
        assert_eq!(picker_info(&broken), PickerInfo::default());
    }

    #[test]
    fn stale_blobs_are_refreshed_without_old_thumbnail() {
        let mut gif = MediaProto::Video(wa::message::VideoMessage {
            gif_playback: Some(true),
            caption: Some("legenda antiga".into()),
            media_key_timestamp: Some(1_000),
            thumbnail_direct_path: Some("/v/thumb".into()),
            width: Some(320),
            ..Default::default()
        });
        assert!(!is_stale(&gif, 1_000 + BLOB_MAX_AGE_SECS));
        assert!(is_stale(&gif, 1_001 + BLOB_MAX_AGE_SECS));
        assert!(is_stale(&MediaProto::Sticker(Default::default()), 0));
        strip_caption(&mut gif);
        refresh_blob(&mut gif, blob());
        let MediaProto::Video(v) = gif else {
            unreachable!()
        };
        assert_eq!(v.caption, None);
        assert_eq!(v.direct_path.as_deref(), Some("/v/novo"));
        assert_eq!(v.media_key, Some(vec![4; 32]));
        assert_eq!(v.thumbnail_direct_path, None);
        assert_eq!(v.width, Some(320));
        assert_eq!(v.gif_playback, Some(true));
    }

    #[test]
    fn favorite_action_carries_the_sticker_blob() {
        let sticker = wa::message::StickerMessage {
            direct_path: Some("/v/s".into()),
            media_key: Some(vec![1; 32]),
            file_length: Some(12),
            is_lottie: Some(false),
            ..Default::default()
        };
        let value = favorite_action(&sticker, true, 5_000);
        let action = value.sticker_action.as_option().unwrap();
        assert_eq!(action.direct_path.as_deref(), Some("/v/s"));
        assert_eq!(action.is_favorite, Some(true));
        assert_eq!(action.file_length, Some(12));
        assert_eq!(value.timestamp, Some(5_000));
    }
}
