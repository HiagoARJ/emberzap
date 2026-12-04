//! Aviso sonoro de notificação, sintetizado aqui (não usamos os sons do WhatsApp).
//!
//! Cada toque abre um stream próprio numa thread curta: o [`crate::Player`] pode estar
//! tocando uma mensagem de voz em outro dispositivo, e o modo compartilhado do WASAPI mistura
//! os dois.

use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, StreamConfig};

use crate::devices::{self, Direction};

/// Qual aviso tocar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Mensagem numa conversa individual: par de notas subindo.
    Message,
    /// Mensagem de grupo: outro par, mais grave.
    Group,
    /// Botão "testar som" das configurações: uma nota só.
    Test,
}

/// Pico do aviso: bem abaixo de 0 dBFS para não assustar quem está de fone.
const PEAK: f32 = 0.3;
const ATTACK_SECS: f64 = 0.006;
// Um toque de harmônico deixa a nota menos "bipe de micro-ondas" sem mudar o tom percebido.
const HARMONIC: f64 = 0.12;
const POLL: Duration = Duration::from_millis(10);
// O callback termina de escrever antes de a placa tocar o último buffer; soltar o stream logo
// em seguida cortaria o fim do aviso.
const TAIL: Duration = Duration::from_millis(150);
const MAX_EXTRA_WAIT: Duration = Duration::from_secs(1);

struct Note {
    freq: f64,
    start: f64,
    len: f64,
}

fn notes(tone: Tone) -> &'static [Note] {
    match tone {
        // Mi5 -> Lá5 (quarta justa), a segunda nota começa antes de a primeira acabar.
        Tone::Message => &[
            Note {
                freq: 659.26,
                start: 0.0,
                len: 0.13,
            },
            Note {
                freq: 880.0,
                start: 0.10,
                len: 0.20,
            },
        ],
        // Sol4 -> Dó5: mesmo desenho, mais grave, para distinguir grupo de conversa.
        Tone::Group => &[
            Note {
                freq: 392.0,
                start: 0.0,
                len: 0.14,
            },
            Note {
                freq: 523.25,
                start: 0.11,
                len: 0.22,
            },
        ],
        Tone::Test => &[Note {
            freq: 783.99,
            start: 0.0,
            len: 0.26,
        }],
    }
}

/// PCM do aviso: mono, f32 em -1..1 (pico ≤ 0,35), na taxa `rate`. Começa e termina em zero
/// (envelope suave, sem estalo). `rate == 0` devolve vazio.
pub fn tone_samples(tone: Tone, rate: u32) -> Vec<f32> {
    if rate == 0 {
        return Vec::new();
    }
    let r = f64::from(rate);
    let notes = notes(tone);
    let total = notes.iter().map(|n| n.start + n.len).fold(0.0, f64::max);
    let mut out = vec![0f32; (total * r).ceil() as usize];
    for note in notes {
        let first = (note.start * r).round() as usize;
        let count = (note.len * r) as usize;
        for i in 0..count {
            let Some(slot) = out.get_mut(first + i) else {
                break;
            };
            let t = i as f64 / r;
            let attack = (t / ATTACK_SECS).min(1.0) * std::f64::consts::FRAC_PI_2;
            // Queda quadrática: chega a zero com derivada zero no fim da nota (sem estalo).
            let decay = (1.0 - i as f64 / count as f64).powi(2);
            let phase = TAU * note.freq * t;
            let wave = phase.sin() + HARMONIC * (2.0 * phase).sin();
            *slot += (attack.sin().powi(2) * decay * wave) as f32;
        }
    }
    // As notas se sobrepõem; normalizar pelo pico real garante o teto sem depender do desenho.
    let peak = out.iter().fold(0f32, |m, v| m.max(v.abs()));
    if peak > 0.0 {
        let gain = PEAK / peak;
        for s in &mut out {
            *s *= gain;
        }
    }
    out
}

/// Toca o aviso em `device` (um [`crate::AudioDevice::id`]; `None` = padrão) numa thread
/// própria e volta na hora: abrir o dispositivo leva ~150 ms e não pode travar a UI. Erros
/// de dispositivo só vão para o log; o `Err` daqui é apenas falha ao criar a thread.
pub fn play_tone(device: Option<&str>, tone: Tone) -> Result<()> {
    let device = device.map(str::to_owned);
    thread::Builder::new()
        .name("emberzap-tone".into())
        .spawn(move || {
            if let Err(e) = play_blocking(device.as_deref(), tone) {
                log::warn!("não foi possível tocar o aviso sonoro: {e:#}");
            }
        })
        .context("criando thread do aviso sonoro")?;
    Ok(())
}

/// Toca e espera o fim (bloqueia ~0,5 s). Usado pela thread de [`play_tone`].
pub(crate) fn play_blocking(device: Option<&str>, tone: Tone) -> Result<()> {
    let done = Arc::new(AtomicBool::new(false));
    let (stream, duration) =
        devices::open_with_fallback(Direction::Output, device, |d| open_tone(d, tone, &done))?;
    let deadline = Instant::now() + duration + MAX_EXTRA_WAIT;
    while !done.load(Ordering::Acquire) && Instant::now() < deadline {
        thread::sleep(POLL);
    }
    thread::sleep(TAIL);
    drop(stream);
    Ok(())
}

fn open_tone(
    device: &cpal::Device,
    tone: Tone,
    done: &Arc<AtomicBool>,
) -> Result<(cpal::Stream, Duration)> {
    let supported = device
        .default_output_config()
        .context("consultando formato do dispositivo de saída")?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let samples = tone_samples(tone, config.sample_rate);
    if samples.is_empty() {
        bail!("dispositivo de saída informou taxa de amostragem 0");
    }
    let duration = Duration::from_secs_f64(samples.len() as f64 / f64::from(config.sample_rate));
    let cb = ToneCallback {
        samples,
        pos: 0,
        channels: usize::from(config.channels).max(1),
        done: done.clone(),
    };
    let stream = match format {
        SampleFormat::F32 => build_tone::<f32>(device, &config, cb),
        SampleFormat::I16 => build_tone::<i16>(device, &config, cb),
        SampleFormat::I32 => build_tone::<i32>(device, &config, cb),
        SampleFormat::I24 => build_tone::<cpal::I24>(device, &config, cb),
        SampleFormat::U16 => build_tone::<u16>(device, &config, cb),
        SampleFormat::U8 => build_tone::<u8>(device, &config, cb),
        SampleFormat::I8 => build_tone::<i8>(device, &config, cb),
        SampleFormat::F64 => build_tone::<f64>(device, &config, cb),
        other => bail!("formato de amostra de saída não suportado: {other}"),
    }?;
    stream.play().context("iniciando stream do aviso sonoro")?;
    Ok((stream, duration))
}

fn build_tone<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut cb: ToneCallback,
) -> Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream(
            *config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| cb.fill(data),
            |err| log::warn!("erro no stream do aviso sonoro: {err}"),
            None,
        )
        .context("abrindo stream do aviso sonoro")
}

struct ToneCallback {
    samples: Vec<f32>,
    pos: usize,
    channels: usize,
    done: Arc<AtomicBool>,
}

impl ToneCallback {
    fn fill<T: Sample + FromSample<f32>>(&mut self, data: &mut [T]) {
        for frame in data.chunks_exact_mut(self.channels) {
            let s = self.samples.get(self.pos).copied().unwrap_or(0.0);
            self.pos = self.pos.saturating_add(1);
            // Mono repetido em todos os canais: o aviso soa no centro em qualquer layout.
            frame.fill(T::from_sample(s));
        }
        if self.pos >= self.samples.len() {
            self.done.store(true, Ordering::Release);
        }
    }
}
