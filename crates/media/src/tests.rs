//! Testes de ponta a ponta sem hardware: codifica com o nosso encoder e decodifica pelo
//! mesmo caminho que o player usa.

use std::f32::consts::PI;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use crate::decode::SourceDecoder;
use crate::encode::encode_voice;
use crate::recorder::CaptureProcessor;
use crate::{
    Player, Recorder, Tone, VOICE_MIME, input_devices, output_devices, probe, tone_samples,
};

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("ferrozap-media-{}-{name}", std::process::id()))
}

fn sine(rate: u32, freq: f32, secs: f32, amp: f32) -> Vec<f32> {
    let n = (rate as f32 * secs) as usize;
    (0..n)
        .map(|i| amp * (2.0 * PI * freq * i as f32 / rate as f32).sin())
        .collect()
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn freq_by_zero_crossings(mono: &[f32], rate: u32) -> f32 {
    let zc = mono
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count();
    zc as f32 / 2.0 / (mono.len() as f32 / rate as f32)
}

fn left_channel(stereo: &[f32]) -> Vec<f32> {
    stereo.as_chunks::<2>().0.iter().map(|f| f[0]).collect()
}

fn decode_all(path: &std::path::Path) -> (Vec<f32>, u32, usize) {
    let mut dec = SourceDecoder::open(path).expect("open");
    let mut all = Vec::new();
    let mut chunk = Vec::new();
    while dec.next_chunk(&mut chunk).expect("decode").is_some() {
        all.extend_from_slice(&chunk);
    }
    (all, dec.sample_rate, dec.channels)
}

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn opus_roundtrip_preserves_duration_energy_and_pitch() {
    let path = temp_path("roundtrip.ogg");
    let _c = Cleanup(path.clone());
    let input = sine(48_000, 440.0, 2.0, 0.5);
    let note = encode_voice(&input, &path).expect("encode");
    assert_eq!(note.duration_secs, 2);
    assert_eq!(note.mime, VOICE_MIME);

    let bytes = std::fs::read(&path).expect("read");
    assert_eq!(&bytes[..4], b"OggS");
    assert!(bytes.windows(8).any(|w| w == b"OpusHead"));

    let (pcm, rate, channels) = decode_all(&path);
    assert_eq!((rate, channels), (48_000, 1));
    // Pre-skip e end-trim corretos => exatamente o mesmo número de amostras.
    assert_eq!(pcm.len(), input.len(), "duração decodificada");
    let mid = &pcm[4_800..pcm.len() - 4_800];
    let r = rms(mid);
    assert!((r - 0.5 / 2f32.sqrt()).abs() < 0.03, "rms {r}");
    let f = freq_by_zero_crossings(mid, 48_000);
    assert!((f - 440.0).abs() < 3.0, "frequência {f}");
}

#[test]
fn opus_roundtrip_is_time_aligned() {
    // Varredura (não periódica): a correlação só tem pico no deslocamento certo.
    let path = temp_path("chirp.ogg");
    let _c = Cleanup(path.clone());
    let rate = 48_000.0f32;
    let input: Vec<f32> = (0..96_000)
        .map(|i| {
            let t = i as f32 / rate;
            let phase = 2.0 * PI * (200.0 * t + 450.0 * t * t);
            0.5 * phase.sin()
        })
        .collect();
    encode_voice(&input, &path).expect("encode");
    let (pcm, _, _) = decode_all(&path);
    assert_eq!(pcm.len(), input.len());
    // Nosso caminho (symphonia + symphonia-opus) tem de bater com o decoder de referência
    // do opus-pure aplicando pre-skip/end-trim pela RFC 7845.
    {
        use opus_pure::{MAX_PACKET_SAMPLES, OggOpusReader, Trim};
        let file = std::fs::File::open(&path).expect("open");
        let mut reader = OggOpusReader::new(std::io::BufReader::new(file)).expect("reader");
        let head = reader.head().clone();
        let mut d = head.decoder(48_000).expect("dec");
        let mut trim = Trim::new(&head, 48_000, 1).expect("trim");
        let mut block = vec![0.0f32; MAX_PACKET_SAMPLES];
        let mut other = Vec::new();
        for p in reader.packets() {
            let p = p.expect("pkt");
            let n = d
                .decode(&p.data, MAX_PACKET_SAMPLES, &mut block)
                .expect("decode");
            other.extend_from_slice(trim.keep(&p, &block[..n]));
        }
        assert_eq!(other.len(), pcm.len());
        let diff = other
            .iter()
            .zip(&pcm)
            .map(|(a, b)| (a - b).abs())
            .fold(0f32, f32::max);
        assert!(
            diff < 1e-4,
            "diferença para o decoder de referência: {diff}"
        );
    }
    let a = &input[9_600..86_400];
    let corr = |lag: i32| -> f32 {
        let b = &pcm[(9_600 + lag) as usize..(86_400 + lag) as usize];
        let xy: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        let yy: f32 = b.iter().map(|y| y * y).sum();
        let xx: f32 = a.iter().map(|x| x * x).sum();
        xy / (xx * yy).sqrt()
    };
    let (best_lag, best) = (-400..=400)
        .map(|lag| (lag, corr(lag)))
        .fold((0, f32::MIN), |acc, v| if v.1 > acc.1 { v } else { acc });
    // O opus-pure declara pre-skip 312, ~3 amostras acima do atraso efetivo em modo VoIP (o
    // decoder de referência acima dá o mesmo). 4 amostras = 83 µs, inaudível; mais seria bug.
    assert!(
        best_lag.abs() <= 4,
        "deslocamento de {best_lag} amostras (corr {best})"
    );
    assert!(best > 0.9, "correlação {best}");
}

#[test]
fn probe_reports_duration_waveform_and_mime() {
    let path = temp_path("probe.ogg");
    let _c = Cleanup(path.clone());
    // 1 s de tom e 1 s de silêncio: metade das barras alta, metade zerada.
    let mut input = sine(48_000, 300.0, 1.0, 0.6);
    input.extend(std::iter::repeat_n(0.0, 48_000));
    let note = encode_voice(&input, &path).expect("encode");
    let info = probe(&path).expect("probe");
    assert_eq!(info.duration_secs, 2);
    assert!(
        (info.duration.as_secs_f64() - 2.0).abs() < 0.001,
        "{:?}",
        info.duration
    );
    assert_eq!(info.mime, VOICE_MIME);
    assert_eq!(info.waveform.len(), 64);
    assert!(
        info.waveform[..30].iter().all(|&v| v >= 90),
        "{:?}",
        info.waveform
    );
    assert!(
        info.waveform[34..].iter().all(|&v| v <= 5),
        "{:?}",
        info.waveform
    );
    // A forma de onda do encoder (do PCM) e a do probe (do arquivo) concordam.
    for (a, b) in note.waveform.iter().zip(info.waveform.iter()) {
        assert!(
            a.abs_diff(*b) <= 10,
            "{:?} vs {:?}",
            note.waveform,
            info.waveform
        );
    }
}

#[test]
fn probe_reads_wav() {
    let path = temp_path("tone.wav");
    let _c = Cleanup(path.clone());
    let samples = sine(22_050, 500.0, 1.5, 0.4);
    write_wav(&path, &samples, 22_050);
    let info = probe(&path).expect("probe wav");
    assert_eq!(info.mime, "audio/wav");
    assert_eq!(info.sample_rate, 22_050);
    assert_eq!(info.duration_secs, 2);
    assert!((info.duration.as_secs_f64() - 1.5).abs() < 0.001);
}

#[test]
fn probe_skips_big_id3_tag() {
    // Capa embutida maior que a janela de 1 MB do probe, como nos mp3 de conversores online.
    let path = temp_path("capa.wav");
    let _c = Cleanup(path.clone());
    write_wav(&path, &sine(22_050, 500.0, 1.5, 0.4), 22_050);
    let wav = std::fs::read(&path).expect("ler wav");
    let body = 1_400_000u32;
    let mut tagged = b"ID3\x03\x00\x00".to_vec();
    tagged.extend((0..4).rev().map(|i| ((body >> (7 * i)) & 0x7f) as u8));
    tagged.resize(10 + body as usize, 0);
    tagged.extend(wav);
    std::fs::write(&path, tagged).expect("gravar");
    let info = probe(&path).expect("probe com ID3 grande");
    assert_eq!(info.sample_rate, 22_050);
    assert!((info.duration.as_secs_f64() - 1.5).abs() < 0.001);
}

#[test]
fn player_pipeline_resamples_to_device_rate() {
    let path = temp_path("pipeline.ogg");
    let _c = Cleanup(path.clone());
    encode_voice(&sine(48_000, 440.0, 2.0, 0.5), &path).expect("encode");
    let (audio, spans) = crate::player::render_offline(&path, 44_100, 1.0).expect("render");
    let frames = audio.len() / 2;
    assert!((frames as i64 - 88_200).abs() <= 2, "quadros {frames}");
    let left = left_channel(&audio);
    let mid = &left[4_410..left.len() - 4_410];
    let f = freq_by_zero_crossings(mid, 44_100);
    assert!((f - 440.0).abs() < 3.0, "frequência {f}");
    // Posições monotônicas e terminando no fim do arquivo.
    assert!(spans.windows(2).all(|w| w[1].0 >= w[0].0));
    let end = spans.last().map(|s| s.1).unwrap_or(0) as f64 / 1e6;
    assert!((end - 2.0).abs() < 0.01, "fim {end}");
}

#[test]
fn player_pipeline_double_speed_keeps_pitch() {
    let path = temp_path("speed.ogg");
    let _c = Cleanup(path.clone());
    encode_voice(&sine(48_000, 300.0, 3.0, 0.5), &path).expect("encode");
    let (audio, spans) = crate::player::render_offline(&path, 48_000, 2.0).expect("render");
    let secs = audio.len() as f32 / 2.0 / 48_000.0;
    assert!((secs - 1.5).abs() < 0.05, "duração tocada {secs}");
    let left = left_channel(&audio);
    let mid = &left[4_800..left.len() - 4_800];
    let f = freq_by_zero_crossings(mid, 48_000);
    assert!((f - 300.0).abs() < 6.0, "frequência {f}");
    // A posição reportada é tempo do arquivo: chega a 3 s mesmo tocando 1,5 s.
    let end = spans.last().map(|s| s.1).unwrap_or(0) as f64 / 1e6;
    assert!((end - 3.0).abs() < 0.05, "fim {end}");
}

#[test]
fn player_pipeline_seek_is_sample_accurate() {
    let path = temp_path("seek.ogg");
    let _c = Cleanup(path.clone());
    // Rampa de amplitude: o nível depois do seek diz onde caímos.
    let input: Vec<f32> = (0..48_000 * 3)
        .map(|i| {
            let t = i as f32 / 48_000.0;
            (t / 3.0) * (2.0 * PI * 440.0 * t).sin()
        })
        .collect();
    encode_voice(&input, &path).expect("encode");
    let (start, audio) =
        crate::player::seek_offline(&path, Duration::from_millis(1_500)).expect("seek");
    assert!((start - 1.5).abs() < 0.002, "início do bloco {start}");
    let peak = audio.iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!((peak - 0.5).abs() < 0.08, "pico depois do seek {peak}");
}

#[test]
fn capture_processor_resamples_and_encodes() {
    let path = temp_path("capture.ogg");
    let _c = Cleanup(path.clone());
    let mic = sine(44_100, 250.0, 1.5, 0.5);
    let mut proc = CaptureProcessor::new(44_100).expect("processor");
    for chunk in mic.chunks(441) {
        proc.push(chunk).expect("push");
    }
    let note = proc.finish().expect("finish").write(&path).expect("write");
    assert_eq!(note.duration_secs, 2);
    let (pcm, rate, _) = decode_all(&path);
    assert_eq!(rate, 48_000);
    assert!(
        (pcm.len() as i64 - 72_000).abs() <= 2,
        "amostras {}",
        pcm.len()
    );
    let f = freq_by_zero_crossings(&pcm[4_800..pcm.len() - 4_800], 48_000);
    assert!((f - 250.0).abs() < 3.0, "frequência {f}");
}

#[test]
fn empty_recording_is_an_error() {
    let path = temp_path("empty.ogg");
    let _c = Cleanup(path.clone());
    let proc = CaptureProcessor::new(48_000).expect("processor");
    assert!(proc.finish().expect("finish").write(&path).is_err());
    assert!(!path.exists());
}

#[test]
fn public_types_are_thread_safe() {
    fn send_sync<T: Send + Sync>() {}
    fn send<T: Send>() {}
    send_sync::<Player>();
    send::<Recorder>();
}

#[test]
fn hardware_open_is_graceful() {
    // Não falha sem placa de som; só não pode entrar em pânico.
    match Player::new() {
        Ok(p) => {
            let s = p.state();
            assert!(!s.playing && s.path.is_none());
            assert!(p.seek(Duration::from_secs(1)).is_err());
            p.toggle_pause();
            p.set_speed(f32::NAN);
            assert_eq!(p.state().speed, 1.0);
            p.set_speed(9.0);
            assert_eq!(p.state().speed, 3.0);
        }
        Err(e) => eprintln!("sem dispositivo de saída: {e:#}"),
    }
}

const TONES: [Tone; 3] = [Tone::Message, Tone::Group, Tone::Test];

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0f32, |m, v| m.max(v.abs()))
}

#[test]
fn tone_samples_are_short_soft_and_click_free() {
    for rate in [8_000, 44_100, 48_000, 96_000] {
        for tone in TONES {
            let pcm = tone_samples(tone, rate);
            let secs = pcm.len() as f32 / rate as f32;
            assert!((0.2..=0.35).contains(&secs), "{tone:?} @ {rate}: {secs} s");
            let p = peak(&pcm);
            assert!(p <= 0.35 && p > 0.1, "{tone:?} @ {rate}: pico {p}");
            assert!(pcm.iter().all(|v| v.is_finite()));
            // 1 ms nas pontas: o envelope tem de estar quase em zero (senão estala).
            let ms = (rate / 1_000) as usize;
            let head = peak(&pcm[..ms]);
            let tail = peak(&pcm[pcm.len() - ms..]);
            assert!(head < 0.03, "{tone:?} @ {rate}: início {head}");
            assert!(tail < 0.01, "{tone:?} @ {rate}: fim {tail}");
            assert!(pcm[0].abs() < 1e-3 && pcm[pcm.len() - 1].abs() < 1e-3);
            // Sem degraus: entre amostras vizinhas só a variação de uma senoide suave.
            let step = pcm
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0f32, f32::max);
            let limit = 2.0 * PI * 2_000.0 / rate as f32 * 0.35;
            assert!(step <= limit.max(0.05), "{tone:?} @ {rate}: degrau {step}");
        }
    }
}

#[test]
fn tones_are_distinct_and_pitched() {
    let rate = 48_000;
    let message = tone_samples(Tone::Message, rate);
    let group = tone_samples(Tone::Group, rate);
    assert_ne!(message, group);
    let test = tone_samples(Tone::Test, rate);
    let mid = &test[test.len() / 10..test.len() / 2];
    let f = freq_by_zero_crossings(mid, rate);
    assert!((f - 784.0).abs() < 15.0, "frequência {f}");
    // Grupo é mais grave que conversa: menos cruzamentos de zero por segundo.
    let fm = freq_by_zero_crossings(&message, rate);
    let fg = freq_by_zero_crossings(&group, rate);
    assert!(fg < fm, "grupo {fg} Hz, conversa {fm} Hz");
    assert!(tone_samples(Tone::Message, 0).is_empty());
}

#[test]
fn device_listing_is_graceful() {
    // Sem placa de som a lista pode vir vazia ou com erro; só não pode entrar em pânico.
    for (label, list) in [("entrada", input_devices()), ("saída", output_devices())] {
        match list {
            Ok(devices) => {
                assert!(devices.iter().filter(|d| d.is_default).count() <= 1);
                for d in &devices {
                    assert!(!d.name.is_empty(), "{d:?}");
                    let id = cpal::DeviceId::from_str(&d.id).expect("id volta do texto");
                    assert_eq!(id.to_string(), d.id);
                }
                eprintln!("{label}: {devices:#?}");
            }
            Err(e) => eprintln!("sem dispositivos de {label}: {e:#}"),
        }
    }
}

#[test]
fn unknown_device_id_falls_back_to_default() {
    for bad in ["", "não-é-um-id", "wasapi:{nao-existe}", "alsa:hw:9,9"] {
        match crate::devices::resolve(crate::devices::Direction::Output, Some(bad)) {
            Ok((_, chosen)) => assert!(!chosen, "{bad:?} não deveria ser encontrado"),
            Err(e) => eprintln!("sem dispositivo de saída padrão: {e:#}"),
        }
    }
    match Player::with_device(Some("wasapi:{nao-existe}")) {
        Ok(p) => assert!(!p.state().playing),
        Err(e) => eprintln!("sem dispositivo de saída: {e:#}"),
    }
}

#[test]
fn listed_output_device_opens() {
    let Ok(devices) = output_devices() else {
        return;
    };
    let Some(d) = devices.iter().find(|d| d.is_default).or(devices.first()) else {
        return;
    };
    match crate::devices::resolve(crate::devices::Direction::Output, Some(&d.id)) {
        Ok((_, chosen)) => assert!(chosen, "{d:?} deveria ser encontrado pelo id"),
        Err(e) => panic!("{d:?}: {e:#}"),
    }
    if let Err(e) = Player::with_device(Some(&d.id)) {
        eprintln!("{d:?} não abriu: {e:#}");
    }
}

/// Toca o aviso de verdade (faz barulho): `cargo test -p ferrozap-media -- --ignored`.
#[test]
#[ignore]
fn play_tone_audibly() {
    for tone in TONES {
        if let Err(e) = crate::tone::play_blocking(None, tone) {
            eprintln!("sem saída: {e:#}");
            return;
        }
    }
}

fn write_wav(path: &std::path::Path, samples: &[f32], rate: u32) {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, b).expect("write wav");
}

/// WAV PCM 16 bits entrelaçado, para alimentar o decodificador.
fn write_wav_channels(path: &std::path::Path, rate: u32, channels: u16, samples: &[f32]) {
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    std::fs::write(path, out).expect("wav");
}

#[test]
fn sticker_sound_is_mono_opus_cut_at_the_limit() {
    let wav = temp_path("clip.wav");
    let ogg = temp_path("clip.ogg");
    let mono = sine(44_100, 440.0, 14.0, 0.5);
    let stereo: Vec<f32> = mono.iter().flat_map(|s| [*s, *s]).collect();
    write_wav_channels(&wav, 44_100, 2, &stereo);
    let note = crate::sticker_sound(&wav, &ogg, crate::STICKER_SOUND_MAX).expect("clipe");
    assert_eq!(note.duration_secs, 10, "cortado em 10 s");
    assert_eq!(note.mime, VOICE_MIME);
    let (pcm, rate, channels) = decode_all(&ogg);
    assert_eq!((rate, channels), (48_000, 1));
    assert!((pcm.len() as f64 / 48_000.0 - 10.0).abs() < 0.1);
    let _ = std::fs::remove_file(wav);
    let _ = std::fs::remove_file(ogg);
}
