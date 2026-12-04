//! Gravação do microfone (escolhido ou padrão) para mensagem de voz (Ogg/Opus mono 48 kHz).
//!
//! O callback do cpal só faz downmix para mono, mede o pico e empurra amostras num ring
//! sem lock. Uma thread própria reamostra para 48 kHz e codifica em Opus enquanto se grava,
//! então `finish` só fecha o último quadro e escreve o arquivo.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::VoiceNote;
use crate::devices::{self, Direction};
use crate::encode::{EncodedVoice, VOICE_RATE, VoiceEncoder};
use crate::resample::StreamResampler;

// Folga de 2 s: a thread de codificação pode atrasar (disco, CPU) sem perder áudio.
const RING_SECS: u32 = 2;
const DRAIN_EVERY: Duration = Duration::from_millis(20);
// Decaimento do medidor por callback (~10 ms): a barra cai suave em vez de piscar.
const LEVEL_DECAY: f32 = 0.85;
// Faixa útil do medidor: -50 dBFS (silêncio de sala) até 0 dBFS.
const LEVEL_FLOOR_DB: f32 = -50.0;

struct RecShared {
    capturing: AtomicBool,
    peak_bits: AtomicU32,
    frames: AtomicU64,
    dropped: AtomicU64,
    rate: AtomicU32,
}

enum Control {
    Finish,
    Cancel,
}

/// Uma gravação em andamento. Soltar (`drop`) equivale a [`Recorder::cancel`].
pub struct Recorder {
    shared: Arc<RecShared>,
    control: Sender<Control>,
    result: Receiver<Result<EncodedVoice>>,
}

impl Recorder {
    /// Começa a gravar do microfone padrão; erro se não houver microfone ou o acesso for
    /// negado. **Bloqueia enquanto o Windows abre o dispositivo (~0,1 s medido)**: na UI,
    /// chame numa thread à parte (veja o README).
    pub fn start() -> Result<Self> {
        Self::start_on(None)
    }

    /// Como [`Recorder::start`], mas no microfone `id` (um [`crate::AudioDevice::id`]);
    /// `None` = padrão do sistema. Um id desconhecido ou inválido cai no padrão com um aviso
    /// no log. Também bloqueia enquanto o dispositivo abre.
    pub fn start_on(id: Option<&str>) -> Result<Self> {
        let device = id.map(str::to_owned);
        let shared = Arc::new(RecShared {
            capturing: AtomicBool::new(true),
            peak_bits: AtomicU32::new(0),
            frames: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            rate: AtomicU32::new(VOICE_RATE),
        });
        let (control, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (result_tx, result) = mpsc::sync_channel(1);
        let worker_shared = shared.clone();
        thread::Builder::new()
            .name("emberzap-recorder".into())
            .spawn(move || recorder_main(worker_shared, device, rx, ready_tx, result_tx))
            .context("criando thread de gravação")?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                shared,
                control,
                result,
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(anyhow!(
                "a thread de gravação terminou durante a inicialização"
            )),
        }
    }

    /// Nível do microfone em 0..1 (escala em dB), para animar a interface.
    pub fn level(&self) -> f32 {
        let peak = f32::from_bits(self.shared.peak_bits.load(Ordering::Relaxed));
        if peak <= 1e-6 {
            return 0.0;
        }
        let db = 20.0 * peak.log10();
        ((db - LEVEL_FLOOR_DB) / -LEVEL_FLOOR_DB).clamp(0.0, 1.0)
    }

    /// Tempo gravado até agora, contado em amostras recebidas do microfone (é exatamente a
    /// duração que o arquivo terá; o Windows entrega as primeiras ~0,1–0,2 s com atraso).
    pub fn elapsed(&self) -> Duration {
        let frames = self.shared.frames.load(Ordering::Relaxed);
        let rate = self.shared.rate.load(Ordering::Relaxed).max(1);
        Duration::from_secs_f64(frames as f64 / f64::from(rate))
    }

    /// Para de gravar e escreve `out` como Ogg/Opus mono 48 kHz. Rápido (poucos ms): o áudio
    /// já foi codificado durante a gravação e o fechamento do dispositivo acontece depois,
    /// na thread de gravação. Falha se nada foi gravado.
    pub fn finish(self, out: &Path) -> Result<VoiceNote> {
        self.shared.capturing.store(false, Ordering::Release);
        let _ = self.control.send(Control::Finish);
        let encoded = self
            .result
            .recv()
            .map_err(|_| anyhow!("a thread de gravação terminou sem resultado"))??;
        let dropped = self.shared.dropped.load(Ordering::Relaxed);
        if dropped > 0 {
            log::warn!("{dropped} amostras do microfone perdidas (thread de gravação atrasada)");
        }
        encoded.write(out)
    }

    /// Descarta a gravação (não bloqueia).
    pub fn cancel(self) {
        drop(self);
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        // Depois de `finish` o canal já foi consumido; enviar de novo é inofensivo.
        self.shared.capturing.store(false, Ordering::Release);
        let _ = self.control.send(Control::Cancel);
    }
}

fn recorder_main(
    shared: Arc<RecShared>,
    device: Option<String>,
    rx: Receiver<Control>,
    ready: SyncSender<Result<()>>,
    result: SyncSender<Result<EncodedVoice>>,
) {
    let setup = open_input(&shared, device.as_deref()).and_then(|(stream, consumer, rate)| {
        let processor = CaptureProcessor::new(rate)?;
        Ok((stream, consumer, processor))
    });
    let (stream, mut consumer, processor) = match setup {
        Ok(v) => {
            let _ = ready.send(Ok(()));
            v
        }
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    match capture_loop(&rx, &mut consumer, processor) {
        Ok(Some(encoded)) => {
            let _ = result.send(Ok(encoded));
        }
        Ok(None) => {}
        Err(e) => {
            let _ = result.send(Err(e));
        }
    }
    // Fechar o stream WASAPI leva ~0,1–0,2 s; acontece aqui, fora do caminho de `finish`.
    drop(stream);
}

fn capture_loop(
    rx: &Receiver<Control>,
    consumer: &mut Consumer<f32>,
    mut processor: CaptureProcessor,
) -> Result<Option<EncodedVoice>> {
    let mut buf = Vec::with_capacity(VOICE_RATE as usize);
    loop {
        drain(consumer, &mut buf);
        processor.push(&buf)?;
        match rx.recv_timeout(DRAIN_EVERY) {
            Ok(Control::Finish) => break,
            Ok(Control::Cancel) | Err(RecvTimeoutError::Disconnected) => return Ok(None),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    // `capturing` já é falso: o callback parou de empurrar; pega o que sobrou no ring.
    drain(consumer, &mut buf);
    processor.push(&buf)?;
    processor.finish().map(Some)
}

fn drain(consumer: &mut Consumer<f32>, buf: &mut Vec<f32>) {
    buf.clear();
    while let Ok(s) = consumer.pop() {
        buf.push(s);
    }
}

/// Mono na taxa do microfone -> 48 kHz -> Opus. Separado do cpal para ser testável.
pub(crate) struct CaptureProcessor {
    resampler: StreamResampler,
    encoder: VoiceEncoder,
    scratch: Vec<f32>,
}

impl CaptureProcessor {
    pub(crate) fn new(input_rate: u32) -> Result<Self> {
        Ok(Self {
            resampler: StreamResampler::new(input_rate, VOICE_RATE, 1)?,
            encoder: VoiceEncoder::new()?,
            scratch: Vec::new(),
        })
    }

    pub(crate) fn push(&mut self, mono: &[f32]) -> Result<()> {
        if mono.is_empty() {
            return Ok(());
        }
        self.scratch.clear();
        self.resampler.process(mono, &mut self.scratch)?;
        self.encoder.push(&self.scratch)
    }

    pub(crate) fn finish(mut self) -> Result<EncodedVoice> {
        self.scratch.clear();
        self.resampler.flush(&mut self.scratch)?;
        self.encoder.push(&self.scratch)?;
        self.encoder.finish()
    }
}

type InputParts = (cpal::Stream, Consumer<f32>, u32);

fn open_input(shared: &Arc<RecShared>, device: Option<&str>) -> Result<InputParts> {
    devices::open_with_fallback(Direction::Input, device, |d| open_input_on(d, shared))
}

fn open_input_on(device: &cpal::Device, shared: &Arc<RecShared>) -> Result<InputParts> {
    let supported = device
        .default_input_config()
        .context("consultando formato do microfone")?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let rate = config.sample_rate;
    if rate == 0 {
        bail!("microfone informou taxa de amostragem 0");
    }
    shared.rate.store(rate, Ordering::Relaxed);
    let (producer, consumer) = RingBuffer::new((rate * RING_SECS) as usize);
    let cb = InputCallback {
        producer,
        shared: shared.clone(),
        channels: usize::from(config.channels).max(1),
    };
    let stream = match format {
        SampleFormat::F32 => build_input::<f32>(device, &config, cb),
        SampleFormat::I16 => build_input::<i16>(device, &config, cb),
        SampleFormat::I32 => build_input::<i32>(device, &config, cb),
        SampleFormat::I24 => build_input::<cpal::I24>(device, &config, cb),
        SampleFormat::U16 => build_input::<u16>(device, &config, cb),
        SampleFormat::U8 => build_input::<u8>(device, &config, cb),
        SampleFormat::I8 => build_input::<i8>(device, &config, cb),
        SampleFormat::F64 => build_input::<f64>(device, &config, cb),
        other => bail!("formato de amostra do microfone não suportado: {other}"),
    }?;
    stream.play().context("iniciando captura do microfone")?;
    Ok((stream, consumer, rate))
}

fn build_input<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut cb: InputCallback,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    device
        .build_input_stream(
            *config,
            move |data: &[T], _: &cpal::InputCallbackInfo| cb.on_data(data),
            |err| log::warn!("erro no stream do microfone: {err}"),
            None,
        )
        .context("abrindo stream do microfone")
}

struct InputCallback {
    producer: Producer<f32>,
    shared: Arc<RecShared>,
    channels: usize,
}

impl InputCallback {
    fn on_data<T>(&mut self, data: &[T])
    where
        T: Sample,
        f32: FromSample<T>,
    {
        if !self.shared.capturing.load(Ordering::Acquire) {
            return;
        }
        let ch = self.channels;
        let mut peak = 0f32;
        let mut frames = 0u64;
        let mut dropped = 0u64;
        for frame in data.chunks_exact(ch) {
            let mono = frame.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / ch as f32;
            peak = peak.max(mono.abs());
            frames += 1;
            if self.producer.push(mono).is_err() {
                dropped += 1;
            }
        }
        self.shared.frames.fetch_add(frames, Ordering::Relaxed);
        if dropped > 0 {
            self.shared.dropped.fetch_add(dropped, Ordering::Relaxed);
        }
        let old = f32::from_bits(self.shared.peak_bits.load(Ordering::Relaxed));
        let level = peak.max(old * LEVEL_DECAY);
        self.shared
            .peak_bits
            .store(level.to_bits(), Ordering::Relaxed);
    }
}
