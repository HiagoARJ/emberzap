# emberzap-media

Áudio do EmberZap: tocar mensagens de voz/áudio recebidas e gravar mensagens de voz
("ptt") no formato do WhatsApp — **Ogg/Opus, mono, 48 kHz**, `audio/ogg; codecs=opus`.

Tudo em Rust puro, compila no Windows/MSVC sem CMake, pkg-config ou libopus:

| Parte | Crate | Por quê |
|---|---|---|
| E/S de áudio | `cpal` 0.18 (WASAPI) | padrão do ecossistema; sem dependência nativa extra |
| Demux/decodificação | `symphonia` 0.6 (ogg, mp4/m4a, mp3, aac, vorbis, flac, wav, mkv) | Rust puro, com seek |
| Decodificar Opus | `symphonia-opus` 0.1 | decoder Opus Rust puro para o symphonia 0.6 (passa nos vetores da RFC 8251) |
| Codificar Opus + Ogg | `opus-pure` 0.2 | encoder Opus e mux Ogg (RFC 7845) Rust puro, sem `build.rs` |
| Reamostragem | `rubato` 5 (`Fft`) | microfone 44,1 kHz → 48 kHz; arquivo → taxa do dispositivo |
| Ring buffer | `rtrb` | SPSC sem lock entre threads e callbacks de áudio |

O `rodio` ficou de fora: a versão atual ainda usa o symphonia 0.5, que não tem Opus.

## API

```rust
pub struct Player;                                     // um por app; Send + Sync
impl Player {
    pub fn new() -> anyhow::Result<Self>;              // Err se não há saída de áudio
    pub fn play(&self, path: &Path) -> anyhow::Result<()>;  // para o anterior
    pub fn toggle_pause(&self);                        // depois do fim, recomeça do início
    pub fn stop(&self);                                // descarrega (state().path = None)
    pub fn seek(&self, position: Duration) -> anyhow::Result<()>;
    pub fn state(&self) -> PlaybackState;
    pub fn set_speed(&self, speed: f32);               // 0,5–3,0; mantém o tom (WSOLA)
}
pub struct PlaybackState {
    pub path: Option<PathBuf>, pub position: Duration, pub duration: Duration,
    pub playing: bool, pub speed: f32,
}

pub struct Recorder;                                   // Send; drop = cancel
impl Recorder {
    pub fn start() -> anyhow::Result<Self>;            // microfone padrão
    pub fn level(&self) -> f32;                        // 0..1 (escala em dB, -50..0 dBFS)
    pub fn elapsed(&self) -> Duration;                 // = duração que o arquivo terá
    pub fn finish(self, out: &Path) -> anyhow::Result<VoiceNote>;
    pub fn cancel(self);
}
pub struct VoiceNote { pub path: PathBuf, pub duration_secs: u32, pub waveform: [u8; 64], pub mime: &'static str }

pub fn probe(path: &Path) -> anyhow::Result<AudioInfo>; // duração exata + waveform + mime
pub struct AudioInfo { pub duration: Duration, pub duration_secs: u32, pub waveform: [u8; 64],
                       pub mime: &'static str, pub sample_rate: u32, pub channels: usize }

pub const VOICE_MIME: &str = "audio/ogg; codecs=opus";
pub const SPEEDS: [f32; 3] = [1.0, 1.5, 2.0];
```

`VoiceNote`/`AudioInfo` já trazem o que vai no `AudioMessage`: `seconds` = `duration_secs`,
`waveform` = 64 bytes 0–100 (RMS por trecho normalizado pelo pico), `mimetype` = `mime`.

### Custo de cada chamada (medido neste notebook, Windows 11)

| Chamada | Custo | Onde chamar |
|---|---|---|
| `Player::new` | ~175 ms (abre o dispositivo) | uma vez, na inicialização |
| `Player::play` | ~0,5 ms (abre e identifica o arquivo) | UI |
| `toggle_pause`/`seek`/`stop`/`set_speed`/`state` | atômicos + `Mutex` curto | UI, a cada quadro |
| `Recorder::start` | ~45–130 ms (abre o microfone) | **thread à parte** |
| `level`/`elapsed` | atômicos | UI, a cada quadro |
| `Recorder::finish` | ~2–4 ms (áudio já codificado durante a gravação) | UI |
| `probe` | decodifica o arquivo inteiro | thread à parte |

Os callbacks de áudio nunca alocam nem bloqueiam: só copiam de/para ring buffers sem lock e
leem atômicos. Decodificação, velocidade, reamostragem e codificação Opus rodam em threads
próprias (`emberzap-player`, `emberzap-recorder`).

## Uso na interface egui

```rust
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;
use emberzap_media::{Player, Recorder, SPEEDS, probe};

struct AudioUi {
    player: Option<Player>,                            // None = sem saída de áudio
    recorder: Option<Recorder>,
    starting: Option<Receiver<anyhow::Result<Recorder>>>,
}

impl AudioUi {
    fn new() -> Self {
        let player = Player::new().map_err(|e| log::warn!("sem áudio: {e:#}")).ok();
        Self { player, recorder: None, starting: None }
    }

    /// Bolha de uma mensagem de voz recebida (arquivo já baixado em `path`).
    fn voice_bubble(&self, ui: &mut egui::Ui, path: &std::path::Path, waveform: &[u8; 64]) {
        let Some(player) = &self.player else { return };
        let st = player.state();
        let mine = st.path.as_deref() == Some(path);
        let playing = mine && st.playing;
        ui.horizontal(|ui| {
            if ui.button(if playing { "⏸" } else { "▶" }).clicked() {
                if mine { player.toggle_pause() } else if let Err(e) = player.play(path) {
                    log::warn!("{e:#}");
                }
            }
            // Desenhe `waveform` como barras; a fração já tocada é position / duration.
            let frac = if mine && !st.duration.is_zero() {
                st.position.as_secs_f32() / st.duration.as_secs_f32()
            } else { 0.0 };
            let mut f = frac;
            if ui.add(egui::Slider::new(&mut f, 0.0..=1.0).show_value(false)).changed() && mine {
                let _ = player.seek(st.duration.mul_f32(f));
            }
            if mine && ui.button(format!("{}x", st.speed)).clicked() {
                let i = SPEEDS.iter().position(|s| *s == st.speed).unwrap_or(0);
                player.set_speed(SPEEDS[(i + 1) % SPEEDS.len()]);
            }
        });
        if playing {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }

    /// Botão do microfone.
    fn mic(&mut self, ui: &mut egui::Ui, out: &std::path::Path) {
        // Abrir o microfone demora ~0,1 s: faz numa thread e consulta o canal a cada quadro.
        if let Some(rx) = &self.starting {
            if let Ok(res) = rx.try_recv() {
                self.starting = None;
                match res {
                    Ok(r) => self.recorder = Some(r),
                    Err(e) => log::warn!("microfone: {e:#}"),
                }
            }
        }
        if let Some(rec) = &self.recorder {
            ui.label(format!("{:.0}s", rec.elapsed().as_secs_f32()));
            ui.add(egui::ProgressBar::new(rec.level()));       // anima com a voz
            if ui.button("enviar").clicked() {
                if let Some(rec) = self.recorder.take() {
                    match rec.finish(out) {                      // ~ms
                        Ok(note) => { /* backend: enviar note.path com duration_secs/waveform/mime */ }
                        Err(e) => log::warn!("{e:#}"),
                    }
                }
            } else if ui.button("lixeira").clicked() {
                self.recorder.take().map(Recorder::cancel);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        } else if self.starting.is_none() && ui.button("🎤").clicked() {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || { let _ = tx.send(Recorder::start()); });
            self.starting = Some(rx);
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
    }
}

// Áudio escolhido do disco: `probe` decodifica tudo, então também numa thread.
fn pick_audio(path: std::path::PathBuf) -> Receiver<anyhow::Result<emberzap_media::AudioInfo>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || { let _ = tx.send(probe(&path)); });
    rx
}
```

## Comportamento e limites

- **Velocidade** (1,5x/2x) mantém o tom (WSOLA, janela de 30 ms). A mudança é ouvida com
  ~0,2 s de atraso (o que já está no buffer) e vale para os próximos arquivos.
  `position` é sempre tempo do arquivo.
- **Fim do arquivo**: `playing` vira `false` e `position` volta a 0 (como no WhatsApp);
  `toggle_pause` recomeça do início. `path` continua preenchido até `stop`/`play`.
- **Seek** é preciso por amostra: decodifica 80 ms antes do alvo (pre-roll do Opus,
  RFC 7845 §4.6) e descarta até o ponto pedido.
- **Dispositivo**: usa a saída/entrada padrão do sistema no momento de `Player::new` /
  `Recorder::start`. Se a saída sumir (fone desconectado), o próximo `play` reabre a padrão.
- **Microfone**: mono por média dos canais, sem AGC/supressão de ruído. `elapsed()` conta
  amostras recebidas (o Windows pode entregar as primeiras ~0,1–0,2 s com atraso).
  `finish` falha se nada foi gravado; a política de duração mínima fica com a UI.
- **Encoder**: Opus `VoIP`, sinal de voz, 32 kb/s VBR, quadros de 20 ms (~240 KB/min).
  Pre-skip e end-trim gravados certos: decodificar devolve exatamente as amostras gravadas.
- Pre-skip do Ogg/Opus: o demuxer do symphonia 0.6 só anota o atraso na faixa; a crate o
  desconta (e o resultado bate com o decoder de referência do opus-pure).

## Exemplo e testes

```
cargo run  -p emberzap-media --example record_play [-- saida.ogg]   # grava 3 s, salva, toca
cargo test -p emberzap-media
```

O exemplo nunca espera o teclado: grava 3 s (ou, sem microfone, gera um tom WAV), mostra
`probe` e toca com troca para 1,5x no meio, com prazo máximo. Os testes não precisam de
hardware: seno/varredura → nosso encoder → nosso caminho de reprodução (duração exata,
energia, pitch, alinhamento, comparação com o decoder de referência), waveform, reamostragem,
WSOLA, seek, e o processador do microfone alimentado com 44,1 kHz sintético.
