//! Áudio de ligação: microfone escolhido → quadros de 60 ms em 16 kHz mono (o que o WhatsApp
//! usa) e quadros recebidos → saída escolhida.
//!
//! Os callbacks do cpal só copiam amostras entre o dispositivo e rings sem lock (nada de
//! alocação, lock ou canal ali). Uma thread própria faz o resto a cada 10 ms: reamostra o
//! microfone para 16 kHz e entrega quadros de 960 amostras, e reamostra o que chegou da rede
//! para a taxa da saída. Não há cancelamento de eco: com alto-falante a outra pessoa pode se
//! ouvir de volta; com fone funciona bem.
//!
//! Trocar de dispositivo no meio da ligação ([`CallAudio::set_devices`]) abre o novo antes de
//! fechar o antigo, na mesma thread de áudio: a ligação continua, com um corte curto (o tempo
//! de o Windows abrir e fechar os streams, ~0,1–0,3 s, mais o que estava na fila da saída
//! antiga e os 120 ms até a nova começar a tocar).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError, TrySendError};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::devices::{self, Direction};
use crate::resample::StreamResampler;

/// Taxa do áudio de ligação do WhatsApp.
pub const CALL_RATE: u32 = 16_000;
/// Amostras por quadro (60 ms a 16 kHz); a biblioteca descarta quadros de outro tamanho.
pub const CALL_FRAME_SAMPLES: usize = 960;

const TICK: Duration = Duration::from_millis(10);
// Quadros recebidos esperando a thread de áudio: ~0,5 s. Acima disso é atraso, não folga.
const PLAYOUT_QUEUE: usize = 8;
// A saída só começa (e recomeça depois de faltar áudio) com 120 ms guardados: um pacote
// atrasado custa um silêncio curto em vez de picotar a cada quadro.
const PRIME_SECS: f64 = 0.12;
// Mais que isso na fila da saída vira atraso perceptível na conversa; descarta o excedente.
const MAX_QUEUED_SECS: f64 = 0.3;

struct Shared {
    stop: AtomicBool,
    mic_dropped: AtomicU64,
    underruns: AtomicU64,
}

/// Microfone e saída de uma ligação, abertos enquanto o valor existir.
pub struct CallAudio {
    shared: Arc<Shared>,
    playout: SyncSender<Vec<i16>>,
    switch: Sender<Devices>,
}

/// Microfone e saída (`AudioDevice::id`; `None` = padrão do sistema).
type Devices = (Option<String>, Option<String>);

/// Entrada dos quadros recebidos da rede (16 kHz mono, de qualquer tamanho). Barato de clonar.
#[derive(Clone)]
pub struct CallPlayout(SyncSender<Vec<i16>>);

impl CallPlayout {
    /// Nunca bloqueia: se a fila está cheia (a thread de áudio atrasou) o quadro é descartado,
    /// como a própria ligação faz com pacotes atrasados. `false` se o áudio já fechou.
    pub fn push(&self, frame: Vec<i16>) -> bool {
        match self.0.try_send(frame) {
            Ok(()) | Err(TrySendError::Full(_)) => true,
            Err(TrySendError::Disconnected(_)) => false,
        }
    }
}

impl CallAudio {
    /// Abre o microfone `input` e a saída `output` (`AudioDevice::id`; `None` ou desconhecido =
    /// padrão do sistema) e passa a chamar `on_frame` com cada quadro de 960 amostras do
    /// microfone, numa thread de áudio própria (não no callback do dispositivo).
    ///
    /// **Bloqueia enquanto o Windows abre os dispositivos (~0,1–0,3 s).**
    pub fn start(
        input: Option<&str>,
        output: Option<&str>,
        on_frame: impl FnMut(Vec<i16>) + Send + 'static,
    ) -> Result<Self> {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            mic_dropped: AtomicU64::new(0),
            underruns: AtomicU64::new(0),
        });
        let (playout, playout_rx) = mpsc::sync_channel(PLAYOUT_QUEUE);
        let (switch, switch_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let devices = (input.map(str::to_owned), output.map(str::to_owned));
        let worker = shared.clone();
        let channels = Channels {
            playout: playout_rx,
            switch: switch_rx,
            ready: ready_tx,
        };
        thread::Builder::new()
            .name("ferrozap-call-audio".into())
            .spawn(move || audio_main(&worker, devices, channels, on_frame))
            .context("criando a thread de áudio da ligação")?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                shared,
                playout,
                switch,
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(anyhow!(
                "a thread de áudio da ligação terminou durante a inicialização"
            )),
        }
    }

    /// Para entregar à tarefa que recebe o áudio da rede.
    pub fn playout(&self) -> CallPlayout {
        CallPlayout(self.playout.clone())
    }

    /// Passa a usar estes dispositivos sem encerrar a ligação; só o que mudou é reaberto.
    /// Não bloqueia: a troca acontece na thread de áudio. Se o novo não abrir, fica o atual.
    pub fn set_devices(&self, input: Option<&str>, output: Option<&str>) {
        let _ = self
            .switch
            .send((input.map(str::to_owned), output.map(str::to_owned)));
    }
}

impl Drop for CallAudio {
    fn drop(&mut self) {
        // A thread fecha os dispositivos sozinha (fechar o WASAPI leva ~0,1–0,2 s).
        self.shared.stop.store(true, Ordering::Release);
    }
}

struct Channels {
    playout: Receiver<Vec<i16>>,
    switch: Receiver<Devices>,
    ready: SyncSender<Result<()>>,
}

fn open_mic(id: Option<&str>) -> Result<Mic> {
    devices::open_with_fallback(Direction::Input, id, open_input_on)
}

fn open_speaker(id: Option<&str>, shared: &Arc<Shared>) -> Result<Speaker> {
    devices::open_with_fallback(Direction::Output, id, |d| open_output_on(d, shared))
}

fn audio_main(
    shared: &Arc<Shared>,
    (mut input, mut output): Devices,
    channels: Channels,
    mut on_frame: impl FnMut(Vec<i16>),
) {
    let Channels {
        playout,
        switch,
        ready,
    } = channels;
    let setup = (|| {
        let mic = open_mic(input.as_deref())?;
        let speaker = open_speaker(output.as_deref(), shared)?;
        let pipeline = Pipeline::new(mic.rate, speaker.rate)?;
        Ok((mic, speaker, pipeline))
    })();
    let (mut mic, mut speaker, mut pipeline) = match setup {
        Ok(parts) => {
            let _ = ready.send(Ok(()));
            parts
        }
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let mut captured = Vec::with_capacity(mic.rate as usize / 10);
    let mut incoming = Vec::new();
    while !shared.stop.load(Ordering::Acquire) {
        // Várias trocas seguidas (o usuário passeando pelo menu): só a última importa.
        if let Some((new_input, new_output)) = switch.try_iter().last() {
            if new_input != input {
                match open_mic(new_input.as_deref()).and_then(|new| {
                    pipeline.set_mic_rate(new.rate)?;
                    Ok(new)
                }) {
                    // O antigo fecha aqui, depois de o novo já estar capturando.
                    Ok(new) => {
                        mic = new;
                        input = new_input;
                        log::info!("ligação: microfone trocado");
                    }
                    Err(e) => log::warn!("ligação: microfone novo não abriu ({e:#})"),
                }
            }
            if new_output != output {
                match open_speaker(new_output.as_deref(), shared).and_then(|new| {
                    pipeline.set_speaker_rate(new.rate)?;
                    Ok(new)
                }) {
                    Ok(new) => {
                        speaker = new;
                        output = new_output;
                        log::info!("ligação: saída de áudio trocada");
                    }
                    Err(e) => log::warn!("ligação: saída nova não abriu ({e:#})"),
                }
            }
        }
        captured.clear();
        while let Ok(s) = mic.consumer.pop() {
            captured.push(s);
        }
        if let Err(e) = pipeline.capture(&captured, &mut on_frame) {
            log::warn!("áudio da ligação (microfone): {e:#}");
            break;
        }
        loop {
            match playout.try_recv() {
                Ok(frame) => incoming.push(frame),
                Err(TryRecvError::Empty) => break,
                // A ligação soltou a entrada de áudio: acabou.
                Err(TryRecvError::Disconnected) => {
                    shared.stop.store(true, Ordering::Release);
                    break;
                }
            }
        }
        for frame in incoming.drain(..) {
            if let Err(e) = pipeline.play(&frame, &mut speaker.producer) {
                log::warn!("áudio da ligação (saída): {e:#}");
            }
        }
        thread::sleep(TICK);
    }
    let dropped = shared.mic_dropped.load(Ordering::Relaxed);
    let underruns = shared.underruns.load(Ordering::Relaxed);
    log::info!(
        "áudio da ligação encerrado ({dropped} amostras do microfone perdidas, {underruns} faltas na saída)"
    );
    drop(mic.stream);
    drop(speaker.stream);
}

/// Conversões de taxa e montagem de quadros, separada do cpal para ser testável.
pub(crate) struct Pipeline {
    mic: StreamResampler,
    mic_16k: Vec<f32>,
    speaker: StreamResampler,
    speaker_scratch: Vec<f32>,
    pcm_scratch: Vec<f32>,
    max_queued: usize,
}

impl Pipeline {
    pub(crate) fn new(mic_rate: u32, speaker_rate: u32) -> Result<Self> {
        Ok(Self {
            mic: StreamResampler::new(mic_rate, CALL_RATE, 1)?,
            mic_16k: Vec::with_capacity(CALL_FRAME_SAMPLES * 4),
            speaker: StreamResampler::new(CALL_RATE, speaker_rate, 1)?,
            speaker_scratch: Vec::with_capacity(speaker_rate as usize / 10),
            pcm_scratch: Vec::with_capacity(CALL_FRAME_SAMPLES * 2),
            max_queued: (f64::from(speaker_rate) * MAX_QUEUED_SECS) as usize,
        })
    }

    /// Microfone novo com outra taxa. O que já está em 16 kHz continua valendo.
    pub(crate) fn set_mic_rate(&mut self, rate: u32) -> Result<()> {
        self.mic = StreamResampler::new(rate, CALL_RATE, 1)?;
        Ok(())
    }

    /// Saída nova com outra taxa.
    pub(crate) fn set_speaker_rate(&mut self, rate: u32) -> Result<()> {
        self.speaker = StreamResampler::new(CALL_RATE, rate, 1)?;
        self.max_queued = (f64::from(rate) * MAX_QUEUED_SECS) as usize;
        Ok(())
    }

    /// Microfone (mono, taxa do dispositivo) → quadros completos de 960 amostras a 16 kHz.
    pub(crate) fn capture(
        &mut self,
        mono: &[f32],
        on_frame: &mut impl FnMut(Vec<i16>),
    ) -> Result<()> {
        if mono.is_empty() {
            return Ok(());
        }
        self.mic.process(mono, &mut self.mic_16k)?;
        let whole = self.mic_16k.len() / CALL_FRAME_SAMPLES * CALL_FRAME_SAMPLES;
        for chunk in self.mic_16k[..whole].as_chunks::<CALL_FRAME_SAMPLES>().0 {
            on_frame(chunk.iter().map(|&s| i16::from_sample(s)).collect());
        }
        self.mic_16k.drain(..whole);
        Ok(())
    }

    /// Quadro recebido (16 kHz) → amostras na taxa da saída, no ring do callback. Descarta o
    /// quadro se a saída já tem atraso demais guardado.
    pub(crate) fn play(&mut self, frame: &[i16], out: &mut Producer<f32>) -> Result<()> {
        self.pcm_scratch.clear();
        self.pcm_scratch
            .extend(frame.iter().map(|&s| f32::from_sample(s)));
        self.speaker_scratch.clear();
        self.speaker
            .process(&self.pcm_scratch, &mut self.speaker_scratch)?;
        let queued = out.buffer().capacity() - out.slots();
        if queued > self.max_queued || out.slots() < self.speaker_scratch.len() {
            return Ok(());
        }
        for &s in &self.speaker_scratch {
            if out.push(s).is_err() {
                break;
            }
        }
        Ok(())
    }
}

struct Mic {
    stream: cpal::Stream,
    consumer: Consumer<f32>,
    rate: u32,
}

struct Speaker {
    stream: cpal::Stream,
    producer: Producer<f32>,
    rate: u32,
}

fn open_input_on(device: &cpal::Device) -> Result<Mic> {
    let supported = device
        .default_input_config()
        .context("consultando formato do microfone")?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let rate = config.sample_rate;
    if rate == 0 {
        bail!("microfone informou taxa de amostragem 0");
    }
    let (producer, consumer) = RingBuffer::new(rate as usize);
    let cb = MicCallback {
        producer,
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
    Ok(Mic {
        stream,
        consumer,
        rate,
    })
}

fn build_input<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut cb: MicCallback,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    device
        .build_input_stream(
            *config,
            move |data: &[T], _: &cpal::InputCallbackInfo| cb.on_data(data),
            |err| log::warn!("erro no microfone da ligação: {err}"),
            None,
        )
        .context("abrindo o microfone")
}

struct MicCallback {
    producer: Producer<f32>,
    channels: usize,
}

impl MicCallback {
    fn on_data<T>(&mut self, data: &[T])
    where
        T: Sample,
        f32: FromSample<T>,
    {
        for frame in data.chunks_exact(self.channels) {
            let mono =
                frame.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / self.channels as f32;
            // Ring cheio = a thread de áudio parou de ler; perder amostras é o certo aqui.
            let _ = self.producer.push(mono);
        }
    }
}

fn open_output_on(device: &cpal::Device, shared: &Arc<Shared>) -> Result<Speaker> {
    let supported = device
        .default_output_config()
        .context("consultando formato da saída de áudio")?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let rate = config.sample_rate;
    if rate == 0 {
        bail!("saída de áudio informou taxa de amostragem 0");
    }
    let (producer, consumer) = RingBuffer::new(rate as usize);
    let cb = SpeakerCallback {
        consumer,
        channels: usize::from(config.channels).max(1),
        prime: (f64::from(rate) * PRIME_SECS) as usize,
        primed: false,
        shared: shared.clone(),
    };
    let stream = match format {
        SampleFormat::F32 => build_output::<f32>(device, &config, cb),
        SampleFormat::I16 => build_output::<i16>(device, &config, cb),
        SampleFormat::I32 => build_output::<i32>(device, &config, cb),
        SampleFormat::I24 => build_output::<cpal::I24>(device, &config, cb),
        SampleFormat::U16 => build_output::<u16>(device, &config, cb),
        SampleFormat::U8 => build_output::<u8>(device, &config, cb),
        SampleFormat::I8 => build_output::<i8>(device, &config, cb),
        SampleFormat::F64 => build_output::<f64>(device, &config, cb),
        other => bail!("formato de amostra de saída não suportado: {other}"),
    }?;
    stream.play().context("iniciando a saída de áudio")?;
    Ok(Speaker {
        stream,
        producer,
        rate,
    })
}

fn build_output<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut cb: SpeakerCallback,
) -> Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
{
    device
        .build_output_stream(
            *config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| cb.fill(data),
            |err| log::warn!("erro na saída de áudio da ligação: {err}"),
            None,
        )
        .context("abrindo a saída de áudio")
}

struct SpeakerCallback {
    consumer: Consumer<f32>,
    channels: usize,
    prime: usize,
    primed: bool,
    shared: Arc<Shared>,
}

impl SpeakerCallback {
    fn fill<T: Sample + FromSample<f32>>(&mut self, data: &mut [T]) {
        if !self.primed && self.consumer.slots() >= self.prime {
            self.primed = true;
        }
        for frame in data.chunks_exact_mut(self.channels) {
            let sample = if self.primed {
                match self.consumer.pop() {
                    Ok(s) => s,
                    Err(_) => {
                        self.primed = false;
                        self.shared.underruns.fetch_add(1, Ordering::Relaxed);
                        0.0
                    }
                }
            } else {
                0.0
            };
            frame.fill(T::from_sample(sample));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_emits_whole_16k_frames() {
        let mut pipeline = Pipeline::new(48_000, 48_000).expect("pipeline");
        let mut frames = Vec::new();
        // 0,5 s a 48 kHz em pedaços irregulares, como o callback entrega.
        let tone: Vec<f32> = (0..24_000)
            .map(|i| 0.25 * (i as f32 * 0.05).sin())
            .collect();
        for chunk in tone.chunks(441) {
            pipeline
                .capture(chunk, &mut |f| frames.push(f))
                .expect("captura");
        }
        assert!(frames.iter().all(|f| f.len() == CALL_FRAME_SAMPLES));
        // 8000 amostras a 16 kHz menos o atraso do filtro: pelo menos 7 quadros completos.
        assert!(frames.len() >= 7, "{} quadros", frames.len());
        assert!(frames.iter().flatten().any(|&s| s != 0));
    }

    #[test]
    fn switching_device_rates_keeps_frames_flowing() {
        let mut pipeline = Pipeline::new(48_000, 48_000).expect("pipeline");
        let mut frames = Vec::new();
        let tone = |rate: usize| -> Vec<f32> {
            (0..rate / 2)
                .map(|i| 0.25 * (i as f32 * 0.05).sin())
                .collect()
        };
        for chunk in tone(48_000).chunks(480) {
            pipeline
                .capture(chunk, &mut |f| frames.push(f))
                .expect("captura");
        }
        let before = frames.len();
        // Fone USB a 44,1 kHz no lugar do microfone de 48 kHz, no meio da ligação.
        pipeline.set_mic_rate(44_100).expect("troca");
        for chunk in tone(44_100).chunks(441) {
            pipeline
                .capture(chunk, &mut |f| frames.push(f))
                .expect("captura");
        }
        assert!(frames.iter().all(|f| f.len() == CALL_FRAME_SAMPLES));
        assert!(frames.len() >= before + 7, "{before} -> {}", frames.len());

        pipeline.set_speaker_rate(44_100).expect("troca");
        let (mut producer, consumer) = RingBuffer::<f32>::new(44_100);
        pipeline
            .play(&[1000i16; CALL_FRAME_SAMPLES], &mut producer)
            .expect("toca");
        // 960 amostras a 16 kHz = 60 ms = ~2646 a 44,1 kHz (menos o atraso inicial do filtro).
        assert!(consumer.slots() <= 2_646, "{}", consumer.slots());
    }

    #[test]
    fn playout_resamples_and_caps_latency() {
        let mut pipeline = Pipeline::new(16_000, 48_000).expect("pipeline");
        let (mut producer, consumer) = RingBuffer::<f32>::new(48_000);
        let frame = vec![1000i16; CALL_FRAME_SAMPLES];
        for _ in 0..20 {
            pipeline.play(&frame, &mut producer).expect("toca");
        }
        let queued = consumer.slots();
        assert!(queued > 0);
        // Limite de ~0,3 s (mais um quadro reamostrado que pode ter entrado no limite).
        assert!(
            queued <= 14_400 + 2 * 2_880 + 2_048,
            "{queued} amostras na fila"
        );
    }
}
