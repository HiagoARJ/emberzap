//! Funções puras de mídia usadas no envio e no download: mime, nomes de arquivo,
//! miniaturas, metadados de áudio/vídeo e montagem dos submessages protobuf.

use std::io::Cursor;
use std::path::Path;

use anyhow::{Context, Result};
use emberzap_core::MediaKind;
use image::{DynamicImage, ImageFormat, ImageReader};
use whatsapp_rust::buffa::MessageField;
use whatsapp_rust::download::{Downloadable, MediaType};
use whatsapp_rust::upload::UploadResponse;
use whatsapp_rust::waproto::whatsapp as wa;

/// Lado maior da miniatura embutida na mensagem. Ela viaja dentro do payload
/// criptografado, então precisa ser pequena.
const THUMBNAIL_MAX_SIDE: u32 = 100;
const THUMBNAIL_JPEG_QUALITY: u8 = 60;
/// Figurinhas do WhatsApp são quadrados de 512 px.
const STICKER_SIDE: u32 = 512;
const MAX_FILE_STEM_CHARS: usize = 120;

const MIME_TABLE: &[(&str, &str)] = &[
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("jfif", "image/jpeg"),
    ("png", "image/png"),
    ("webp", "image/webp"),
    ("gif", "image/gif"),
    ("bmp", "image/bmp"),
    ("heic", "image/heic"),
    ("mp4", "video/mp4"),
    ("m4v", "video/mp4"),
    ("3gp", "video/3gpp"),
    ("mov", "video/quicktime"),
    ("mkv", "video/x-matroska"),
    ("webm", "video/webm"),
    ("avi", "video/x-msvideo"),
    ("ogg", "audio/ogg"),
    ("opus", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("aac", "audio/aac"),
    ("amr", "audio/amr"),
    ("wav", "audio/wav"),
    ("flac", "audio/flac"),
    ("pdf", "application/pdf"),
    ("zip", "application/zip"),
    ("rar", "application/vnd.rar"),
    ("7z", "application/x-7z-compressed"),
    ("txt", "text/plain"),
    ("csv", "text/csv"),
    ("json", "application/json"),
    ("xml", "application/xml"),
    ("html", "text/html"),
    ("vcf", "text/vcard"),
    ("apk", "application/vnd.android.package-archive"),
    ("doc", "application/msword"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    ("xls", "application/vnd.ms-excel"),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    ("ppt", "application/vnd.ms-powerpoint"),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
    ("odt", "application/vnd.oasis.opendocument.text"),
    ("ods", "application/vnd.oasis.opendocument.spreadsheet"),
];

/// Mime pelo sufixo do arquivo; `application/octet-stream` se desconhecido.
pub(crate) fn mime_for_path(path: &Path) -> &'static str {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .and_then(|ext| {
            MIME_TABLE
                .iter()
                .find(|(known, _)| *known == ext)
                .map(|(_, mime)| *mime)
        })
        .unwrap_or("application/octet-stream")
}

/// Extensão (sem ponto) para um mime, ignorando parâmetros como `; codecs=opus`.
pub(crate) fn extension_for_mime(mime: &str) -> Option<&'static str> {
    let essence = mime
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    // Algumas extensões compartilham mime; a primeira da tabela é a canônica.
    let preferred = match essence.as_str() {
        "image/jpeg" => Some("jpg"),
        "audio/ogg" => Some("ogg"),
        "video/mp4" => Some("mp4"),
        _ => None,
    };
    preferred.or_else(|| {
        MIME_TABLE
            .iter()
            .find(|(_, known)| *known == essence)
            .map(|(ext, _)| *ext)
    })
}

/// Troca tudo que não for seguro num nome de arquivo do Windows/Unix por `_`.
pub(crate) fn sanitize_file_stem(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .take(MAX_FILE_STEM_CHARS)
        .collect();
    // Pontos nas pontas criam nomes ocultos ou inválidos no Windows.
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() {
        "media".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Nome estável do arquivo baixado: o id da mensagem mais a extensão pelo mime,
/// caindo para a extensão do nome original e por fim `bin`.
pub(crate) fn media_file_name(message_id: &str, mime: &str, original: Option<&str>) -> String {
    let ext = extension_for_mime(mime)
        .map(str::to_owned)
        .or_else(|| {
            original
                .and_then(|name| Path::new(name).extension())
                .and_then(|ext| ext.to_str())
                .map(|ext| sanitize_file_stem(&ext.to_ascii_lowercase()))
        })
        .unwrap_or_else(|| "bin".to_owned());
    format!("{}.{ext}", sanitize_file_stem(message_id))
}

/// O id da foto entra no nome para que uma foto nova tenha outro caminho: a
/// interface guarda a imagem decodificada pelo caminho e não releria o arquivo.
pub(crate) fn avatar_file_name(jid: &str, picture_id: &str) -> String {
    let id = picture_id.trim();
    if id.is_empty() {
        format!("{}.jpg", sanitize_file_stem(jid))
    } else {
        format!("{}-{}.jpg", sanitize_file_stem(jid), sanitize_file_stem(id))
    }
}

/// Tipo de mídia do protocolo usado na criptografia/upload de cada tipo.
pub(crate) fn upload_media_type(kind: MediaKind) -> MediaType {
    match kind {
        MediaKind::Image => MediaType::Image,
        MediaKind::Video | MediaKind::Gif => MediaType::Video,
        MediaKind::Audio | MediaKind::Voice => MediaType::Audio,
        MediaKind::Document => MediaType::Document,
        MediaKind::Sticker => MediaType::Sticker,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ImageInfo {
    pub width: u32,
    pub height: u32,
    pub thumbnail: Option<Vec<u8>>,
}

fn decode_image(bytes: &[u8]) -> Result<DynamicImage> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .context("formato de imagem não reconhecido")?
        .decode()
        .context("imagem inválida")
}

/// Miniatura JPEG com o lado maior em [`THUMBNAIL_MAX_SIDE`].
pub(crate) fn jpeg_thumbnail(image: &DynamicImage) -> Result<Vec<u8>> {
    let small = image.thumbnail(THUMBNAIL_MAX_SIDE, THUMBNAIL_MAX_SIDE);
    // JPEG não tem canal alfa.
    let rgb = DynamicImage::ImageRgb8(small.to_rgb8());
    let mut out = Vec::new();
    let encoder =
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, THUMBNAIL_JPEG_QUALITY);
    rgb.write_with_encoder(encoder)
        .context("falha ao gerar miniatura")?;
    Ok(out)
}

/// Dimensões e miniatura de uma imagem. Uma miniatura que falha não invalida o
/// envio; só a decodificação da imagem é obrigatória.
pub(crate) fn inspect_image(bytes: &[u8]) -> Result<ImageInfo> {
    let image = decode_image(bytes)?;
    let thumbnail = match jpeg_thumbnail(&image) {
        Ok(thumb) => Some(thumb),
        Err(err) => {
            log::debug!("miniatura indisponível: {err:#}");
            None
        }
    };
    Ok(ImageInfo {
        width: image.width(),
        height: image.height(),
        thumbnail,
    })
}

/// Figurinha pronta para envio: WebP com lado maior de até 512 px.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StickerData {
    pub webp: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// WebP animado: o cabeçalho estendido (`VP8X`) traz o bit de animação (0x02).
pub(crate) fn webp_is_animated(bytes: &[u8]) -> bool {
    bytes.len() > 20
        && &bytes[0..4] == b"RIFF"
        && &bytes[8..12] == b"WEBP"
        && &bytes[12..16] == b"VP8X"
        && bytes[20] & 0x02 != 0
}

/// WebP é repassado como está (preserva animação); outros formatos são
/// convertidos para WebP sem perdas e reduzidos para caber em 512x512.
pub(crate) fn prepare_sticker(bytes: Vec<u8>) -> Result<StickerData> {
    let format = image::guess_format(&bytes).context("formato de imagem não reconhecido")?;
    if format == ImageFormat::WebP {
        let (width, height) = ImageReader::with_format(Cursor::new(&bytes), ImageFormat::WebP)
            .into_dimensions()
            .context("WebP inválido")?;
        return Ok(StickerData {
            webp: bytes,
            width,
            height,
        });
    }
    let image = decode_image(&bytes)?;
    let image = if image.width() > STICKER_SIDE || image.height() > STICKER_SIDE {
        image.resize(
            STICKER_SIDE,
            STICKER_SIDE,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        image
    };
    let rgba = DynamicImage::ImageRgba8(image.to_rgba8());
    let mut out = Vec::new();
    rgba.write_with_encoder(image::codecs::webp::WebPEncoder::new_lossless(&mut out))
        .context("falha ao converter figurinha para WebP")?;
    Ok(StickerData {
        webp: out,
        width: rgba.width(),
        height: rgba.height(),
    })
}

/// Duração de um Ogg/Opus pela posição de granule da última página, descontado
/// o pre-skip do cabeçalho `OpusHead`. Opus sempre conta a 48 kHz.
pub(crate) fn ogg_opus_duration_secs(bytes: &[u8]) -> Option<u32> {
    const CAPTURE: &[u8] = b"OggS";
    let pre_skip = find(bytes, b"OpusHead")
        .and_then(|at| bytes.get(at + 10..at + 12))
        .map(|raw| u64::from(u16::from_le_bytes([raw[0], raw[1]])))?;
    let last_page = rfind(bytes, CAPTURE)?;
    let granule = bytes.get(last_page + 6..last_page + 14)?;
    let granule = u64::from_le_bytes(granule.try_into().ok()?);
    if granule == u64::MAX {
        return None;
    }
    let samples = granule.saturating_sub(pre_skip);
    u32::try_from(samples.div_ceil(48_000)).ok()
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct VideoInfo {
    pub duration_secs: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Lê duração (`mvhd`) e dimensões (primeiro `tkhd` com tamanho) de um MP4/MOV
/// sem decodificar nada; arquivos fora desse formato devolvem tudo `None`.
pub(crate) fn mp4_info(bytes: &[u8]) -> VideoInfo {
    let mut info = VideoInfo::default();
    if let Some(moov) = mp4_child(bytes, b"moov") {
        if let Some(mvhd) = mp4_child(moov, b"mvhd") {
            info.duration_secs = parse_mvhd(mvhd);
        }
        let mut rest = moov;
        while let Some((kind, body, next)) = mp4_box(rest) {
            if &kind == b"trak"
                && let Some(tkhd) = mp4_child(body, b"tkhd")
                && let Some((width, height)) = parse_tkhd(tkhd)
            {
                info.width = Some(width);
                info.height = Some(height);
                break;
            }
            rest = next;
        }
    }
    info
}

/// Um box MP4: (tipo, corpo, restante do buffer).
fn mp4_box(buf: &[u8]) -> Option<([u8; 4], &[u8], &[u8])> {
    let size32 = u32::from_be_bytes(buf.get(0..4)?.try_into().ok()?);
    let kind: [u8; 4] = buf.get(4..8)?.try_into().ok()?;
    let (header, size) = match size32 {
        0 => (8, buf.len() as u64),
        1 => (16, u64::from_be_bytes(buf.get(8..16)?.try_into().ok()?)),
        n => (8, u64::from(n)),
    };
    let size = usize::try_from(size).ok()?;
    if size < header || size > buf.len() {
        return None;
    }
    Some((kind, &buf[header..size], &buf[size..]))
}

fn mp4_child<'a>(mut buf: &'a [u8], wanted: &[u8; 4]) -> Option<&'a [u8]> {
    while let Some((kind, body, rest)) = mp4_box(buf) {
        if &kind == wanted {
            return Some(body);
        }
        buf = rest;
    }
    None
}

fn parse_mvhd(body: &[u8]) -> Option<u32> {
    let version = *body.first()?;
    let (timescale, duration) = if version == 1 {
        (
            u32::from_be_bytes(body.get(20..24)?.try_into().ok()?),
            u64::from_be_bytes(body.get(24..32)?.try_into().ok()?),
        )
    } else {
        (
            u32::from_be_bytes(body.get(12..16)?.try_into().ok()?),
            u64::from(u32::from_be_bytes(body.get(16..20)?.try_into().ok()?)),
        )
    };
    if timescale == 0 {
        return None;
    }
    u32::try_from(duration.div_ceil(u64::from(timescale))).ok()
}

fn parse_tkhd(body: &[u8]) -> Option<(u32, u32)> {
    let version = *body.first()?;
    // Largura e altura são os dois últimos campos, em ponto fixo 16.16.
    let offset = if version == 1 { 88 } else { 76 };
    let width = u32::from_be_bytes(body.get(offset..offset + 4)?.try_into().ok()?) >> 16;
    let height = u32::from_be_bytes(body.get(offset + 4..offset + 8)?.try_into().ok()?) >> 16;
    (width > 0 && height > 0).then_some((width, height))
}

/// Campos de CDN/criptografia de um upload concluído. Existe porque
/// `UploadResponse` é `#[non_exhaustive]` e não pode ser montado nos testes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UploadedBlob {
    pub url: String,
    pub direct_path: String,
    pub media_key: Vec<u8>,
    pub file_sha256: Vec<u8>,
    pub file_enc_sha256: Vec<u8>,
    pub file_length: u64,
    pub media_key_timestamp: i64,
    pub streaming_sidecar: Option<Vec<u8>>,
}

impl From<UploadResponse> for UploadedBlob {
    fn from(upload: UploadResponse) -> Self {
        Self {
            url: upload.url,
            direct_path: upload.direct_path,
            media_key: upload.media_key.to_vec(),
            file_sha256: upload.file_sha256.to_vec(),
            file_enc_sha256: upload.file_enc_sha256.to_vec(),
            file_length: upload.file_length,
            media_key_timestamp: upload.media_key_timestamp,
            streaming_sidecar: upload.streaming_sidecar,
        }
    }
}

/// Metadados locais de uma mídia a enviar (tudo menos o que vem do upload).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct OutgoingMedia {
    pub mime: String,
    pub caption: Option<String>,
    pub file_name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_secs: Option<u32>,
    pub thumbnail: Option<Vec<u8>>,
    /// Só para mensagem de voz: 64 amplitudes 0–100.
    pub waveform: Option<Vec<u8>>,
    /// Só para figurinha: WebP animado (o celular só anima com a marca no proto).
    pub animated: bool,
}

/// Submessage de mídia do protocolo, independente do envelope `wa::Message`.
/// É o conteúdo de `Media.opaque` (formato documentado em `convert.rs`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MediaProto {
    Image(wa::message::ImageMessage),
    Video(wa::message::VideoMessage),
    Audio(wa::message::AudioMessage),
    Document(wa::message::DocumentMessage),
    Sticker(wa::message::StickerMessage),
}

/// Monta o submessage certo para `kind` a partir do upload.
pub(crate) fn build_proto(kind: MediaKind, blob: UploadedBlob, meta: OutgoingMedia) -> MediaProto {
    let caption = meta.caption.filter(|c| !c.trim().is_empty());
    match kind {
        MediaKind::Image => MediaProto::Image(wa::message::ImageMessage {
            url: Some(blob.url),
            direct_path: Some(blob.direct_path),
            media_key: Some(blob.media_key),
            file_sha256: Some(blob.file_sha256),
            file_enc_sha256: Some(blob.file_enc_sha256),
            file_length: Some(blob.file_length),
            media_key_timestamp: Some(blob.media_key_timestamp),
            mimetype: Some(meta.mime),
            caption,
            width: meta.width,
            height: meta.height,
            jpeg_thumbnail: meta.thumbnail,
            ..Default::default()
        }),
        MediaKind::Video | MediaKind::Gif => MediaProto::Video(wa::message::VideoMessage {
            url: Some(blob.url),
            direct_path: Some(blob.direct_path),
            media_key: Some(blob.media_key),
            file_sha256: Some(blob.file_sha256),
            file_enc_sha256: Some(blob.file_enc_sha256),
            file_length: Some(blob.file_length),
            media_key_timestamp: Some(blob.media_key_timestamp),
            streaming_sidecar: blob.streaming_sidecar,
            mimetype: Some(meta.mime),
            caption,
            width: meta.width,
            height: meta.height,
            seconds: meta.duration_secs,
            gif_playback: (kind == MediaKind::Gif).then_some(true),
            jpeg_thumbnail: meta.thumbnail,
            ..Default::default()
        }),
        MediaKind::Audio | MediaKind::Voice => {
            let ptt = kind == MediaKind::Voice;
            // O WhatsApp só toca nota de voz declarada como Opus.
            let mime = if ptt && meta.mime == "audio/ogg" {
                "audio/ogg; codecs=opus".to_owned()
            } else {
                meta.mime
            };
            MediaProto::Audio(wa::message::AudioMessage {
                url: Some(blob.url),
                direct_path: Some(blob.direct_path),
                media_key: Some(blob.media_key),
                file_sha256: Some(blob.file_sha256),
                file_enc_sha256: Some(blob.file_enc_sha256),
                file_length: Some(blob.file_length),
                media_key_timestamp: Some(blob.media_key_timestamp),
                streaming_sidecar: blob.streaming_sidecar,
                mimetype: Some(mime),
                seconds: meta.duration_secs,
                ptt: Some(ptt),
                waveform: meta.waveform.filter(|_| ptt),
                ..Default::default()
            })
        }
        MediaKind::Document => MediaProto::Document(wa::message::DocumentMessage {
            url: Some(blob.url),
            direct_path: Some(blob.direct_path),
            media_key: Some(blob.media_key),
            file_sha256: Some(blob.file_sha256),
            file_enc_sha256: Some(blob.file_enc_sha256),
            file_length: Some(blob.file_length),
            media_key_timestamp: Some(blob.media_key_timestamp),
            mimetype: Some(meta.mime),
            title: meta.file_name.clone(),
            file_name: meta.file_name,
            caption,
            jpeg_thumbnail: meta.thumbnail,
            ..Default::default()
        }),
        MediaKind::Sticker => MediaProto::Sticker(wa::message::StickerMessage {
            url: Some(blob.url),
            direct_path: Some(blob.direct_path),
            media_key: Some(blob.media_key),
            file_sha256: Some(blob.file_sha256),
            file_enc_sha256: Some(blob.file_enc_sha256),
            file_length: Some(blob.file_length),
            media_key_timestamp: Some(blob.media_key_timestamp),
            mimetype: Some("image/webp".to_owned()),
            width: meta.width,
            height: meta.height,
            is_animated: meta.animated.then_some(true),
            ..Default::default()
        }),
    }
}

/// Envelope `wa::Message` pronto para envio, com `context` opcional
/// (citação). Documento com legenda vai no invólucro
/// `documentWithCaptionMessage`, como o WhatsApp Web faz.
pub(crate) fn proto_message(proto: MediaProto, context: Option<wa::ContextInfo>) -> wa::Message {
    let context = context.map(MessageField::some).unwrap_or_default();
    match proto {
        MediaProto::Image(mut m) => {
            m.context_info = context;
            wa::Message {
                image_message: MessageField::some(m),
                ..Default::default()
            }
        }
        MediaProto::Video(mut m) => {
            m.context_info = context;
            wa::Message {
                video_message: MessageField::some(m),
                ..Default::default()
            }
        }
        MediaProto::Audio(mut m) => {
            m.context_info = context;
            wa::Message {
                audio_message: MessageField::some(m),
                ..Default::default()
            }
        }
        MediaProto::Document(mut m) => {
            m.context_info = context;
            let has_caption = m.caption.as_deref().is_some_and(|c| !c.is_empty());
            let inner = wa::Message {
                document_message: MessageField::some(m),
                ..Default::default()
            };
            if has_caption {
                wa::Message {
                    document_with_caption_message: MessageField::some(
                        wa::message::FutureProofMessage {
                            message: MessageField::some(inner),
                        },
                    ),
                    ..Default::default()
                }
            } else {
                inner
            }
        }
        MediaProto::Sticker(mut m) => {
            m.context_info = context;
            let with_sound = m.audio_message.is_set();
            let inner = wa::Message {
                sticker_message: MessageField::some(m),
                ..Default::default()
            };
            // Figurinha com som vai no envelope `audioStickerMessage` (campo 134), como o
            // WhatsApp manda; sem ele os aparelhos tratam como figurinha muda.
            if with_sound {
                wa::Message {
                    audio_sticker_message: MessageField::some(wa::message::FutureProofMessage {
                        message: MessageField::some(inner),
                    }),
                    ..Default::default()
                }
            } else {
                inner
            }
        }
    }
}

/// Troca a legenda (edição); figurinha e áudio não têm legenda.
pub(crate) fn set_proto_caption(proto: &mut MediaProto, caption: &str) -> bool {
    let caption = Some(caption.to_owned());
    match proto {
        MediaProto::Image(m) => m.caption = caption,
        MediaProto::Video(m) => m.caption = caption,
        MediaProto::Document(m) => m.caption = caption,
        MediaProto::Audio(_) | MediaProto::Sticker(_) => return false,
    }
    true
}

pub(crate) fn proto_downloadable(proto: &MediaProto) -> &dyn Downloadable {
    match proto {
        MediaProto::Image(m) => m,
        MediaProto::Video(m) => m,
        MediaProto::Audio(m) => m,
        MediaProto::Document(m) => m,
        MediaProto::Sticker(m) => m,
    }
}

pub(crate) fn proto_mime(proto: &MediaProto) -> Option<&str> {
    match proto {
        MediaProto::Image(m) => m.mimetype.as_deref(),
        MediaProto::Video(m) => m.mimetype.as_deref(),
        MediaProto::Audio(m) => m.mimetype.as_deref(),
        MediaProto::Document(m) => m.mimetype.as_deref(),
        MediaProto::Sticker(m) => m.mimetype.as_deref(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::{decode_media_opaque, encode_media_opaque};

    #[test]
    fn sound_sticker_goes_in_its_envelope_and_is_sent_as_sticker_media() {
        use whatsapp_rust::wacore::send::{media_type_from_message, stanza_type_from_message};
        let MediaProto::Sticker(mut sticker) =
            build_proto(MediaKind::Sticker, blob(), OutgoingMedia::default())
        else {
            panic!("figurinha");
        };
        let plain = proto_message(MediaProto::Sticker(sticker.clone()), None);
        assert!(plain.sticker_message.is_set() && plain.audio_sticker_message.is_unset());

        sticker.audio_message = MessageField::some(wa::message::AudioMessage {
            mimetype: Some("audio/ogg; codecs=opus".into()),
            ..Default::default()
        });
        let sound = proto_message(MediaProto::Sticker(sticker), None);
        assert!(sound.sticker_message.is_unset());
        let inner = sound
            .audio_sticker_message
            .as_option()
            .and_then(|w| w.message.as_option())
            .expect("envelope");
        assert!(inner.sticker_message.is_set());
        // Com o wacore corrigido (vendor/wacore): mídia do tipo figurinha, não descartada.
        assert_eq!(media_type_from_message(&sound), Some("sticker"));
        assert_eq!(stanza_type_from_message(&sound), "media");
    }

    fn blob() -> UploadedBlob {
        UploadedBlob {
            url: "https://mmg.example/u".into(),
            direct_path: "/v/t62/abc".into(),
            media_key: vec![1; 32],
            file_sha256: vec![2; 32],
            file_enc_sha256: vec![3; 32],
            file_length: 1234,
            media_key_timestamp: 1_700_000_000,
            streaming_sidecar: Some(vec![9; 10]),
        }
    }

    #[test]
    fn mime_by_extension_is_case_insensitive() {
        assert_eq!(mime_for_path(Path::new("C:/x/Foto.JPG")), "image/jpeg");
        assert_eq!(mime_for_path(Path::new("nota.opus")), "audio/ogg");
        assert_eq!(mime_for_path(Path::new("a.pdf")), "application/pdf");
        assert_eq!(
            mime_for_path(Path::new("semextensao")),
            "application/octet-stream"
        );
        assert_eq!(
            mime_for_path(Path::new("x.desconhecido")),
            "application/octet-stream"
        );
    }

    #[test]
    fn extension_from_mime_ignores_parameters() {
        assert_eq!(extension_for_mime("audio/ogg; codecs=opus"), Some("ogg"));
        assert_eq!(extension_for_mime("image/jpeg"), Some("jpg"));
        assert_eq!(extension_for_mime("IMAGE/WEBP"), Some("webp"));
        assert_eq!(extension_for_mime("application/x-nada"), None);
    }

    #[test]
    fn file_names_are_sanitized_and_stable() {
        assert_eq!(sanitize_file_stem("3EB0/..\\a:b*c"), "3EB0_.._a_b_c");
        assert_eq!(sanitize_file_stem("..."), "media");
        assert_eq!(sanitize_file_stem(""), "media");
        assert_eq!(
            media_file_name("3EB0ABC", "image/jpeg", Some("x.png")),
            "3EB0ABC.jpg"
        );
        assert_eq!(
            media_file_name("ID1", "application/x-nada", Some("rel.Tar")),
            "ID1.tar"
        );
        assert_eq!(
            media_file_name("ID1", "application/x-nada", None),
            "ID1.bin"
        );
        assert_eq!(
            avatar_file_name("5511999999999@s.whatsapp.net", ""),
            "5511999999999_s.whatsapp.net.jpg"
        );
        assert_eq!(
            avatar_file_name("5511999999999@s.whatsapp.net", "1712345678"),
            "5511999999999_s.whatsapp.net-1712345678.jpg"
        );
        let long = "a".repeat(500);
        assert_eq!(sanitize_file_stem(&long).len(), MAX_FILE_STEM_CHARS);
    }

    fn sample_png(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_fn(width, height, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255])
        });
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn image_inspection_gives_dimensions_and_small_jpeg() {
        let info = inspect_image(&sample_png(640, 320)).unwrap();
        assert_eq!((info.width, info.height), (640, 320));
        let thumb = info.thumbnail.unwrap();
        assert_eq!(image::guess_format(&thumb).unwrap(), ImageFormat::Jpeg);
        let decoded = image::load_from_memory(&thumb).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (100, 50));
    }

    #[test]
    fn invalid_image_is_an_error() {
        assert!(inspect_image(b"not an image").is_err());
    }

    #[test]
    fn animated_webp_is_recognized_by_the_vp8x_flag() {
        let header = |flags: u8| {
            let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
            webp.push(flags);
            webp.extend([0; 9]);
            webp
        };
        assert!(webp_is_animated(&header(0x02)));
        assert!(webp_is_animated(&header(0x12)), "animada com alfa");
        assert!(!webp_is_animated(&header(0x10)), "só alfa");
        // Figurinha parada gerada aqui (VP8L, sem cabeçalho estendido).
        let still = prepare_sticker(sample_png(64, 64)).unwrap().webp;
        assert!(!webp_is_animated(&still));
        assert!(!webp_is_animated(b"RIFF"));
    }

    #[test]
    fn sticker_is_converted_to_webp_within_512() {
        let sticker = prepare_sticker(sample_png(1024, 768)).unwrap();
        assert_eq!(
            image::guess_format(&sticker.webp).unwrap(),
            ImageFormat::WebP
        );
        assert_eq!((sticker.width, sticker.height), (512, 384));

        let again = prepare_sticker(sticker.webp.clone()).unwrap();
        assert_eq!(again.webp, sticker.webp);
        assert_eq!((again.width, again.height), (512, 384));
    }

    fn ogg_page(granule: u64, payload: &[u8]) -> Vec<u8> {
        let mut page = b"OggS".to_vec();
        page.extend([0, 0]);
        page.extend(granule.to_le_bytes());
        page.extend([0; 12]);
        page.extend(payload);
        page
    }

    #[test]
    fn ogg_duration_uses_last_granule_minus_preskip() {
        let mut head = b"OpusHead".to_vec();
        head.extend([1, 1]);
        head.extend(312u16.to_le_bytes());
        head.extend([0; 7]);
        let mut file = ogg_page(0, &head);
        file.extend(ogg_page(48_000 * 3, b"audio"));
        file.extend(ogg_page(48_000 * 7 + 312 + 10, b"audio"));
        assert_eq!(ogg_opus_duration_secs(&file), Some(8));
        assert_eq!(ogg_opus_duration_secs(b"nada"), None);
    }

    fn mp4_box_bytes(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend(kind);
        out.extend(body);
        out
    }

    #[test]
    fn mp4_info_reads_duration_and_size() {
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&12_500u32.to_be_bytes());
        let mut tkhd = vec![0u8; 84];
        tkhd[76..80].copy_from_slice(&(1280u32 << 16).to_be_bytes());
        tkhd[80..84].copy_from_slice(&(720u32 << 16).to_be_bytes());
        let trak = mp4_box_bytes(b"trak", &mp4_box_bytes(b"tkhd", &tkhd));
        let mut moov_body = mp4_box_bytes(b"mvhd", &mvhd);
        moov_body.extend(trak);
        let mut file = mp4_box_bytes(b"ftyp", b"isom0000");
        file.extend(mp4_box_bytes(b"moov", &moov_body));

        let info = mp4_info(&file);
        assert_eq!(info.duration_secs, Some(13));
        assert_eq!((info.width, info.height), (Some(1280), Some(720)));
        assert_eq!(mp4_info(b"garbage"), VideoInfo::default());
    }

    #[test]
    fn builds_voice_note_as_ptt_opus() {
        let proto = build_proto(
            MediaKind::Voice,
            blob(),
            OutgoingMedia {
                mime: "audio/ogg".into(),
                duration_secs: Some(4),
                waveform: Some(vec![50; 64]),
                ..Default::default()
            },
        );
        let MediaProto::Audio(audio) = &proto else {
            panic!("esperava áudio");
        };
        assert_eq!(audio.waveform.as_deref(), Some(&[50u8; 64][..]));
        assert_eq!(audio.ptt, Some(true));
        assert_eq!(audio.mimetype.as_deref(), Some("audio/ogg; codecs=opus"));
        assert_eq!(audio.seconds, Some(4));
        assert_eq!(audio.streaming_sidecar.as_deref(), Some(&[9u8; 10][..]));
        assert_eq!(audio.direct_path.as_deref(), Some("/v/t62/abc"));
    }

    #[test]
    fn builds_gif_as_looping_video_with_caption() {
        let proto = build_proto(
            MediaKind::Gif,
            blob(),
            OutgoingMedia {
                mime: "video/mp4".into(),
                caption: Some("oi".into()),
                width: Some(320),
                height: Some(240),
                ..Default::default()
            },
        );
        let message = proto_message(proto, None);
        let video = message.video_message.as_option().unwrap();
        assert_eq!(video.gif_playback, Some(true));
        assert_eq!(video.caption.as_deref(), Some("oi"));
        assert_eq!((video.width, video.height), (Some(320), Some(240)));
    }

    #[test]
    fn document_with_caption_is_wrapped_with_context() {
        let proto = build_proto(
            MediaKind::Document,
            blob(),
            OutgoingMedia {
                mime: "application/pdf".into(),
                caption: Some("contrato".into()),
                file_name: Some("c.pdf".into()),
                ..Default::default()
            },
        );
        let context = wa::ContextInfo {
            stanza_id: Some("Q1".into()),
            ..Default::default()
        };
        let message = proto_message(proto, Some(context));
        assert!(message.document_message.is_unset());
        let inner = message
            .document_with_caption_message
            .as_option()
            .and_then(|w| w.message.as_option())
            .unwrap();
        let doc = inner.document_message.as_option().unwrap();
        assert_eq!(doc.file_name.as_deref(), Some("c.pdf"));
        assert_eq!(doc.title.as_deref(), Some("c.pdf"));
        assert_eq!(doc.caption.as_deref(), Some("contrato"));
        assert_eq!(
            doc.context_info.as_option().unwrap().stanza_id.as_deref(),
            Some("Q1")
        );

        let plain = build_proto(MediaKind::Document, blob(), OutgoingMedia::default());
        assert!(proto_message(plain, None).document_message.is_set());
    }

    #[test]
    fn empty_caption_is_dropped_and_sticker_is_webp() {
        let proto = build_proto(
            MediaKind::Image,
            blob(),
            OutgoingMedia {
                mime: "image/png".into(),
                caption: Some("  ".into()),
                ..Default::default()
            },
        );
        let MediaProto::Image(image) = proto else {
            panic!("esperava imagem");
        };
        assert_eq!(image.caption, None);

        let mut sticker = build_proto(MediaKind::Sticker, blob(), OutgoingMedia::default());
        assert_eq!(proto_mime(&sticker), Some("image/webp"));
        assert!(!set_proto_caption(&mut sticker, "x"));
    }

    #[test]
    fn built_protos_survive_the_opaque_format() {
        for kind in [
            MediaKind::Image,
            MediaKind::Video,
            MediaKind::Voice,
            MediaKind::Document,
            MediaKind::Sticker,
        ] {
            let proto = build_proto(
                kind,
                blob(),
                OutgoingMedia {
                    mime: "x/y".into(),
                    ..Default::default()
                },
            );
            let back = decode_media_opaque(&encode_media_opaque(&proto)).unwrap();
            let downloadable = proto_downloadable(&back);
            assert_eq!(downloadable.direct_path(), Some("/v/t62/abc"));
            assert_eq!(downloadable.media_key(), Some(&[1u8; 32][..]));
            assert_eq!(downloadable.file_length(), Some(1234));
            assert_eq!(downloadable.app_info(), upload_media_type(kind), "{kind:?}");
            assert_eq!(back, proto);
        }
    }
}
