//! Backend de protocolo: adapta a crate `whatsapp-rust` ao contrato do `emberzap-core`.

mod autodownload;
mod calls;
mod channels;
mod chat_menu;
mod convert;
mod ctx;
mod history;
mod inbound;
mod jids;
mod media;
mod outbound;
mod picture;
mod session;
mod status;
mod stickers;
mod storage;
mod thumbnails;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use emberzap_core::{ChatStore, CommandSender, EventSink, Media, MediaKind};

pub use autodownload::{AutoDownload, AutoDownloadPolicy, AutoDownloadRules, MAX_SIZE_MB};
pub use stickers::{PickerInfo, picker_info};
pub use storage::{MediaUsage, TidyReport, media_usage, tidy_media};

/// Forma de onda (64 valores de 0 a 100) de uma mensagem de voz ou áudio,
/// lida do submessage guardado em `Media.opaque`. `None` se a mídia não é
/// áudio ou não veio com forma de onda (comum em áudio comum e em clientes
/// antigos); aí a interface desenha uma barra neutra.
pub fn voice_waveform(media: &Media) -> Option<[u8; 64]> {
    if !matches!(media.kind, MediaKind::Voice | MediaKind::Audio) {
        return None;
    }
    match convert::decode_media_opaque(&media.opaque).ok()? {
        media::MediaProto::Audio(audio) => convert::waveform_from_proto(audio.waveform.as_deref()),
        _ => None,
    }
}

/// Figurinha com som (o áudio vai dentro da própria figurinha); baixado sob demanda com
/// `MediaCommand::FetchStickerAudio`.
pub fn sticker_has_audio(media: &Media) -> bool {
    media.kind == MediaKind::Sticker
        && matches!(
            convert::decode_media_opaque(&media.opaque),
            Ok(media::MediaProto::Sticker(s)) if s.audio_message.is_set()
        )
}

#[derive(Clone, Debug)]
pub struct WaConfig {
    /// Sessão em `data_dir/session.db`, mídia em `data_dir/media`, avatares
    /// em `data_dir/avatars`.
    pub data_dir: PathBuf,
    /// Nome exibido em "Dispositivos conectados", ex. "emberzap".
    pub device_name: String,
    /// Regras do download automático, atualizáveis com o backend rodando
    /// ([`AutoDownload::set`]); o `Default` não baixa nada sozinho.
    pub auto_download: AutoDownload,
}

/// Sobe uma thread própria com runtime tokio multi-thread (o chamador NÃO está
/// dentro de um runtime), conecta e passa a emitir eventos. Retorna de imediato.
pub fn spawn(
    config: WaConfig,
    store: Arc<dyn ChatStore>,
    sink: EventSink,
) -> anyhow::Result<CommandSender> {
    std::fs::create_dir_all(&config.data_dir)
        .with_context(|| format!("criar {}", config.data_dir.display()))?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("emberzap-wa-rt")
        .build()
        .context("criar o runtime tokio")?;
    let (sender, receiver) = CommandSender::channel();
    std::thread::Builder::new()
        .name("emberzap-wa".to_owned())
        .spawn(move || {
            runtime.block_on(session::supervise(config, store, sink, receiver));
            runtime.shutdown_timeout(std::time::Duration::from_secs(5));
        })
        .context("criar a thread do backend")?;
    Ok(sender)
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsapp_rust::waproto::whatsapp as wa;

    #[test]
    fn voice_waveform_reads_opaque() {
        let wave: Vec<u8> = (0..64).map(|i| i as u8).collect();
        let proto = media::MediaProto::Audio(wa::message::AudioMessage {
            ptt: Some(true),
            waveform: Some(wave.clone()),
            ..Default::default()
        });
        let voice = convert::media_from_proto(&proto);
        assert_eq!(voice.kind, MediaKind::Voice);
        assert_eq!(voice_waveform(&voice).map(|w| w.to_vec()), Some(wave));

        let silent = convert::media_from_proto(&media::MediaProto::Audio(Default::default()));
        assert_eq!(voice_waveform(&silent), None);

        let mut image = voice.clone();
        image.kind = MediaKind::Image;
        assert_eq!(voice_waveform(&image), None);
        let mut broken = voice;
        broken.opaque.clear();
        assert_eq!(voice_waveform(&broken), None);
    }
}
