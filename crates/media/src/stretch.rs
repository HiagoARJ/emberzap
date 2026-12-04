//! Mudança de velocidade sem mudar o tom (WSOLA), para 1,5x/2x como no WhatsApp.
//!
//! Só reamostrar deixaria a voz "de esquilo"; o WSOLA corta o sinal em janelas sobrepostas
//! e escolhe, perto da posição nominal, o trecho mais parecido com a continuação natural do
//! anterior, o que preserva o período do pitch.

use std::f32::consts::PI;

pub(crate) struct TimeStretch {
    channels: usize,
    speed: f64,
    win: usize,
    hop_out: usize,
    tol: usize,
    window: Vec<f32>,
    input: Vec<f32>,
    // Posição nominal da próxima janela, em quadros relativos ao início de `input`.
    nominal: f64,
    // Início da continuação natural da janela anterior (onde ela "seguiria" sem corte).
    natural: Option<usize>,
    overlap: Vec<f32>,
    segment: Vec<f32>,
}

impl TimeStretch {
    pub(crate) fn new(sample_rate: u32, channels: usize, speed: f64) -> Self {
        let channels = channels.max(1);
        // 30 ms de janela cobre ao menos dois períodos de voz grave (~80 Hz).
        let win = ((sample_rate as usize * 30 / 1000) / 2 * 2).max(64);
        let hop_out = win / 2;
        let tol = (sample_rate as usize * 6 / 1000).max(8);
        // Hann periódica: com 50% de sobreposição a soma das janelas é exatamente 1.
        let window = (0..win)
            .map(|n| 0.5 - 0.5 * (2.0 * PI * n as f32 / win as f32).cos())
            .collect();
        Self {
            channels,
            speed: speed.clamp(0.25, 4.0),
            win,
            hop_out,
            tol,
            window,
            input: Vec::new(),
            nominal: 0.0,
            natural: None,
            overlap: vec![0.0; hop_out * channels],
            segment: vec![0.0; win * channels],
        }
    }

    pub(crate) fn speed(&self) -> f64 {
        self.speed
    }

    pub(crate) fn reset(&mut self) {
        self.input.clear();
        self.nominal = 0.0;
        self.natural = None;
        self.overlap.iter_mut().for_each(|s| *s = 0.0);
    }

    fn frames(&self) -> usize {
        self.input.len() / self.channels
    }

    /// Consome entrada entrelaçada e acrescenta a saída acelerada em `out`.
    pub(crate) fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.input.extend_from_slice(input);
        while self.step(out) {}
        self.compact();
    }

    /// Emite o que sobrou no fim do fluxo.
    pub(crate) fn flush(&mut self, out: &mut Vec<f32>) {
        let pad = (self.win + 2 * self.tol + self.hop_out) * self.channels;
        let real_frames = self.frames();
        self.input.resize(self.input.len() + pad, 0.0);
        // Só processa enquanto a janela nominal ainda começa dentro do áudio real.
        while (self.nominal as usize) < real_frames && self.step(out) {}
        out.extend_from_slice(&self.overlap);
        self.reset();
    }

    /// Uma janela de saída; devolve `false` se falta entrada.
    fn step(&mut self, out: &mut Vec<f32>) -> bool {
        let ch = self.channels;
        let p = self.nominal.round() as usize;
        let lo = p.saturating_sub(self.tol);
        let hi = p + self.tol;
        let frames = self.frames();
        if hi + self.win > frames {
            return false;
        }
        if let Some(natural) = self.natural
            && natural + self.hop_out > frames
        {
            return false;
        }
        let start = match self.natural {
            None => p,
            Some(natural) => self.best_match(natural, lo, hi),
        };
        for i in 0..self.win {
            let w = self.window[i];
            for c in 0..ch {
                self.segment[i * ch + c] = self.input[(start + i) * ch + c] * w;
            }
        }
        let half = self.hop_out * ch;
        for i in 0..half {
            out.push(self.overlap[i] + self.segment[i]);
        }
        self.overlap.copy_from_slice(&self.segment[half..]);
        self.natural = Some(start + self.hop_out);
        self.nominal += self.hop_out as f64 * self.speed;
        true
    }

    /// Procura em `[lo, hi]` o início mais parecido com `natural` (correlação normalizada).
    fn best_match(&self, natural: usize, lo: usize, hi: usize) -> usize {
        let ch = self.channels;
        let mono = |frame: usize| -> f32 {
            let base = frame * ch;
            self.input[base..base + ch].iter().sum::<f32>()
        };
        // Compara só a primeira metade da janela, que é a parte que vai se sobrepor.
        let len = self.hop_out;
        let stride = 2;
        let score = |cand: usize| -> f32 {
            let mut xy = 0f32;
            let mut yy = 1e-9f32;
            let mut i = 0;
            while i < len {
                let x = mono(natural + i);
                let y = mono(cand + i);
                xy += x * y;
                yy += y * y;
                i += stride;
            }
            xy / yy.sqrt()
        };
        // Busca grossa com passo 4 e refino fino em volta, para não custar O(tol * janela).
        let mut best = lo;
        let mut best_score = f32::MIN;
        let mut c = lo;
        while c <= hi {
            let s = score(c);
            if s > best_score {
                best_score = s;
                best = c;
            }
            c += 4;
        }
        let fine_lo = best.saturating_sub(3).max(lo);
        let fine_hi = (best + 3).min(hi);
        for c in fine_lo..=fine_hi {
            let s = score(c);
            if s > best_score {
                best_score = s;
                best = c;
            }
        }
        best
    }

    /// Descarta a entrada que nenhuma janela futura vai ler.
    fn compact(&mut self) {
        let keep_from_nominal = (self.nominal as usize).saturating_sub(self.tol);
        let keep_from_natural = self.natural.unwrap_or(usize::MAX);
        let drop = keep_from_nominal.min(keep_from_natural).min(self.frames());
        if drop == 0 {
            return;
        }
        self.input.drain(..drop * self.channels);
        self.nominal -= drop as f64;
        if let Some(n) = &mut self.natural {
            *n -= drop;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zero_crossings(mono: &[f32]) -> usize {
        mono.windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count()
    }

    fn run(speed: f64, secs: f32, freq: f32) -> Vec<f32> {
        let rate = 48_000u32;
        let n = (rate as f32 * secs) as usize;
        let input: Vec<f32> = (0..n)
            .map(|i| 0.5 * (2.0 * PI * freq * i as f32 / rate as f32).sin())
            .collect();
        let mut ts = TimeStretch::new(rate, 1, speed);
        let mut out = Vec::new();
        for chunk in input.chunks(777) {
            ts.process(chunk, &mut out);
        }
        ts.flush(&mut out);
        out
    }

    #[test]
    fn double_speed_halves_duration_keeps_pitch() {
        let out = run(2.0, 2.0, 300.0);
        let secs = out.len() as f32 / 48_000.0;
        assert!((secs - 1.0).abs() < 0.05, "duração {secs}");
        let mid = &out[4_800..out.len() - 4_800];
        let freq = zero_crossings(mid) as f32 / 2.0 / (mid.len() as f32 / 48_000.0);
        assert!((freq - 300.0).abs() < 6.0, "frequência {freq}");
        let rms = (mid.iter().map(|v| v * v).sum::<f32>() / mid.len() as f32).sqrt();
        assert!((rms - 0.354).abs() < 0.05, "rms {rms}");
    }

    #[test]
    fn one_and_half_speed() {
        let out = run(1.5, 3.0, 220.0);
        let secs = out.len() as f32 / 48_000.0;
        assert!((secs - 2.0).abs() < 0.05, "duração {secs}");
    }
}
