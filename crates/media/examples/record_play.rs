//! Grava 3 s do microfone padrão, salva como Ogg/Opus (mensagem de voz) e toca o resultado.
//!
//! Sem microfone, gera um tom WAV de 3 s e toca esse arquivo, para ainda exercitar o player.
//! Nunca espera entrada do teclado; tudo tem prazo.
//!
//! `cargo run -p emberzap-media --example record_play [-- caminho-de-saida.ogg]`

use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use emberzap_media::{Player, Recorder, probe};

fn main() -> anyhow::Result<()> {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("emberzap-record_play.ogg"));

    let t_open = Instant::now();
    let to_play = match Recorder::start() {
        Ok(rec) => {
            println!(
                "[gravação] microfone aberto em {:?}; gravando 3 s...",
                t_open.elapsed()
            );
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_secs(3) {
                sleep(Duration::from_millis(250));
                println!(
                    "[gravação] {:>5.2} s  nível {:.2}",
                    rec.elapsed().as_secs_f32(),
                    rec.level()
                );
            }
            let t = Instant::now();
            let note = rec.finish(&out)?;
            println!(
                "[gravação] salvo em {} ({} s, {}) — finish levou {:?}",
                note.path.display(),
                note.duration_secs,
                note.mime,
                t.elapsed()
            );
            println!("[gravação] waveform: {:?}", note.waveform);
            note.path
        }
        Err(e) => {
            println!("[gravação] indisponível: {e:#}");
            let tone = std::env::temp_dir().join("emberzap-record_play-tone.wav");
            write_tone_wav(&tone, 3.0)?;
            println!("[gravação] usando tom sintético {}", tone.display());
            tone
        }
    };

    let info = probe(&to_play)?;
    println!(
        "[probe] {:?} ({} s), {} Hz, {} canal(is), {}",
        info.duration, info.duration_secs, info.sample_rate, info.channels, info.mime
    );

    let t_new = Instant::now();
    let player = match Player::new() {
        Ok(p) => {
            println!("[player] saída aberta em {:?}", t_new.elapsed());
            p
        }
        Err(e) => {
            println!("[player] sem saída de áudio: {e:#}");
            return Ok(());
        }
    };
    let t_play = Instant::now();
    player.play(&to_play)?;
    println!(
        "[player] play() levou {:?}; tocando {}",
        t_play.elapsed(),
        to_play.display()
    );
    let t0 = Instant::now();
    let deadline = info.duration + Duration::from_secs(4);
    let mut sped_up = false;
    let mut last_pos = Duration::ZERO;
    loop {
        sleep(Duration::from_millis(250));
        let s = player.state();
        println!(
            "[player] {:>6.2} s / {:.2} s  playing={} speed={}",
            s.position.as_secs_f32(),
            s.duration.as_secs_f32(),
            s.playing,
            s.speed
        );
        if !sped_up && s.position >= Duration::from_millis(1_200) {
            player.set_speed(1.5);
            sped_up = true;
        }
        if s.playing {
            last_pos = last_pos.max(s.position);
        }
        if !s.playing && t0.elapsed() > Duration::from_millis(500) {
            println!(
                "[player] terminou; maior posição vista {:.2} s, em {:?}",
                last_pos.as_secs_f32(),
                t0.elapsed()
            );
            break;
        }
        if t0.elapsed() > deadline {
            println!("[player] prazo esgotado; parando");
            player.stop();
            break;
        }
    }
    Ok(())
}

fn write_tone_wav(path: &Path, secs: f32) -> anyhow::Result<()> {
    let rate = 44_100u32;
    let n = (rate as f32 * secs) as usize;
    let data_len = (n * 2) as u32;
    let mut b = Vec::with_capacity(44 + n * 2);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        let t = i as f32 / rate as f32;
        // Tom com "bipes" para dar para ouvir a aceleração sem mudança de tom.
        let gate = if (t * 4.0).fract() < 0.6 { 0.3 } else { 0.0 };
        let s = gate * (2.0 * std::f32::consts::PI * 440.0 * t).sin();
        b.extend_from_slice(&((s * 32_767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, b)?;
    Ok(())
}
