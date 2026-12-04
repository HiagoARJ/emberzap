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

## Uso no app

O app Tauri usa a crate em `src-tauri/src/audio.rs`: um `Player` por processo (no
dispositivo escolhido nas configurações), `Recorder::start_on` em `spawn_blocking` (abrir o
microfone demora ~0,1 s) e uma thread que, enquanto algo toca ou grava, lê `state()`,
`level()` e `elapsed()` a cada 100 ms e emite o evento de áudio para a interface.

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
