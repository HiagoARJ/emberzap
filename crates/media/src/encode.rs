//! Codificação de mensagem de voz: PCM mono 48 kHz -> Opus -> Ogg (RFC 7845).

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use anyhow::{Context, Result, bail};
use opus_pure::{Application, MAX_PACKET_BYTES, OggOpusWriter, OpusEncoder, OpusHead, Signal};

use crate::waveform::WaveformBuilder;
use crate::{VOICE_MIME, VoiceNote};

pub(crate) const VOICE_RATE: u32 = 48_000;
const FRAME: usize = 960; // 20 ms a 48 kHz
// Voz em SILK/híbrido; 32 kb/s fica transparente para fala e ~240 KB por minuto.
const BITRATE: i32 = 32_000;

/// Codifica em fluxo; os pacotes ficam em memória até `write` (uma nota de voz é pequena).
pub(crate) struct VoiceEncoder {
    encoder: OpusEncoder,
    head: OpusHead,
    frame: Vec<f32>,
    packet: Vec<u8>,
    packets: Vec<Vec<u8>>,
    total_samples: u64,
    waveform: WaveformBuilder,
}

/// Resultado da codificação, pronto para ser gravado em disco.
pub(crate) struct EncodedVoice {
    head: OpusHead,
    packets: Vec<Vec<u8>>,
    total_samples: u64,
    waveform: [u8; 64],
}

impl VoiceEncoder {
    pub(crate) fn new() -> Result<Self> {
        let mut encoder = OpusEncoder::new(VOICE_RATE as i32, 1, Application::Voip)
            .context("criando codificador Opus")?;
        encoder.bitrate_bps = BITRATE;
        encoder.signal_type = Some(Signal::Voice);
        let head = OpusHead::for_encoder(&encoder, VOICE_RATE);
        Ok(Self {
            encoder,
            head,
            frame: Vec::with_capacity(FRAME),
            packet: vec![0u8; MAX_PACKET_BYTES],
            packets: Vec::new(),
            total_samples: 0,
            waveform: WaveformBuilder::new(VOICE_RATE, 1),
        })
    }

    /// Acrescenta amostras mono a 48 kHz.
    pub(crate) fn push(&mut self, samples: &[f32]) -> Result<()> {
        self.total_samples += samples.len() as u64;
        self.waveform.push(samples);
        let mut rest = samples;
        while !rest.is_empty() {
            let take = (FRAME - self.frame.len()).min(rest.len());
            self.frame.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.frame.len() == FRAME {
                self.encode_frame()?;
            }
        }
        Ok(())
    }

    fn encode_frame(&mut self) -> Result<()> {
        let n = self
            .encoder
            .encode(&self.frame, FRAME, &mut self.packet)
            .context("codificando quadro Opus")?;
        self.packets.push(self.packet[..n].to_vec());
        self.frame.clear();
        Ok(())
    }

    /// Empurra silêncio para tirar do codificador o atraso (pre-skip) e fecha o último quadro.
    pub(crate) fn finish(mut self) -> Result<EncodedVoice> {
        let mut flush = usize::from(self.head.pre_skip);
        while flush > 0 || !self.frame.is_empty() {
            let room = FRAME - self.frame.len();
            let take = if flush > 0 { room.min(flush) } else { room };
            self.frame.resize(self.frame.len() + take, 0.0);
            flush = flush.saturating_sub(take);
            if self.frame.len() == FRAME {
                self.encode_frame()?;
            }
        }
        Ok(EncodedVoice {
            head: self.head,
            packets: self.packets,
            total_samples: self.total_samples,
            waveform: self.waveform.finish(),
        })
    }
}

impl EncodedVoice {
    pub(crate) fn duration_secs_f64(&self) -> f64 {
        self.total_samples as f64 / f64::from(VOICE_RATE)
    }

    /// Escreve o arquivo .ogg; o granule final marca exatamente onde o áudio acaba.
    pub(crate) fn write(self, out: &Path) -> Result<VoiceNote> {
        if self.total_samples == 0 || self.packets.is_empty() {
            bail!("gravação vazia");
        }
        let duration_secs = self.duration_secs_f64();
        let Self {
            head,
            packets,
            total_samples,
            waveform,
        } = self;
        let result = (|| -> Result<()> {
            let file = File::create(out).with_context(|| format!("criando {}", out.display()))?;
            let final_granule = u64::from(head.pre_skip) + total_samples;
            let mut writer =
                OggOpusWriter::new(BufWriter::new(file), head).context("iniciando Ogg")?;
            let last = packets.len() - 1;
            for (i, packet) in packets.iter().enumerate() {
                if i == last {
                    let granule = u64::try_from(writer.granule()).unwrap_or(0);
                    let dur = final_granule.saturating_sub(granule);
                    writer
                        .write_packet_with_duration(packet, u32::try_from(dur).unwrap_or(u32::MAX))
                        .context("escrevendo pacote final")?;
                } else {
                    writer.write_packet(packet).context("escrevendo pacote")?;
                }
            }
            let mut sink = writer.finish().context("finalizando Ogg")?;
            std::io::Write::flush(&mut sink).context("gravando arquivo")?;
            Ok(())
        })();
        if let Err(e) = result {
            let _ = std::fs::remove_file(out);
            return Err(e);
        }
        Ok(VoiceNote {
            path: out.to_path_buf(),
            duration_secs: crate::whole_seconds(duration_secs),
            waveform,
            mime: VOICE_MIME,
        })
    }
}

/// Clipe de som para figurinha: decodifica `input` (áudio ou o som de um vídeo: ogg, mp3,
/// m4a/mp4, wav, flac…), junta os canais, corta em `max` e grava em `out` como Ogg/Opus mono
/// 48 kHz, o formato que o WhatsApp toca.
pub(crate) fn encode_clip(input: &Path, out: &Path, max: std::time::Duration) -> Result<VoiceNote> {
    let mut decoder = crate::decode::SourceDecoder::open(input)?;
    let (rate, channels) = (decoder.sample_rate, decoder.channels);
    let limit = (max.as_secs_f64() * f64::from(rate)) as usize;
    let mut mono = Vec::new();
    let mut chunk = Vec::new();
    while mono.len() < limit && decoder.next_chunk(&mut chunk)?.is_some() {
        for frame in chunk.chunks_exact(channels) {
            mono.push(frame.iter().sum::<f32>() / channels as f32);
        }
    }
    mono.truncate(limit);
    if mono.is_empty() {
        bail!("o arquivo não tem som");
    }
    let samples = if rate == VOICE_RATE {
        mono
    } else {
        crate::resample::resample_all(&mono, rate, VOICE_RATE, 1)?
    };
    let mut enc = VoiceEncoder::new()?;
    enc.push(&samples)?;
    enc.finish()?.write(out)
}

/// Codifica um buffer mono 48 kHz inteiro direto para arquivo (testes e ferramentas).
#[cfg(test)]
pub(crate) fn encode_voice(samples: &[f32], out: &Path) -> Result<VoiceNote> {
    let mut enc = VoiceEncoder::new()?;
    enc.push(samples)?;
    enc.finish()?.write(out)
}
