//! Player e gravador de voz do app, e o evento `audio://state`.
//!
//! - O `Player` abre o dispositivo de saída (~175 ms), então nasce numa thread no arranque e
//!   os comandos esperam por ele se chegarem antes.
//! - `Recorder::start` abre o microfone (~0,1 s): roda em `spawn_blocking`, nunca na thread
//!   principal. Um `voice_stop` que chegue durante a abertura cancela a gravação.
//! - Uma única thread emite `audio://state` a cada 100 ms enquanto algo toca ou grava, e
//!   termina sozinha quando nada acontece (com um último estado, para a interface ver o fim).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use ferrozap_media::{Player, Recorder};
use tauri::{AppHandle, Emitter, Manager};

use crate::dto::{AudioEvent, PlaybackState};
use crate::state::{AppState, lock};

pub const AUDIO_EVENT: &str = "audio://state";
const TICK: Duration = Duration::from_millis(100);

enum Rec {
    Idle,
    /// Microfone abrindo; `cancel` = pediram para parar antes de abrir.
    Starting {
        cancel: bool,
    },
    Recording(Recorder),
}

pub struct Audio {
    /// Preenchido uma vez no arranque; `None` dentro do `Mutex` = sem saída de áudio. O
    /// `Mutex` permite trocar o player quando o dispositivo de saída muda nas configurações.
    player: OnceLock<Mutex<Option<Player>>>,
    rec: Mutex<Rec>,
    ticking: AtomicBool,
}

impl Default for Audio {
    fn default() -> Self {
        Self {
            player: OnceLock::new(),
            rec: Mutex::new(Rec::Idle),
            ticking: AtomicBool::new(false),
        }
    }
}

impl Audio {
    /// Abre a saída de áudio (a escolhida nas configurações) numa thread à parte.
    pub fn init_player(app: &AppHandle) {
        let app = app.clone();
        let _ = std::thread::Builder::new()
            .name("ferrozap-audio-init".into())
            .spawn(move || {
                let state = app.state::<AppState>();
                let device = state.settings().output_device;
                let player = Player::with_device(device.as_deref())
                    .map_err(|err| log::warn!("sem saída de áudio: {err:#}"))
                    .ok();
                let _ = state.audio.player.set(Mutex::new(player));
            });
    }

    /// Troca o dispositivo de saída: abre o novo player numa thread (~0,2 s) e só então
    /// substitui o atual; se o novo não abrir, o atual continua.
    pub fn set_output(&self, app: &AppHandle, device: Option<String>) {
        let app = app.clone();
        let _ = std::thread::Builder::new()
            .name("ferrozap-audio-output".into())
            .spawn(move || {
                let player = match Player::with_device(device.as_deref()) {
                    Ok(player) => player,
                    Err(err) => {
                        log::warn!("saída de áudio escolhida não abriu: {err:#}");
                        return;
                    }
                };
                let state = app.state::<AppState>();
                let old = lock(state.audio.player.wait()).replace(player);
                if let Some(old) = old {
                    old.stop();
                }
                // O player antigo é solto aqui, fora do lock (o drop espera a thread dele).
                state.audio.after_change(&app);
            });
    }

    /// Roda `f` no player, esperando-o nos primeiros ~200 ms do app.
    fn with_player<R>(&self, f: impl FnOnce(&Player) -> R) -> Result<R, String> {
        lock(self.player.wait())
            .as_ref()
            .map(f)
            .ok_or_else(|| "Nenhuma saída de áudio disponível.".to_owned())
    }

    /// Estado atual sem esperar o player abrir.
    fn snapshot(&self) -> Option<ferrozap_media::PlaybackState> {
        self.player
            .get()
            .and_then(|slot| lock(slot).as_ref().map(Player::state))
    }

    pub fn play(&self, app: &AppHandle, path: &Path) -> Result<(), String> {
        self.with_player(|player| player.play(path))?
            .map_err(|err| format!("Não deu para tocar o áudio: {err:#}"))?;
        self.after_change(app);
        Ok(())
    }

    pub fn toggle(&self, app: &AppHandle) -> Result<(), String> {
        self.with_player(Player::toggle_pause)?;
        self.after_change(app);
        Ok(())
    }

    pub fn stop(&self, app: &AppHandle) -> Result<(), String> {
        self.with_player(Player::stop)?;
        self.after_change(app);
        Ok(())
    }

    pub fn seek(&self, app: &AppHandle, position_ms: u64) -> Result<(), String> {
        self.with_player(|player| player.seek(Duration::from_millis(position_ms)))?
            .map_err(|err| format!("Não deu para avançar o áudio: {err:#}"))?;
        self.after_change(app);
        Ok(())
    }

    pub fn set_speed(&self, app: &AppHandle, speed: f32) -> Result<(), String> {
        if !speed.is_finite() {
            return Err("Velocidade inválida.".into());
        }
        self.with_player(|player| player.set_speed(speed.clamp(0.5, 3.0)))?;
        self.after_change(app);
        Ok(())
    }

    pub fn state(&self) -> Result<PlaybackState, String> {
        Ok(playback(&self.with_player(Player::state)?))
    }

    /// Avisa a interface na hora (sem esperar o próximo tique) e liga o tique se preciso.
    fn after_change(&self, app: &AppHandle) {
        if let Some(snapshot) = self.snapshot() {
            let _ = app.emit(
                AUDIO_EVENT,
                AudioEvent::Playback {
                    state: playback(&snapshot),
                },
            );
        }
        self.ensure_ticking(app);
    }

    /// Bloqueia ~0,1 s: chame em `spawn_blocking`. Usa o microfone das configurações.
    pub fn start_recording(&self, app: &AppHandle) -> Result<(), String> {
        let device = app.state::<AppState>().settings().input_device;
        {
            let mut rec = lock(&self.rec);
            if !matches!(*rec, Rec::Idle) {
                return Err("Já existe uma gravação em andamento.".into());
            }
            *rec = Rec::Starting { cancel: false };
        }
        let started = Recorder::start_on(device.as_deref());
        let mut rec = lock(&self.rec);
        let cancel = matches!(*rec, Rec::Starting { cancel: true });
        match started {
            Ok(recorder) if cancel => {
                recorder.cancel();
                *rec = Rec::Idle;
                Ok(())
            }
            Ok(recorder) => {
                *rec = Rec::Recording(recorder);
                drop(rec);
                self.ensure_ticking(app);
                Ok(())
            }
            Err(err) => {
                *rec = Rec::Idle;
                Err(format!("Não deu para abrir o microfone: {err:#}"))
            }
        }
    }

    /// Para a gravação. Com `out`, grava o arquivo (Ogg/Opus) e devolve a nota; sem ele,
    /// descarta. Parar enquanto o microfone ainda abre cancela e devolve `None`.
    pub fn stop_recording(
        &self,
        out: Option<&Path>,
    ) -> Result<Option<ferrozap_media::VoiceNote>, String> {
        let mut rec = lock(&self.rec);
        match &*rec {
            Rec::Idle => return Ok(None),
            Rec::Starting { .. } => {
                *rec = Rec::Starting { cancel: true };
                return Ok(None);
            }
            Rec::Recording(_) => {}
        }
        let current = std::mem::replace(&mut *rec, Rec::Idle);
        drop(rec);
        match current {
            Rec::Idle | Rec::Starting { .. } => Ok(None),
            Rec::Recording(recorder) => match out {
                Some(out) => recorder
                    .finish(out)
                    .map(Some)
                    .map_err(|err| format!("Não deu para salvar a gravação: {err:#}")),
                None => {
                    recorder.cancel();
                    Ok(None)
                }
            },
        }
    }

    pub fn shutdown(&self) {
        if let Rec::Recording(recorder) = std::mem::replace(&mut *lock(&self.rec), Rec::Idle) {
            recorder.cancel();
        }
        if let Some(slot) = self.player.get()
            && let Some(player) = lock(slot).as_ref()
        {
            player.stop();
        }
    }

    fn recording(&self) -> Option<AudioEvent> {
        match &*lock(&self.rec) {
            Rec::Recording(recorder) => Some(AudioEvent::Recording {
                level: recorder.level(),
                elapsed_ms: recorder.elapsed().as_millis() as u64,
            }),
            _ => None,
        }
    }

    fn ensure_ticking(&self, app: &AppHandle) {
        if self.ticking.swap(true, Ordering::SeqCst) {
            return;
        }
        let app = app.clone();
        let spawned = std::thread::Builder::new()
            .name("ferrozap-audio-tick".into())
            .spawn(move || tick_loop(&app));
        if let Err(err) = spawned {
            log::warn!("sem thread de estado do áudio: {err}");
            self.ticking.store(false, Ordering::SeqCst);
        }
    }
}

fn tick_loop(app: &AppHandle) {
    let state = app.state::<AppState>();
    let audio = &state.audio;
    loop {
        std::thread::sleep(TICK);
        let playing = match audio.snapshot() {
            Some(snapshot) => {
                let playing = snapshot.playing;
                if playing {
                    let _ = app.emit(
                        AUDIO_EVENT,
                        AudioEvent::Playback {
                            state: playback(&snapshot),
                        },
                    );
                }
                playing
            }
            _ => false,
        };
        let recording = audio.recording();
        if let Some(event) = &recording {
            let _ = app.emit(AUDIO_EVENT, event.clone());
        }
        if state.quitting.load(Ordering::SeqCst) {
            audio.ticking.store(false, Ordering::SeqCst);
            return;
        }
        if playing || recording.is_some() {
            continue;
        }
        // Nada acontecendo: último estado (o fim do áudio) e encerra.
        if let Some(snapshot) = audio.snapshot() {
            let _ = app.emit(
                AUDIO_EVENT,
                AudioEvent::Playback {
                    state: playback(&snapshot),
                },
            );
        }
        audio.ticking.store(false, Ordering::SeqCst);
        // Algo recomeçou entre a checagem e o `store`: quem recomeçou viu `ticking = true` e
        // não criou outra thread, então esta continua (se ninguém a reassumiu antes).
        let resumed = audio.snapshot().is_some_and(|s| s.playing) || audio.recording().is_some();
        if !resumed || audio.ticking.swap(true, Ordering::SeqCst) {
            return;
        }
    }
}

pub fn playback(state: &ferrozap_media::PlaybackState) -> PlaybackState {
    PlaybackState {
        path: state
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        position_ms: state.position.as_millis() as u64,
        duration_ms: state.duration.as_millis() as u64,
        playing: state.playing,
        speed: state.speed,
        ended: state.ended,
    }
}
