//! Áudio do EmberZap: tocar mensagens de voz/áudio e gravar mensagens de voz.
//!
//! - [`Player`]: um por aplicativo; decodifica numa thread própria e toca pelo dispositivo
//!   escolhido ou o padrão. Todos os métodos são baratos e podem ser chamados da thread da UI.
//! - [`Recorder`]: grava do microfone (escolhido ou padrão) e gera Ogg/Opus mono 48 kHz
//!   (formato "ptt").
//! - [`input_devices`]/[`output_devices`]: dispositivos para a tela de configurações.
//! - [`play_tone`]: aviso sonoro curto de notificação, sintetizado aqui.
//! - [`probe`]: duração + forma de onda de um arquivo existente.
//!
//! Tudo é Rust puro (cpal/WASAPI, symphonia, symphonia-opus, opus-pure, rubato): não precisa
//! de CMake, pkg-config nem libopus. Veja o README da crate para o uso com egui.

mod call_audio;
mod decode;
mod devices;
mod encode;
mod player;
mod recorder;
mod resample;
mod stretch;
mod tone;
mod waveform;

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;

pub use call_audio::{CALL_FRAME_SAMPLES, CALL_RATE, CallAudio, CallPlayout};
pub use devices::{AudioDevice, input_devices, output_devices};
pub use player::Player;
pub use recorder::Recorder;
pub use tone::{Tone, play_tone, tone_samples};
pub use waveform::WAVEFORM_LEN;

/// Mime das mensagens de voz do WhatsApp (o que [`Recorder::finish`] produz).
pub const VOICE_MIME: &str = "audio/ogg; codecs=opus";

/// Velocidades oferecidas pelo WhatsApp; [`Player::set_speed`] aceita qualquer valor em 0,5–3,0.
pub const SPEEDS: [f32; 3] = [1.0, 1.5, 2.0];

/// Fotografia do player, lida a cada quadro pela UI.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackState {
    /// Arquivo carregado (continua preenchido depois de pausar ou chegar ao fim).
    pub path: Option<PathBuf>,
    /// Posição atual no áudio (tempo do arquivo, não do relógio: a 2x avança 2 s por segundo).
    pub position: Duration,
    /// Duração total; `ZERO` se o contêiner não informa e o arquivo ainda não chegou ao fim.
    pub duration: Duration,
    pub playing: bool,
    pub speed: f32,
    /// Tocou até o fim sozinho (a posição volta a zero). Pausa e `stop` não contam.
    pub ended: bool,
}

/// Mensagem de voz pronta em disco, com os campos que vão no AudioMessage (ptt).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceNote {
    pub path: PathBuf,
    /// `seconds` do AudioMessage.
    pub duration_secs: u32,
    /// `waveform` do AudioMessage: 64 amplitudes 0–100.
    pub waveform: [u8; WAVEFORM_LEN],
    pub mime: &'static str,
}

/// Informações de um arquivo de áudio existente (para enviar áudio escolhido do disco).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioInfo {
    pub duration: Duration,
    /// Duração arredondada, como vai no campo `seconds`.
    pub duration_secs: u32,
    pub waveform: [u8; WAVEFORM_LEN],
    /// Mime deduzido do contêiner/codec (ex.: `audio/mpeg`, `audio/mp4`, [`VOICE_MIME`]).
    pub mime: &'static str,
    pub sample_rate: u32,
    pub channels: usize,
}

/// Lê o arquivo inteiro para medir a duração exata e calcular a forma de onda.
///
/// Decodifica tudo (dezenas de ms para uma nota de voz; alguns segundos para um mp3 longo),
/// então chame fora da thread da UI.
pub fn probe(path: &Path) -> Result<AudioInfo> {
    let mut decoder = decode::SourceDecoder::open(path)?;
    let mut wave = waveform::WaveformBuilder::new(decoder.sample_rate, decoder.channels);
    let mut pcm = Vec::new();
    let mut frames: u64 = 0;
    while decoder.next_chunk(&mut pcm)?.is_some() {
        frames += (pcm.len() / decoder.channels) as u64;
        wave.push(&pcm);
    }
    let secs = frames as f64 / f64::from(decoder.sample_rate);
    Ok(AudioInfo {
        duration: Duration::from_secs_f64(secs),
        duration_secs: whole_seconds(secs),
        waveform: wave.finish(),
        mime: decoder.mime,
        sample_rate: decoder.sample_rate,
        channels: decoder.channels,
    })
}

/// Som de figurinha: o WhatsApp aceita até ~10 s.
pub const STICKER_SOUND_MAX: Duration = Duration::from_secs(10);

/// Converte o som de `input` (arquivo de áudio ou vídeo) para o som de uma figurinha:
/// Ogg/Opus mono 48 kHz, cortado em `max`. Decodifica e codifica tudo: chame fora da thread
/// da UI.
pub fn sticker_sound(input: &Path, out: &Path, max: Duration) -> Result<VoiceNote> {
    encode::encode_clip(input, out, max)
}

/// Segundos inteiros para o protobuf: arredonda, mas nunca zera um áudio que existe.
pub(crate) fn whole_seconds(secs: f64) -> u32 {
    if secs <= 0.0 {
        0
    } else {
        (secs.round() as u32).max(1)
    }
}

#[cfg(test)]
mod tests;
