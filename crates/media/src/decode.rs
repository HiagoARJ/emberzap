//! Decodificação de arquivos (Ogg/Opus, mp3, m4a/aac, ogg/vorbis, flac, wav) via symphonia.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Duration as TbDuration, Time, TimeBase, Timestamp};

/// RFC 7845 §4.6: decodificar ~80 ms antes do alvo para o Opus "aquecer" e não estalar.
const SEEK_PREROLL_SECS: f64 = 0.08;

fn codecs() -> &'static CodecRegistry {
    static REGISTRY: OnceLock<CodecRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut registry = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut registry);
        // Fallback: se um dia o symphonia trouxer Opus próprio, ele tem prioridade.
        registry.register_audio_decoder_at_tier::<symphonia_opus::OpusDecoder>(Tier::Fallback);
        registry
    })
}

/// Arquivo visto a partir do fim das etiquetas ID3v2 do começo. O probe do symphonia só
/// procura o formato no primeiro 1 MB, e mp3 com capa embutida passa disso só na etiqueta.
struct SkipId3 {
    file: File,
    start: u64,
    len: u64,
}

impl SkipId3 {
    fn open(mut file: File) -> std::io::Result<Self> {
        let total = file.metadata()?.len();
        let mut start = 0u64;
        loop {
            let mut header = [0u8; 10];
            file.seek(SeekFrom::Start(start))?;
            if file.read_exact(&mut header).is_err() || &header[..3] != b"ID3" {
                break;
            }
            let size = header[6..10]
                .iter()
                .fold(0u64, |n, &b| (n << 7) | u64::from(b & 0x7f));
            let footer = if header[5] & 0x10 != 0 { 10 } else { 0 };
            let next = start + 10 + size + footer;
            if next >= total {
                break;
            }
            start = next;
        }
        file.seek(SeekFrom::Start(start))?;
        Ok(Self {
            file,
            start,
            len: total - start,
        })
    }
}

impl Read for SkipId3 {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.file.read(buf)
    }
}

impl Seek for SkipId3 {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let target = match pos {
            SeekFrom::Start(n) => SeekFrom::Start(self.start + n),
            other => other,
        };
        let at = self.file.seek(target)?;
        if at < self.start {
            self.file.seek(SeekFrom::Start(self.start))?;
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "seek antes do início",
            ));
        }
        Ok(at - self.start)
    }
}

impl MediaSource for SkipId3 {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.len)
    }
}

/// Um trecho decodificado: PCM entrelaçado em `out` e o instante (s) do primeiro quadro.
pub(crate) struct Chunk {
    pub start_secs: f64,
}

pub(crate) struct SourceDecoder {
    path: PathBuf,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    pub sample_rate: u32,
    pub channels: usize,
    /// Duração declarada pelo contêiner, se houver.
    pub duration: Option<Duration>,
    pub mime: &'static str,
    // Atraso do encoder (pre-skip) em unidades do timebase. O demuxer Ogg do symphonia só o
    // anota na faixa para Opus, sem marcar os pacotes; descontamos aqui.
    ts_offset: u64,
    scratch: Vec<f32>,
    skip_until: Option<f64>,
    // Relógio de reserva para contêineres sem timestamps.
    next_secs: f64,
}

impl SourceDecoder {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("abrindo {}", path.display()))?;
        let source = SkipId3::open(file).with_context(|| format!("lendo {}", path.display()))?;
        let mss = MediaSourceStream::new(Box::new(source), MediaSourceStreamOptions::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| anyhow!("formato de áudio não reconhecido ({}): {e}", path.display()))?;

        let track = format
            .default_track(TrackType::Audio)
            .or_else(|| format.first_track(TrackType::Audio))
            .ok_or_else(|| anyhow!("{} não tem faixa de áudio", path.display()))?;
        let Some(CodecParameters::Audio(params)) = &track.codec_params else {
            bail!("{}: faixa de áudio sem parâmetros de codec", path.display());
        };
        let track_id = track.id;
        let time_base = track.time_base;
        let ts_offset = if params.codec == CODEC_ID_OPUS {
            u64::from(track.delay.unwrap_or(0))
        } else {
            0
        };
        let duration = match (time_base, track.duration) {
            (Some(tb), Some(d)) => tb
                .calc_duration(d.saturating_sub(TbDuration::new(ts_offset)))
                .map(time_to_duration),
            _ => None,
        };
        let mime = guess_mime(
            format.format_info().short_name,
            params.codec == CODEC_ID_OPUS,
        );
        // Sem gapless no decoder: o corte de atraso/preenchimento é feito aqui, igual para
        // todos os codecs (o decoder Opus não corta sozinho).
        let opts = AudioDecoderOptions::default().gapless(false);
        let decoder = codecs()
            .make_audio_decoder(params, &opts)
            .map_err(|e| anyhow!("codec não suportado em {}: {e}", path.display()))?;
        let out_params = decoder.codec_params();
        let sample_rate = out_params
            .sample_rate
            .or(params.sample_rate)
            .ok_or_else(|| anyhow!("taxa de amostragem desconhecida"))?;
        let channels = out_params
            .channels
            .as_ref()
            .or(params.channels.as_ref())
            .map(|c| c.count())
            .unwrap_or(1)
            .max(1);

        Ok(Self {
            path: path.to_path_buf(),
            format,
            decoder,
            track_id,
            time_base,
            sample_rate,
            channels,
            duration,
            mime,
            ts_offset,
            scratch: Vec::new(),
            skip_until: None,
            next_secs: 0.0,
        })
    }

    fn ts_to_secs(&self, ts: Timestamp) -> Option<f64> {
        self.time_base
            .and_then(|tb| tb.calc_time(ts))
            .map(|t| t.as_secs_f64())
    }

    fn offset_secs(&self) -> f64 {
        if self.ts_offset == 0 {
            return 0.0;
        }
        self.ts_to_secs(Timestamp::new(self.ts_offset as i64))
            .unwrap_or(0.0)
    }

    fn tb_to_frames(&self, dur: u64) -> usize {
        match self.time_base {
            Some(tb) => {
                let num =
                    u128::from(dur) * u128::from(tb.numer.get()) * u128::from(self.sample_rate);
                (num / u128::from(tb.denom.get())) as usize
            }
            None => 0,
        }
    }

    /// Decodifica o próximo trecho útil para `out` (substitui o conteúdo). `None` no fim.
    pub(crate) fn next_chunk(&mut self, out: &mut Vec<f32>) -> Result<Option<Chunk>> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return Ok(None),
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(None);
                }
                Err(SymError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(e) => return Err(anyhow!("lendo {}: {e}", self.path.display())),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let decoded = match self.decoder.decode(&packet) {
                Ok(buf) => buf,
                Err(SymError::DecodeError(msg)) => {
                    log::warn!(
                        "pacote corrompido ignorado em {}: {msg}",
                        self.path.display()
                    );
                    continue;
                }
                Err(SymError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(e) => return Err(anyhow!("decodificando {}: {e}", self.path.display())),
            };
            let frames = decoded.frames();
            if frames == 0 {
                continue;
            }
            let spec_rate = decoded.spec().rate();
            let spec_channels = decoded.spec().channels().count().max(1);
            if spec_rate != self.sample_rate || spec_channels != self.channels {
                bail!(
                    "{}: formato mudou no meio do arquivo ({} Hz/{} ch)",
                    self.path.display(),
                    spec_rate,
                    spec_channels
                );
            }
            decoded.copy_to_vec_interleaved::<f32>(&mut self.scratch);

            let trim_start = self.tb_to_frames(packet.trim_start.get()).min(frames);
            let trim_end = self
                .tb_to_frames(packet.trim_end.get())
                .min(frames - trim_start);
            let valid = frames - trim_start - trim_end;
            if valid == 0 {
                continue;
            }
            let rate = f64::from(self.sample_rate);
            let start_secs = self
                .ts_to_secs(packet.pts)
                .map(|s| s + trim_start as f64 / rate - self.offset_secs())
                .unwrap_or(self.next_secs);
            // Tudo antes de t=0 é atraso do encoder; depois de um seek, tudo antes do alvo.
            let floor = self.skip_until.unwrap_or(0.0).max(0.0);
            let skip = ((floor - start_secs) * rate).round();
            let skip = if skip > 0.0 { skip as usize } else { 0 };
            if skip >= valid {
                self.next_secs = start_secs + valid as f64 / rate;
                continue;
            }
            let first = trim_start + skip;
            let start = start_secs + skip as f64 / rate;
            self.skip_until = None;
            let last = trim_start + valid;
            out.clear();
            out.extend_from_slice(&self.scratch[first * self.channels..last * self.channels]);
            self.next_secs = start + (last - first) as f64 / f64::from(self.sample_rate);
            return Ok(Some(Chunk { start_secs: start }));
        }
    }

    /// Posiciona o decodificador em `position` com precisão de quadro.
    pub(crate) fn seek(&mut self, position: Duration) -> Result<()> {
        let target = position.as_secs_f64();
        let preroll = (target - SEEK_PREROLL_SECS).max(0.0);
        let time = Time::try_from_secs_f64(preroll).unwrap_or(Time::ZERO);
        let to = match self.time_base.and_then(|tb| tb.calc_timestamp(time)) {
            // Os timestamps do contêiner incluem o pre-skip; o alvo também precisa incluir.
            Some(ts) => SeekTo::Timestamp {
                ts: Timestamp::new(ts.get().saturating_add(self.ts_offset as i64)),
                track_id: self.track_id,
            },
            None => SeekTo::Time {
                time,
                track_id: Some(self.track_id),
            },
        };
        let res = self.format.seek(SeekMode::Accurate, to);
        match res {
            Ok(_) => self.decoder.reset(),
            Err(e) => {
                // Contêiner sem índice: reabre e descarta até o alvo (ok para notas de voz).
                log::debug!(
                    "seek nativo falhou ({e}); reabrindo {}",
                    self.path.display()
                );
                let reopened = Self::open(&self.path)?;
                *self = reopened;
            }
        }
        self.next_secs = preroll;
        self.skip_until = (target > 0.0).then_some(target);
        Ok(())
    }
}

fn time_to_duration(t: Time) -> Duration {
    Duration::from_secs_f64(t.as_secs_f64().max(0.0))
}

fn guess_mime(format: &str, opus: bool) -> &'static str {
    match format {
        "ogg" if opus => crate::VOICE_MIME,
        "ogg" => "audio/ogg",
        "mp3" | "mp2" | "mp1" => "audio/mpeg",
        "isomp4" => "audio/mp4",
        "aac" => "audio/aac",
        "wave" => "audio/wav",
        "flac" => "audio/flac",
        "matroska" => "audio/webm",
        _ => "application/octet-stream",
    }
}
