//! Reprodução: thread de decodificação + callback do cpal ligados por um ring buffer sem lock.
//!
//! O callback nunca aloca nem bloqueia: só copia blocos de tamanho fixo do ring e lê
//! atômicos. Seek/stop/troca de arquivo incrementam uma "geração"; blocos de geração
//! antiga são descartados pelo callback, então a troca é imediata sem esvaziar o ring.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::PlaybackState;
use crate::decode::SourceDecoder;
use crate::devices::{self, Direction};
use crate::resample::StreamResampler;
use crate::stretch::TimeStretch;

const BLOCK_FRAMES: usize = 256;
const OUT_CHANNELS: usize = 2;
// Pouco áudio no ring: seek/velocidade respondem rápido, e a thread repõe a cada ~5 ms.
const RING_SECS: f64 = 0.2;
const REFILL_WAIT: Duration = Duration::from_millis(5);
const MIN_SPEED: f32 = 0.5;
const MAX_SPEED: f32 = 3.0;

struct Block {
    generation: u64,
    frames: usize,
    start_us: u64,
    end_us: u64,
    last: bool,
    data: [f32; BLOCK_FRAMES * OUT_CHANNELS],
}

struct Shared {
    generation: AtomicU64,
    playing: AtomicBool,
    ended: AtomicBool,
    position_us: AtomicU64,
    duration_us: AtomicU64,
    speed_bits: AtomicU32,
    stream_failed: AtomicBool,
    path: Mutex<Option<PathBuf>>,
}

impl Shared {
    fn speed(&self) -> f32 {
        f32::from_bits(self.speed_bits.load(Ordering::Relaxed))
    }

    fn set_path(&self, path: Option<PathBuf>) {
        *self.path.lock().unwrap_or_else(|e| e.into_inner()) = path;
    }
}

enum Command {
    Load {
        decoder: Box<SourceDecoder>,
        generation: u64,
    },
    Seek {
        position: Duration,
        generation: u64,
    },
    Stop,
    Shutdown,
}

/// Player único do aplicativo: toca um arquivo por vez no dispositivo de saída escolhido
/// ([`Player::with_device`]) ou no padrão ([`Player::new`]).
///
/// `Send + Sync`; pode ficar no estado compartilhado do app. Nenhum método bloqueia por mais
/// que um `Mutex` curto, exceto [`Player::play`], que abre o arquivo para validar o formato
/// (poucos ms num arquivo local).
pub struct Player {
    shared: Arc<Shared>,
    commands: Sender<Command>,
    worker: Option<JoinHandle<()>>,
}

impl Player {
    /// Abre o dispositivo de saída padrão. Falha (sem pânico) se não houver nenhum.
    pub fn new() -> Result<Self> {
        Self::with_device(None)
    }

    /// Abre a saída `id` (um [`crate::AudioDevice::id`]); `None` = padrão do sistema. Um id
    /// desconhecido ou inválido cai no padrão com um aviso no log. Se o dispositivo sumir
    /// depois, o próximo [`Player::play`] reabre o mesmo `id` (ou o padrão, se ele não voltou).
    /// Bloqueia enquanto o Windows abre o dispositivo (~0,1 s).
    pub fn with_device(id: Option<&str>) -> Result<Self> {
        let device = id.map(str::to_owned);
        let shared = Arc::new(Shared {
            generation: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            position_us: AtomicU64::new(0),
            duration_us: AtomicU64::new(0),
            speed_bits: AtomicU32::new(1.0f32.to_bits()),
            stream_failed: AtomicBool::new(false),
            path: Mutex::new(None),
        });
        let (commands, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let worker_shared = shared.clone();
        let worker = thread::Builder::new()
            .name("emberzap-player".into())
            .spawn(move || worker_main(worker_shared, device, rx, ready_tx))
            .context("criando thread do player")?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                shared,
                commands,
                worker: Some(worker),
            }),
            Ok(Err(e)) => {
                let _ = worker.join();
                Err(e)
            }
            Err(_) => {
                let _ = worker.join();
                Err(anyhow!(
                    "a thread de áudio terminou durante a inicialização"
                ))
            }
        }
    }

    /// Começa a tocar `path` do início, parando o que estava tocando.
    pub fn play(&self, path: &Path) -> Result<()> {
        let decoder = SourceDecoder::open(path)?;
        let duration = decoder.duration.unwrap_or_default();
        let generation = self.shared.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.shared.position_us.store(0, Ordering::Relaxed);
        self.shared
            .duration_us
            .store(duration.as_micros() as u64, Ordering::Relaxed);
        self.shared.ended.store(false, Ordering::Relaxed);
        self.shared.set_path(Some(path.to_path_buf()));
        self.shared.playing.store(true, Ordering::Release);
        self.send(Command::Load {
            decoder: Box::new(decoder),
            generation,
        })
    }

    /// Pausa/retoma. Depois do fim do arquivo, recomeça do início (como no WhatsApp).
    pub fn toggle_pause(&self) {
        if self
            .shared
            .path
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_none()
        {
            return;
        }
        if self.shared.ended.load(Ordering::Acquire) {
            if self.restart_at(Duration::ZERO).is_ok() {
                self.shared.playing.store(true, Ordering::Release);
            }
            return;
        }
        self.shared.playing.fetch_xor(true, Ordering::AcqRel);
    }

    /// Para e descarrega o arquivo (`state().path` volta a `None`).
    pub fn stop(&self) {
        self.shared.generation.fetch_add(1, Ordering::AcqRel);
        self.shared.playing.store(false, Ordering::Release);
        self.shared.ended.store(false, Ordering::Relaxed);
        self.shared.position_us.store(0, Ordering::Relaxed);
        self.shared.duration_us.store(0, Ordering::Relaxed);
        self.shared.set_path(None);
        let _ = self.send(Command::Stop);
    }

    /// Vai para `position` (limitado à duração). Mantém o estado de pausa.
    pub fn seek(&self, position: Duration) -> Result<()> {
        if self
            .shared
            .path
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_none()
        {
            bail!("nenhum áudio carregado");
        }
        let duration = Duration::from_micros(self.shared.duration_us.load(Ordering::Relaxed));
        let position = if duration.is_zero() {
            position
        } else {
            position.min(duration)
        };
        let was_ended = self.shared.ended.load(Ordering::Acquire);
        self.restart_at(position)?;
        if was_ended {
            // Arrastar a barra depois do fim prepara o áudio, mas não dá play sozinho.
            self.shared.playing.store(false, Ordering::Release);
        }
        Ok(())
    }

    fn restart_at(&self, position: Duration) -> Result<()> {
        let generation = self.shared.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.shared
            .position_us
            .store(position.as_micros() as u64, Ordering::Relaxed);
        self.shared.ended.store(false, Ordering::Release);
        self.send(Command::Seek {
            position,
            generation,
        })
    }

    /// Estado atual (só leituras atômicas e um lock curto do caminho).
    pub fn state(&self) -> PlaybackState {
        let path = self
            .shared
            .path
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let ended = self.shared.ended.load(Ordering::Acquire);
        let path_loaded = path.is_some();
        let position = if ended {
            Duration::ZERO
        } else {
            Duration::from_micros(self.shared.position_us.load(Ordering::Relaxed))
        };
        PlaybackState {
            playing: path.is_some() && !ended && self.shared.playing.load(Ordering::Acquire),
            path,
            position,
            duration: Duration::from_micros(self.shared.duration_us.load(Ordering::Relaxed)),
            speed: self.shared.speed(),
            ended: path_loaded && ended,
        }
    }

    /// Velocidade de reprodução sem alterar o tom (1.0, 1.5, 2.0...). Vale também para o
    /// próximo arquivo. Leva ~0,2 s para ser ouvida (o que já está no buffer).
    pub fn set_speed(&self, speed: f32) {
        let speed = if speed.is_finite() {
            speed.clamp(MIN_SPEED, MAX_SPEED)
        } else {
            1.0
        };
        self.shared
            .speed_bits
            .store(speed.to_bits(), Ordering::Relaxed);
    }

    fn send(&self, cmd: Command) -> Result<()> {
        self.commands
            .send(cmd)
            .map_err(|_| anyhow!("a thread de áudio parou"))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Thread de decodificação

struct Output {
    _stream: cpal::Stream,
    producer: Producer<Block>,
    rate: u32,
}

fn worker_main(
    shared: Arc<Shared>,
    device: Option<String>,
    rx: Receiver<Command>,
    ready: SyncSender<Result<()>>,
) {
    let device = device.as_deref();
    let mut output = match open_output(&shared, device) {
        Ok(o) => {
            let _ = ready.send(Ok(()));
            o
        }
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let mut track: Option<Track> = None;
    loop {
        loop {
            match rx.try_recv() {
                Ok(cmd) => {
                    if !handle(cmd, &shared, device, &mut output, &mut track) {
                        return;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        let active = match &mut track {
            Some(t) if !t.finished => {
                fill(t, &shared, &mut output.producer);
                !t.finished
            }
            _ => false,
        };
        let next = if active {
            match rx.recv_timeout(REFILL_WAIT) {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(cmd) => Some(cmd),
                Err(_) => return,
            }
        };
        if let Some(cmd) = next
            && !handle(cmd, &shared, device, &mut output, &mut track)
        {
            return;
        }
    }
}

/// Devolve `false` para encerrar a thread.
fn handle(
    cmd: Command,
    shared: &Arc<Shared>,
    device: Option<&str>,
    output: &mut Output,
    track: &mut Option<Track>,
) -> bool {
    match cmd {
        Command::Shutdown => return false,
        Command::Stop => *track = None,
        Command::Load {
            decoder,
            generation,
        } => {
            if shared.stream_failed.swap(false, Ordering::AcqRel) {
                // O dispositivo sumiu (fone desconectado etc.): tenta o escolhido de novo (pode
                // ter voltado) e, se ele não existir mais, o padrão atual.
                match open_output(shared, device) {
                    Ok(o) => *output = o,
                    Err(e) => {
                        log::error!("sem saída de áudio: {e:#}");
                        shared.stream_failed.store(true, Ordering::Release);
                        shared.playing.store(false, Ordering::Release);
                        *track = None;
                        return true;
                    }
                }
            }
            match Track::new(*decoder, generation, output.rate, shared.speed()) {
                Ok(t) => *track = Some(t),
                Err(e) => {
                    log::error!("não foi possível tocar: {e:#}");
                    shared.playing.store(false, Ordering::Release);
                    *track = None;
                }
            }
        }
        Command::Seek {
            position,
            generation,
        } => {
            if let Some(t) = track
                && let Err(e) = t.seek(position, generation)
            {
                log::error!("seek falhou: {e:#}");
                shared.playing.store(false, Ordering::Release);
                *track = None;
            }
        }
    }
    true
}

fn fill(track: &mut Track, shared: &Shared, producer: &mut Producer<Block>) {
    while producer.slots() > 0 && !track.finished {
        if track.generation != shared.generation.load(Ordering::Acquire) {
            // Um comando novo está a caminho; não adianta produzir blocos que serão jogados fora.
            return;
        }
        match track.next_block(shared) {
            Ok(block) => {
                if producer.push(block).is_err() {
                    return;
                }
            }
            Err(e) => {
                log::error!("erro decodificando: {e:#}");
                track.finished = true;
                shared.playing.store(false, Ordering::Release);
            }
        }
    }
}

/// Pipeline de um arquivo: decodifica -> estéreo -> velocidade (WSOLA) -> taxa do dispositivo.
struct Track {
    decoder: SourceDecoder,
    generation: u64,
    out_rate: u32,
    speed: f32,
    stretch: Option<TimeStretch>,
    resampler: StreamResampler,
    decoded: Vec<f32>,
    stereo: Vec<f32>,
    stretched: Vec<f32>,
    pending: Vec<f32>,
    anchor_secs: f64,
    anchor_frame: u64,
    emitted: u64,
    need_anchor: bool,
    eof: bool,
    finished: bool,
}

impl Track {
    fn new(decoder: SourceDecoder, generation: u64, out_rate: u32, speed: f32) -> Result<Self> {
        let resampler = StreamResampler::new(decoder.sample_rate, out_rate, OUT_CHANNELS)?;
        let stretch = make_stretch(decoder.sample_rate, speed);
        Ok(Self {
            decoder,
            generation,
            out_rate,
            speed,
            stretch,
            resampler,
            decoded: Vec::new(),
            stereo: Vec::new(),
            stretched: Vec::new(),
            pending: Vec::new(),
            anchor_secs: 0.0,
            anchor_frame: 0,
            emitted: 0,
            need_anchor: true,
            eof: false,
            finished: false,
        })
    }

    fn seek(&mut self, position: Duration, generation: u64) -> Result<()> {
        self.decoder.seek(position)?;
        self.generation = generation;
        if let Some(s) = &mut self.stretch {
            s.reset();
        }
        self.resampler.reset();
        self.pending.clear();
        self.anchor_secs = position.as_secs_f64();
        self.anchor_frame = self.emitted;
        self.need_anchor = true;
        self.eof = false;
        self.finished = false;
        Ok(())
    }

    fn position_at(&self, frame: u64) -> f64 {
        let speed = f64::from(self.speed);
        self.anchor_secs + (frame - self.anchor_frame) as f64 * speed / f64::from(self.out_rate)
    }

    fn apply_speed(&mut self, speed: f32) {
        if (speed - self.speed).abs() < f32::EPSILON {
            return;
        }
        self.anchor_secs = self.position_at(self.emitted);
        self.anchor_frame = self.emitted;
        self.speed = speed;
        match &mut self.stretch {
            Some(s) if (s.speed() - f64::from(speed)).abs() < 1e-6 => {}
            _ => self.stretch = make_stretch(self.decoder.sample_rate, speed),
        }
    }

    /// Produz o próximo bloco de áudio na taxa do dispositivo.
    fn next_block(&mut self, shared: &Shared) -> Result<Block> {
        self.apply_speed(shared.speed());
        while self.pending.len() < BLOCK_FRAMES * OUT_CHANNELS && !self.eof {
            self.pull()?;
        }
        let frames = (self.pending.len() / OUT_CHANNELS).min(BLOCK_FRAMES);
        let mut block = Block {
            generation: self.generation,
            frames,
            start_us: secs_to_us(self.position_at(self.emitted)),
            end_us: secs_to_us(self.position_at(self.emitted + frames as u64)),
            last: false,
            data: [0.0; BLOCK_FRAMES * OUT_CHANNELS],
        };
        block.data[..frames * OUT_CHANNELS].copy_from_slice(&self.pending[..frames * OUT_CHANNELS]);
        self.pending.drain(..frames * OUT_CHANNELS);
        self.emitted += frames as u64;
        if self.eof && self.pending.is_empty() {
            block.last = true;
            self.finished = true;
            if shared.duration_us.load(Ordering::Relaxed) == 0 {
                shared.duration_us.store(block.end_us, Ordering::Relaxed);
            }
        }
        Ok(block)
    }

    fn pull(&mut self) -> Result<()> {
        let Some(chunk) = self.decoder.next_chunk(&mut self.decoded)? else {
            self.eof = true;
            self.stretched.clear();
            if let Some(s) = &mut self.stretch {
                s.flush(&mut self.stretched);
            }
            self.resampler.process(&self.stretched, &mut self.pending)?;
            self.resampler.flush(&mut self.pending)?;
            return Ok(());
        };
        if self.need_anchor {
            // O primeiro trecho depois de abrir/seek diz onde o áudio realmente começa.
            self.anchor_secs = chunk.start_secs;
            self.anchor_frame = self.emitted;
            self.need_anchor = false;
        }
        to_stereo(&self.decoded, self.decoder.channels, &mut self.stereo);
        match &mut self.stretch {
            Some(s) => {
                self.stretched.clear();
                s.process(&self.stereo, &mut self.stretched);
                self.resampler.process(&self.stretched, &mut self.pending)?;
            }
            None => self.resampler.process(&self.stereo, &mut self.pending)?,
        }
        Ok(())
    }
}

fn make_stretch(rate: u32, speed: f32) -> Option<TimeStretch> {
    ((speed - 1.0).abs() > 0.01).then(|| TimeStretch::new(rate, OUT_CHANNELS, f64::from(speed)))
}

fn to_stereo(input: &[f32], channels: usize, out: &mut Vec<f32>) {
    out.clear();
    out.reserve(input.len() / channels.max(1) * 2);
    for frame in input.chunks_exact(channels.max(1)) {
        let l = frame[0];
        let r = if channels > 1 { frame[1] } else { l };
        out.push(l);
        out.push(r);
    }
}

fn secs_to_us(secs: f64) -> u64 {
    (secs.max(0.0) * 1_000_000.0) as u64
}

// ---------------------------------------------------------------------------------------------
// Dispositivo e callback

fn open_output(shared: &Arc<Shared>, device: Option<&str>) -> Result<Output> {
    devices::open_with_fallback(Direction::Output, device, |d| open_output_on(d, shared))
}

fn open_output_on(device: &cpal::Device, shared: &Arc<Shared>) -> Result<Output> {
    let supported = device
        .default_output_config()
        .context("consultando formato do dispositivo de saída")?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let rate = config.sample_rate;
    let capacity = ((f64::from(rate) * RING_SECS) / BLOCK_FRAMES as f64)
        .ceil()
        .max(8.0) as usize;
    let (producer, consumer) = RingBuffer::new(capacity);
    let cb = OutputCallback {
        consumer,
        current: None,
        offset: 0,
        shared: shared.clone(),
        channels: usize::from(config.channels).max(1),
    };
    let stream = match format {
        SampleFormat::F32 => build_output::<f32>(device, &config, cb, shared),
        SampleFormat::I16 => build_output::<i16>(device, &config, cb, shared),
        SampleFormat::I32 => build_output::<i32>(device, &config, cb, shared),
        SampleFormat::I24 => build_output::<cpal::I24>(device, &config, cb, shared),
        SampleFormat::U16 => build_output::<u16>(device, &config, cb, shared),
        SampleFormat::U8 => build_output::<u8>(device, &config, cb, shared),
        SampleFormat::I8 => build_output::<i8>(device, &config, cb, shared),
        SampleFormat::F64 => build_output::<f64>(device, &config, cb, shared),
        other => bail!("formato de amostra de saída não suportado: {other}"),
    }?;
    stream.play().context("iniciando stream de saída")?;
    Ok(Output {
        _stream: stream,
        producer,
        rate,
    })
}

fn build_output<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut cb: OutputCallback,
    shared: &Arc<Shared>,
) -> Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let err_shared = shared.clone();
    device
        .build_output_stream(
            *config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| cb.fill(data),
            move |err| {
                log::warn!("erro no stream de saída: {err}");
                if matches!(
                    err.kind(),
                    cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated
                ) {
                    err_shared.stream_failed.store(true, Ordering::Release);
                }
            },
            None,
        )
        .context("abrindo stream de saída")
}

struct OutputCallback {
    consumer: Consumer<Block>,
    current: Option<Block>,
    offset: usize,
    shared: Arc<Shared>,
    channels: usize,
}

impl OutputCallback {
    fn fill<T: Sample + FromSample<f32>>(&mut self, data: &mut [T]) {
        let generation = self.shared.generation.load(Ordering::Acquire);
        if self
            .current
            .as_ref()
            .is_some_and(|b| b.generation != generation)
        {
            self.current = None;
        }
        if !self.shared.playing.load(Ordering::Acquire) {
            data.fill(T::EQUILIBRIUM);
            self.drop_stale(generation);
            return;
        }
        let ch = self.channels;
        for frame in data.chunks_exact_mut(ch) {
            let (l, r) = self.next_frame(generation).unwrap_or((0.0, 0.0));
            if ch == 1 {
                frame[0] = T::from_sample(0.5 * (l + r));
            } else {
                frame[0] = T::from_sample(l);
                frame[1] = T::from_sample(r);
                for s in &mut frame[2..] {
                    *s = T::EQUILIBRIUM;
                }
            }
        }
        if let Some(b) = &self.current
            && b.frames > 0
        {
            let span = b.end_us.saturating_sub(b.start_us);
            let pos = b.start_us + span * self.offset as u64 / b.frames as u64;
            self.shared.position_us.store(pos, Ordering::Relaxed);
        }
    }

    fn drop_stale(&mut self, generation: u64) {
        while self
            .consumer
            .peek()
            .is_ok_and(|b| b.generation != generation)
        {
            let _ = self.consumer.pop();
        }
    }

    fn next_frame(&mut self, generation: u64) -> Option<(f32, f32)> {
        loop {
            if let Some(b) = &self.current {
                if self.offset < b.frames {
                    let i = self.offset * OUT_CHANNELS;
                    self.offset += 1;
                    return Some((b.data[i], b.data[i + 1]));
                }
                let last = b.last;
                self.current = None;
                if last {
                    self.shared.position_us.store(0, Ordering::Relaxed);
                    self.shared.ended.store(true, Ordering::Release);
                    self.shared.playing.store(false, Ordering::Release);
                    return None;
                }
            }
            match self.consumer.pop() {
                Ok(b) if b.generation == generation => {
                    self.offset = 0;
                    self.current = Some(b);
                }
                Ok(_) => {}
                Err(_) => return None,
            }
        }
    }
}

/// Áudio renderizado (estéreo entrelaçado) e (início, fim) em µs de cada bloco.
#[cfg(test)]
pub(crate) type Rendered = (Vec<f32>, Vec<(u64, u64)>);

#[cfg(test)]
pub(crate) fn render_offline(path: &Path, out_rate: u32, speed: f32) -> Result<Rendered> {
    // Roda o mesmo pipeline do player sem dispositivo, devolvendo áudio e (início, fim) de cada bloco.
    let shared = Shared {
        generation: AtomicU64::new(1),
        playing: AtomicBool::new(true),
        ended: AtomicBool::new(false),
        position_us: AtomicU64::new(0),
        duration_us: AtomicU64::new(0),
        speed_bits: AtomicU32::new(speed.to_bits()),
        stream_failed: AtomicBool::new(false),
        path: Mutex::new(None),
    };
    let decoder = SourceDecoder::open(path)?;
    let mut track = Track::new(decoder, 1, out_rate, speed)?;
    let mut audio = Vec::new();
    let mut spans = Vec::new();
    while !track.finished {
        let b = track.next_block(&shared)?;
        audio.extend_from_slice(&b.data[..b.frames * OUT_CHANNELS]);
        spans.push((b.start_us, b.end_us));
    }
    Ok((audio, spans))
}

#[cfg(test)]
pub(crate) fn seek_offline(path: &Path, position: Duration) -> Result<(f64, Vec<f32>)> {
    let shared = Shared {
        generation: AtomicU64::new(2),
        playing: AtomicBool::new(true),
        ended: AtomicBool::new(false),
        position_us: AtomicU64::new(0),
        duration_us: AtomicU64::new(0),
        speed_bits: AtomicU32::new(1.0f32.to_bits()),
        stream_failed: AtomicBool::new(false),
        path: Mutex::new(None),
    };
    let decoder = SourceDecoder::open(path)?;
    let mut track = Track::new(decoder, 1, 48_000, 1.0)?;
    let _ = track.next_block(&shared)?;
    track.seek(position, 2)?;
    let b = track.next_block(&shared)?;
    Ok((
        b.start_us as f64 / 1e6,
        b.data[..b.frames * OUT_CHANNELS].to_vec(),
    ))
}
