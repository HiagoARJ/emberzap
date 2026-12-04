//! Miniaturas que não vieram dentro da mensagem.
//!
//! Mensagens do histórico (e muitas ao vivo) trazem a miniatura no CDN em vez de embutida:
//! `thumbnail_direct_path` + `thumbnail_enc_sha256`/`thumbnail_sha256`, cifrada com a mesma
//! `media_key` da mídia e as chaves HKDF de miniatura ("WhatsApp Image Thumbnail Keys"…). A
//! `whatsapp-rust` só conhece as chaves da mídia em si, então o corpo é baixado por ela como
//! se fosse mídia sem criptografia (valida o SHA-256 do corpo cifrado, que é o
//! `thumbnail_enc_sha256`) e decifrado aqui com as primitivas da própria `wacore`.
//!
//! Sem miniatura no CDN, ela sai do arquivo já baixado (fotos e figurinhas); figurinhas ainda
//! não baixadas entram na fila de download (são pequenas e a bolha é a própria figurinha).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use emberzap_core::{Event, MediaKind, MessageContent, MessageKey};
use image::{DynamicImage, ImageFormat, ImageReader};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use whatsapp_rust::download::{Downloadable, MediaType};
use whatsapp_rust::wacore::crypto::hkdf_sha256_into;
use whatsapp_rust::wacore::libsignal::crypto::{
    aes_256_cbc_decrypt_in_place, hmac_sha256_two_part,
};

use crate::autodownload::{self, Origin};
use crate::ctx::Ctx;
use crate::media::{self, MediaProto};
use crate::{convert, outbound};

const CONCURRENCY: usize = 3;
/// Teto por pedido (uma página de conversa ou da galeria).
const MAX_PER_REQUEST: usize = 200;
/// Falha de rede: tenta de novo só depois disto.
const RETRY_AFTER: Duration = Duration::from_secs(10 * 60);
/// Intervalo mínimo entre avisos à interface durante um lote.
const EMIT_EVERY: Duration = Duration::from_millis(700);
const MAC_SIZE: usize = 10;
/// Lado maior da miniatura gerada do arquivo local.
const SIDE: u32 = 100;

#[derive(Debug)]
pub(crate) struct ThumbState {
    in_flight: Mutex<HashSet<MessageKey>>,
    /// Já resolvidas nesta sessão (gravadas ou sem miniatura possível).
    done: Mutex<HashSet<MessageKey>>,
    failed: Mutex<HashMap<MessageKey, Instant>>,
    permits: Arc<Semaphore>,
}

impl Default for ThumbState {
    fn default() -> Self {
        Self {
            in_flight: Mutex::default(),
            done: Mutex::default(),
            failed: Mutex::default(),
            permits: Arc::new(Semaphore::new(CONCURRENCY)),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ThumbState {
    /// Chaves que ainda valem a busca, já marcadas como em andamento.
    fn claim(&self, keys: Vec<MessageKey>) -> Vec<MessageKey> {
        let done = lock(&self.done);
        let mut failed = lock(&self.failed);
        let mut in_flight = lock(&self.in_flight);
        failed.retain(|_, at| at.elapsed() < RETRY_AFTER);
        keys.into_iter()
            .filter(|key| !done.contains(key) && !failed.contains_key(key))
            .filter(|key| in_flight.insert(key.clone()))
            .take(MAX_PER_REQUEST)
            .collect()
    }

    fn settle(&self, key: &MessageKey, ok: bool) {
        lock(&self.in_flight).remove(key);
        if ok {
            lock(&self.done).insert(key.clone());
        } else {
            lock(&self.failed).insert(key.clone(), Instant::now());
        }
    }
}

/// Busca em segundo plano as miniaturas que faltam; responde já.
pub(crate) fn request(ctx: &Ctx, keys: Vec<MessageKey>) {
    let state = &ctx.downloads.thumbs;
    let fresh = state.claim(keys);
    if fresh.is_empty() {
        return;
    }
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let mut tasks = JoinSet::new();
        for key in fresh {
            let ctx = ctx.clone();
            tasks.spawn(async move {
                let permits = ctx.downloads.thumbs.permits.clone();
                let result = match permits.acquire_owned().await {
                    Ok(_permit) => fetch_one(&ctx, &key).await,
                    Err(_) => Ok(false),
                };
                (key, result)
            });
        }
        let mut dirty = BTreeSet::new();
        let mut last_emit = Instant::now();
        while let Some(joined) = tasks.join_next().await {
            let Ok((key, result)) = joined else {
                continue;
            };
            let state = &ctx.downloads.thumbs;
            match result {
                Ok(saved) => {
                    state.settle(&key, true);
                    if saved {
                        dirty.insert(key.chat);
                    }
                }
                Err(e) => {
                    log::debug!("miniatura de {} indisponível: {e:#}", key.id);
                    state.settle(&key, false);
                }
            }
            if !dirty.is_empty() && last_emit.elapsed() >= EMIT_EVERY {
                emit(&ctx, std::mem::take(&mut dirty));
                last_emit = Instant::now();
            }
        }
        emit(&ctx, dirty);
    });
}

fn emit(ctx: &Ctx, chats: BTreeSet<String>) {
    for chat in chats {
        ctx.emit(Event::MessagesChanged { chat });
    }
}

/// `true` quando gravou uma miniatura.
async fn fetch_one(ctx: &Ctx, key: &MessageKey) -> Result<bool> {
    if !ctx.is_alive() {
        return Ok(false);
    }
    let lookup = key.clone();
    let Some(message) = outbound::with_store(ctx, move |s| s.get_message(&lookup)).await? else {
        return Ok(false);
    };
    let MessageContent::Media(media) = message.content else {
        return Ok(false);
    };
    if media.thumbnail.is_some() {
        return Ok(false);
    }
    if save_from_local_file(ctx, key, media.kind, media.local_path.as_deref()).await? {
        return Ok(true);
    }
    let proto = convert::decode_media_opaque(&media.opaque)?;
    let Some(reference) = thumbnail_ref(&proto) else {
        if media.kind == MediaKind::Sticker && media.local_path.is_none() {
            // A miniatura sai do arquivo quando o download terminar (`after_download`).
            autodownload::request(ctx, key.clone(), Origin::Auto);
        }
        return Ok(false);
    };
    let blob = EncryptedBlob {
        direct_path: &reference.direct_path,
        enc_sha256: &reference.enc_sha256,
    };
    let body = ctx
        .client
        .download(&blob)
        .await
        .context("download da miniatura")?;
    let thumbnail = decrypt(&body, &reference.media_key, reference.kind)?;
    image::guess_format(&thumbnail).context("miniatura em formato desconhecido")?;
    save(ctx, key, thumbnail).await?;
    Ok(true)
}

/// Busca em segundo plano a imagem grande das prévias de link; responde já. Usa a mesma fila
/// (dedupe, falhas recentes e concorrência) das miniaturas: as chaves não se cruzam, porque
/// prévia de link só existe em mensagem de texto.
pub(crate) fn request_links(ctx: &Ctx, keys: Vec<MessageKey>) {
    let fresh = ctx.downloads.thumbs.claim(keys);
    if fresh.is_empty() {
        return;
    }
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let mut tasks = JoinSet::new();
        for key in fresh {
            let ctx = ctx.clone();
            tasks.spawn(async move {
                let permits = ctx.downloads.thumbs.permits.clone();
                let result = match permits.acquire_owned().await {
                    Ok(_permit) => fetch_link_image(&ctx, &key).await,
                    Err(_) => Ok(false),
                };
                (key, result)
            });
        }
        let mut dirty = BTreeSet::new();
        while let Some(joined) = tasks.join_next().await {
            let Ok((key, result)) = joined else {
                continue;
            };
            match result {
                Ok(saved) => {
                    ctx.downloads.thumbs.settle(&key, true);
                    if saved {
                        dirty.insert(key.chat);
                    }
                }
                Err(e) => {
                    log::debug!("imagem do link de {} indisponível: {e:#}", key.id);
                    ctx.downloads.thumbs.settle(&key, false);
                }
            }
        }
        emit(&ctx, dirty);
    });
}

/// `true` quando gravou a imagem grande da prévia.
async fn fetch_link_image(ctx: &Ctx, key: &MessageKey) -> Result<bool> {
    if !ctx.is_alive() {
        return Ok(false);
    }
    let lookup = key.clone();
    let Some(preview) = outbound::with_store(ctx, move |s| s.link_preview(&lookup)).await? else {
        return Ok(false);
    };
    if preview.hq_path.as_deref().is_some_and(Path::is_file) {
        return Ok(false);
    }
    let Some(reference) = convert::link_image_ref(&preview.hq) else {
        return Ok(false);
    };
    let blob = EncryptedBlob {
        direct_path: &reference.direct_path,
        enc_sha256: &reference.body_sha256,
    };
    let body = ctx
        .client
        .download(&blob)
        .await
        .context("download da imagem do link")?;
    // Em canal a imagem vem aberta; em conversa, cifrada com a chave da mensagem.
    let image = match &reference.media_key {
        Some(media_key) => decrypt(&body, media_key, ThumbKind::Link)?,
        None => body,
    };
    let format = image::guess_format(&image).context("imagem do link em formato desconhecido")?;
    let ext = format.extensions_str().first().copied().unwrap_or("jpg");
    let safe_id: String = key
        .id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(64)
        .collect();
    let path = crate::storage::links_dir(&ctx.media_dir).join(format!("link-{safe_id}.{ext}"));
    let target = path.clone();
    outbound::blocking(move || {
        std::fs::create_dir_all(target.parent().unwrap_or(Path::new(".")))?;
        std::fs::write(&target, &image)
            .with_context(|| format!("não foi possível gravar {}", target.display()))
    })
    .await?;
    let key = key.clone();
    outbound::with_store(ctx, move |s| s.set_link_preview_path(&key, &path)).await?;
    Ok(true)
}

/// Depois de um download: gera a miniatura do arquivo se a mensagem não tinha.
pub(crate) async fn after_download(ctx: &Ctx, key: &MessageKey) {
    let lookup = key.clone();
    let Ok(Some(message)) = outbound::with_store(ctx, move |s| s.get_message(&lookup)).await else {
        return;
    };
    let MessageContent::Media(media) = message.content else {
        return;
    };
    if media.thumbnail.is_some() {
        return;
    }
    match save_from_local_file(ctx, key, media.kind, media.local_path.as_deref()).await {
        Ok(true) => ctx.emit(Event::MessagesChanged {
            chat: key.chat.clone(),
        }),
        Ok(false) => {}
        Err(e) => log::debug!("miniatura do arquivo de {} não gerada: {e:#}", key.id),
    }
}

async fn save_from_local_file(
    ctx: &Ctx,
    key: &MessageKey,
    kind: MediaKind,
    path: Option<&Path>,
) -> Result<bool> {
    let Some(path) = path.filter(|_| matches!(kind, MediaKind::Image | MediaKind::Sticker)) else {
        return Ok(false);
    };
    let path = path.to_owned();
    let thumbnail = outbound::blocking(move || {
        if !path.is_file() {
            return Ok(None);
        }
        let bytes = std::fs::read(&path)
            .with_context(|| format!("não foi possível ler {}", path.display()))?;
        thumbnail_from_bytes(&bytes, kind).map(Some)
    })
    .await?;
    match thumbnail {
        Some(thumbnail) => {
            save(ctx, key, thumbnail).await?;
            Ok(true)
        }
        None => Ok(false),
    }
}

async fn save(ctx: &Ctx, key: &MessageKey, thumbnail: Vec<u8>) -> Result<()> {
    let key = key.clone();
    outbound::with_store(ctx, move |s| s.set_media_thumbnail(&key, &thumbnail)).await
}

/// Foto: JPEG ~100 px (como o WhatsApp embute). Figurinha: PNG, para manter a transparência.
pub(crate) fn thumbnail_from_bytes(bytes: &[u8], kind: MediaKind) -> Result<Vec<u8>> {
    let image = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .context("formato de imagem não reconhecido")?
        .decode()
        .context("imagem inválida")?;
    if kind == MediaKind::Sticker {
        let small = DynamicImage::ImageRgba8(image.thumbnail(SIDE, SIDE).to_rgba8());
        let mut out = Vec::new();
        small
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .context("falha ao gerar miniatura")?;
        Ok(out)
    } else {
        media::jpeg_thumbnail(&image)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ThumbKind {
    Image,
    Video,
    Document,
    /// Imagem grande da prévia de link (`thumbnail-link` no WhatsApp).
    Link,
}

impl ThumbKind {
    /// Info do HKDF: a de miniatura (WhatsApp Web) e, se o MAC não bater, a da própria mídia.
    fn infos(self) -> [&'static [u8]; 2] {
        match self {
            Self::Image => [b"WhatsApp Image Thumbnail Keys", b"WhatsApp Image Keys"],
            Self::Video => [b"WhatsApp Video Thumbnail Keys", b"WhatsApp Video Keys"],
            Self::Document => [
                b"WhatsApp Document Thumbnail Keys",
                b"WhatsApp Document Keys",
            ],
            Self::Link => [b"WhatsApp Link Thumbnail Keys", b"WhatsApp Image Keys"],
        }
    }
}

/// Onde está a miniatura de uma mídia no CDN.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ThumbRef {
    pub direct_path: String,
    pub enc_sha256: Vec<u8>,
    pub media_key: Vec<u8>,
    pub kind: ThumbKind,
}

/// `None` quando a mídia não tem miniatura no CDN (ou falta algum campo).
pub(crate) fn thumbnail_ref(proto: &MediaProto) -> Option<ThumbRef> {
    let (path, enc, key, kind) = match proto {
        MediaProto::Image(m) => (
            &m.thumbnail_direct_path,
            &m.thumbnail_enc_sha256,
            &m.media_key,
            ThumbKind::Image,
        ),
        MediaProto::Video(m) => (
            &m.thumbnail_direct_path,
            &m.thumbnail_enc_sha256,
            &m.media_key,
            ThumbKind::Video,
        ),
        MediaProto::Document(m) => (
            &m.thumbnail_direct_path,
            &m.thumbnail_enc_sha256,
            &m.media_key,
            ThumbKind::Document,
        ),
        MediaProto::Audio(_) | MediaProto::Sticker(_) => return None,
    };
    let direct_path = path.as_deref().filter(|p| !p.is_empty())?.to_owned();
    let enc_sha256 = enc.as_deref().filter(|h| !h.is_empty())?.to_vec();
    let media_key = key.as_deref().filter(|k| k.len() == 32)?.to_vec();
    Some(ThumbRef {
        direct_path,
        enc_sha256,
        media_key,
        kind,
    })
}

/// Corpo cifrado da miniatura, baixado como mídia "sem criptografia".
struct EncryptedBlob<'a> {
    direct_path: &'a str,
    enc_sha256: &'a [u8],
}

impl Downloadable for EncryptedBlob<'_> {
    fn direct_path(&self) -> Option<&str> {
        Some(self.direct_path)
    }
    fn media_key(&self) -> Option<&[u8]> {
        None
    }
    fn file_enc_sha256(&self) -> Option<&[u8]> {
        Some(self.enc_sha256)
    }
    /// A biblioteca confere o SHA-256 do corpo recebido com este valor: aqui o corpo é o
    /// cifrado, cujo hash é o `thumbnail_enc_sha256`.
    fn file_sha256(&self) -> Option<&[u8]> {
        Some(self.enc_sha256)
    }
    fn file_length(&self) -> Option<u64> {
        None
    }
    fn app_info(&self) -> MediaType {
        MediaType::Image
    }
}

/// AES-256-CBC + HMAC-SHA256 (10 bytes no fim), como toda mídia do WhatsApp.
fn decrypt(body: &[u8], media_key: &[u8], kind: ThumbKind) -> Result<Vec<u8>> {
    if body.len() <= MAC_SIZE {
        bail!("miniatura curta demais");
    }
    let (ciphertext, mac) = body.split_at(body.len() - MAC_SIZE);
    for info in kind.infos() {
        let mut expanded = [0u8; 112];
        hkdf_sha256_into(media_key, None, info, &mut expanded)
            .map_err(|e| anyhow!("HKDF: {e:?}"))?;
        let (iv, rest) = expanded.split_at(16);
        let (cipher_key, rest) = rest.split_at(32);
        let mac_key = &rest[..32];
        if hmac_sha256_two_part(mac_key, iv, ciphertext)[..MAC_SIZE] == *mac {
            let mut plain = ciphertext.to_vec();
            aes_256_cbc_decrypt_in_place(&mut plain, cipher_key, iv)
                .map_err(|e| anyhow!("miniatura não decifrou: {e}"))?;
            return Ok(plain);
        }
    }
    bail!("MAC mismatch na miniatura")
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsapp_rust::wacore::libsignal::crypto::aes_256_cbc_encrypt_into;
    use whatsapp_rust::waproto::whatsapp as wa;

    #[test]
    fn thumbnail_fields_are_read_from_the_proto_and_survive_opaque() {
        let image = MediaProto::Image(wa::message::ImageMessage {
            media_key: Some(vec![7; 32]),
            thumbnail_direct_path: Some("/v/t62.36144-24/thumb".into()),
            thumbnail_sha256: Some(vec![1; 32]),
            thumbnail_enc_sha256: Some(vec![2; 32]),
            ..Default::default()
        });
        // O formato de `Media.opaque` só zera o `context_info`.
        let back = convert::decode_media_opaque(&convert::encode_media_opaque(&image)).unwrap();
        let reference = thumbnail_ref(&back).expect("tem miniatura no CDN");
        assert_eq!(reference.direct_path, "/v/t62.36144-24/thumb");
        assert_eq!(reference.enc_sha256, vec![2; 32]);
        assert_eq!(reference.media_key, vec![7; 32]);
        assert_eq!(reference.kind, ThumbKind::Image);

        let gif = MediaProto::Video(wa::message::VideoMessage {
            gif_playback: Some(true),
            media_key: Some(vec![7; 32]),
            thumbnail_direct_path: Some("/v/x".into()),
            thumbnail_enc_sha256: Some(vec![3; 32]),
            ..Default::default()
        });
        assert_eq!(thumbnail_ref(&gif).map(|r| r.kind), Some(ThumbKind::Video));
        let doc = MediaProto::Document(wa::message::DocumentMessage {
            media_key: Some(vec![7; 32]),
            thumbnail_direct_path: Some("/v/d".into()),
            thumbnail_enc_sha256: Some(vec![3; 32]),
            ..Default::default()
        });
        assert_eq!(
            thumbnail_ref(&doc).map(|r| r.kind),
            Some(ThumbKind::Document)
        );

        // Falta caminho, hash ou chave; tipos sem miniatura no CDN.
        let MediaProto::Image(base) = image else {
            unreachable!()
        };
        for broken in [
            wa::message::ImageMessage {
                thumbnail_direct_path: None,
                ..base.clone()
            },
            wa::message::ImageMessage {
                thumbnail_direct_path: Some(String::new()),
                ..base.clone()
            },
            wa::message::ImageMessage {
                thumbnail_enc_sha256: None,
                ..base.clone()
            },
            wa::message::ImageMessage {
                media_key: Some(vec![1; 5]),
                ..base.clone()
            },
        ] {
            assert_eq!(thumbnail_ref(&MediaProto::Image(broken)), None);
        }
        assert_eq!(
            thumbnail_ref(&MediaProto::Sticker(Default::default())),
            None
        );
        assert_eq!(thumbnail_ref(&MediaProto::Audio(Default::default())), None);
    }

    fn encrypt(plain: &[u8], media_key: &[u8], info: &[u8]) -> Vec<u8> {
        let mut expanded = [0u8; 112];
        hkdf_sha256_into(media_key, None, info, &mut expanded).unwrap();
        let (iv, cipher_key, mac_key) = (&expanded[..16], &expanded[16..48], &expanded[48..80]);
        let mut out = Vec::new();
        aes_256_cbc_encrypt_into(plain, cipher_key, iv, &mut out).unwrap();
        let mac = hmac_sha256_two_part(mac_key, iv, &out);
        out.extend_from_slice(&mac[..MAC_SIZE]);
        out
    }

    #[test]
    fn decrypts_with_thumbnail_keys_or_media_keys() {
        let key = [9u8; 32];
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4, 5];
        let body = encrypt(&jpeg, &key, b"WhatsApp Image Thumbnail Keys");
        assert_eq!(decrypt(&body, &key, ThumbKind::Image).unwrap(), jpeg);
        let body = encrypt(&jpeg, &key, b"WhatsApp Video Keys");
        assert_eq!(decrypt(&body, &key, ThumbKind::Video).unwrap(), jpeg);
        // Chave errada ou corpo adulterado.
        assert!(decrypt(&body, &[1u8; 32], ThumbKind::Video).is_err());
        let mut tampered = body.clone();
        tampered[0] ^= 1;
        assert!(decrypt(&tampered, &key, ThumbKind::Video).is_err());
        assert!(decrypt(&[1, 2, 3], &key, ThumbKind::Image).is_err());
    }

    fn png(width: u32, height: u32, alpha: u8) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, alpha]));
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn local_thumbnails_are_small_jpeg_for_photos_and_png_for_stickers() {
        let photo = thumbnail_from_bytes(&png(400, 200, 255), MediaKind::Image).unwrap();
        assert_eq!(image::guess_format(&photo).unwrap(), ImageFormat::Jpeg);
        let decoded = image::load_from_memory(&photo).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (100, 50));

        let sticker = thumbnail_from_bytes(&png(512, 512, 0), MediaKind::Sticker).unwrap();
        assert_eq!(image::guess_format(&sticker).unwrap(), ImageFormat::Png);
        let decoded = image::load_from_memory(&sticker).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (100, 100));
        assert_eq!(decoded.get_pixel(0, 0)[3], 0, "transparência preservada");
        assert!(thumbnail_from_bytes(b"nada", MediaKind::Image).is_err());
    }

    #[test]
    fn requests_are_deduplicated_and_failures_wait() {
        let state = ThumbState::default();
        let key = |id: &str| MessageKey {
            chat: "c@g.us".into(),
            id: id.into(),
            from_me: false,
        };
        assert_eq!(state.claim(vec![key("A"), key("A"), key("B")]).len(), 2);
        assert!(state.claim(vec![key("A")]).is_empty(), "em andamento");
        state.settle(&key("A"), true);
        state.settle(&key("B"), false);
        assert!(state.claim(vec![key("A"), key("B")]).is_empty());
        assert_eq!(state.claim(vec![key("C")]).len(), 1);
    }
}
