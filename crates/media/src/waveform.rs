//! Cálculo da forma de onda de 64 pontos (0–100) que o WhatsApp envia junto da mensagem de voz.

/// Número de barras da forma de onda no protobuf do WhatsApp.
pub const WAVEFORM_LEN: usize = 64;

/// Acumula energia (RMS) em janelas curtas enquanto o áudio é lido, sem guardar o PCM inteiro.
pub(crate) struct WaveformBuilder {
    channels: usize,
    window_frames: usize,
    acc: f64,
    acc_frames: usize,
    windows: Vec<f32>,
}

impl WaveformBuilder {
    /// `sample_rate` define o tamanho da janela (10 ms); `channels` é o entrelaçamento da entrada.
    pub(crate) fn new(sample_rate: u32, channels: usize) -> Self {
        Self {
            channels: channels.max(1),
            window_frames: (sample_rate as usize / 100).max(1),
            acc: 0.0,
            acc_frames: 0,
            windows: Vec::new(),
        }
    }

    /// Adiciona amostras entrelaçadas (`channels` por quadro).
    pub(crate) fn push(&mut self, interleaved: &[f32]) {
        for frame in interleaved.chunks_exact(self.channels) {
            let mono = frame.iter().sum::<f32>() / self.channels as f32;
            self.acc += f64::from(mono * mono);
            self.acc_frames += 1;
            if self.acc_frames == self.window_frames {
                self.close_window();
            }
        }
    }

    fn close_window(&mut self) {
        if self.acc_frames > 0 {
            self.windows
                .push((self.acc / self.acc_frames as f64).sqrt() as f32);
        }
        self.acc = 0.0;
        self.acc_frames = 0;
    }

    pub(crate) fn finish(mut self) -> [u8; WAVEFORM_LEN] {
        self.close_window();
        waveform_from_windows(&self.windows)
    }
}

/// Reduz as janelas de RMS a 64 barras normalizadas pela maior (como o app oficial faz).
fn waveform_from_windows(windows: &[f32]) -> [u8; WAVEFORM_LEN] {
    let mut out = [0u8; WAVEFORM_LEN];
    if windows.is_empty() {
        return out;
    }
    let mut bars = [0f32; WAVEFORM_LEN];
    let n = windows.len();
    for (i, bar) in bars.iter_mut().enumerate() {
        let start = i * n / WAVEFORM_LEN;
        // Áudio com menos de 64 janelas: repete a janela em vez de deixar barras vazias.
        let end = ((i + 1) * n / WAVEFORM_LEN).max(start + 1).min(n);
        let slice = &windows[start.min(n - 1)..end];
        *bar = slice.iter().sum::<f32>() / slice.len() as f32;
    }
    let peak = bars.iter().copied().fold(0f32, f32::max);
    // Abaixo de ~-80 dBFS é silêncio digital; normalizar só amplificaria ruído.
    if peak < 1e-4 {
        return out;
    }
    for (o, b) in out.iter_mut().zip(bars) {
        *o = (b / peak * 100.0).round().clamp(0.0, 100.0) as u8;
    }
    out
}

/// Forma de onda de um buffer mono já em memória.
#[cfg(test)]
pub(crate) fn waveform_from_samples(mono: &[f32], sample_rate: u32) -> [u8; WAVEFORM_LEN] {
    let mut builder = WaveformBuilder::new(sample_rate, 1);
    builder.push(mono);
    builder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_is_all_zero() {
        let wf = waveform_from_samples(&vec![0.0; 48_000], 48_000);
        assert_eq!(wf, [0u8; WAVEFORM_LEN]);
        assert_eq!(waveform_from_samples(&[], 48_000), [0u8; WAVEFORM_LEN]);
    }

    #[test]
    fn rising_amplitude_gives_rising_bars() {
        let rate = 48_000;
        let samples: Vec<f32> = (0..rate * 2)
            .map(|i| {
                let t = i as f32 / rate as f32;
                let amp = t / 2.0;
                amp * (2.0 * std::f32::consts::PI * 440.0 * t).sin()
            })
            .collect();
        let wf = waveform_from_samples(&samples, rate as u32);
        assert_eq!(wf.len(), 64);
        assert!(wf[63] >= 95, "última barra deve ser o pico: {wf:?}");
        assert!(wf[0] <= 5, "primeira barra deve ser quase zero: {wf:?}");
        for pair in wf.windows(2) {
            assert!(pair[1] + 2 >= pair[0], "não monotônica: {wf:?}");
        }
    }

    #[test]
    fn very_short_audio_fills_all_bars() {
        // 50 ms = 5 janelas; todas as 64 barras devem ter valor.
        let samples = vec![0.5f32; 2_400];
        let wf = waveform_from_samples(&samples, 48_000);
        assert!(wf.iter().all(|&v| v == 100), "{wf:?}");
    }
}
