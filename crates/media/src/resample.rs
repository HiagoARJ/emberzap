//! Reamostragem em fluxo (taxa fixa) sobre o `rubato::Fft`, com entrada/saída entrelaçadas.

use anyhow::{Context, Result};
use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler};

const CHUNK_FRAMES: usize = 1024;

/// Converte um fluxo contínuo de uma taxa para outra. Roda fora do callback de áudio.
pub(crate) struct StreamResampler {
    channels: usize,
    inner: Option<FftState>,
}

struct FftState {
    fft: Fft<f32>,
    ratio: f64,
    pending: Vec<f32>,
    out_buf: Vec<f32>,
    // Atraso inicial do filtro, descartado para a saída ficar alinhada à entrada.
    delay_left: usize,
    in_frames: u64,
    out_frames: u64,
}

impl StreamResampler {
    pub(crate) fn new(from_rate: u32, to_rate: u32, channels: usize) -> Result<Self> {
        let channels = channels.max(1);
        if from_rate == to_rate {
            return Ok(Self {
                channels,
                inner: None,
            });
        }
        let fft = Fft::<f32>::new(
            from_rate as usize,
            to_rate as usize,
            CHUNK_FRAMES,
            channels,
            FixedSync::Input,
        )
        .with_context(|| format!("criando reamostrador {from_rate} -> {to_rate} Hz"))?;
        let out_buf = vec![0.0; fft.output_frames_max() * channels];
        let delay_left = fft.output_delay();
        Ok(Self {
            channels,
            inner: Some(FftState {
                fft,
                ratio: f64::from(to_rate) / f64::from(from_rate),
                pending: Vec::with_capacity(CHUNK_FRAMES * channels * 2),
                out_buf,
                delay_left,
                in_frames: 0,
                out_frames: 0,
            }),
        })
    }

    /// Recomeça do zero (depois de um seek), sem realocar o filtro.
    pub(crate) fn reset(&mut self) {
        if let Some(st) = &mut self.inner {
            st.fft.reset();
            st.pending.clear();
            st.delay_left = st.fft.output_delay();
            st.in_frames = 0;
            st.out_frames = 0;
        }
    }

    /// Consome `input` (entrelaçado) e acrescenta o que já ficou pronto em `out`.
    pub(crate) fn process(&mut self, input: &[f32], out: &mut Vec<f32>) -> Result<()> {
        let channels = self.channels;
        let Some(st) = &mut self.inner else {
            out.extend_from_slice(input);
            return Ok(());
        };
        st.in_frames += (input.len() / channels) as u64;
        st.pending.extend_from_slice(input);
        let need = st.fft.input_frames_next();
        let mut offset = 0;
        while st.pending.len() / channels - offset >= need {
            st.run_chunk(channels, offset, None, out)?;
            offset += need;
        }
        st.pending.drain(..offset * channels);
        Ok(())
    }

    /// Esvazia o filtro no fim do fluxo, completando com silêncio só o necessário.
    pub(crate) fn flush(&mut self, out: &mut Vec<f32>) -> Result<()> {
        let channels = self.channels;
        let Some(st) = &mut self.inner else {
            return Ok(());
        };
        let expected = (st.in_frames as f64 * st.ratio).round() as u64;
        let mut guard = 0;
        while st.out_frames < expected && guard < 64 {
            let have = st.pending.len() / channels;
            let need = st.fft.input_frames_next();
            st.pending.resize(need.max(have) * channels, 0.0);
            st.run_chunk(channels, 0, Some(have.min(need)), out)?;
            st.pending
                .drain(..need.min(st.pending.len() / channels) * channels);
            guard += 1;
        }
        // O último bloco sempre sai inteiro; corta o excedente de silêncio.
        if st.out_frames > expected {
            let extra = (st.out_frames - expected) as usize * channels;
            out.truncate(out.len().saturating_sub(extra));
            st.out_frames = expected;
        }
        st.pending.clear();
        Ok(())
    }
}

impl FftState {
    fn run_chunk(
        &mut self,
        channels: usize,
        offset_frames: usize,
        partial: Option<usize>,
        out: &mut Vec<f32>,
    ) -> Result<()> {
        let frames_avail = self.pending.len() / channels;
        let input = InterleavedSlice::new(&self.pending[..], channels, frames_avail)
            .context("buffer de entrada do reamostrador")?;
        let out_cap = self.out_buf.len() / channels;
        let mut output = InterleavedSlice::new_mut(&mut self.out_buf[..], channels, out_cap)
            .context("buffer de saída do reamostrador")?;
        let mut indexing = Indexing::new().input_offset(offset_frames);
        if let Some(n) = partial {
            indexing = indexing.partial_len(n);
        }
        let (_, written) = self
            .fft
            .process_into_buffer(&input, &mut output, Some(&indexing))
            .context("reamostrando")?;
        let skip = self.delay_left.min(written);
        self.delay_left -= skip;
        let produced = written - skip;
        out.extend_from_slice(&self.out_buf[skip * channels..written * channels]);
        self.out_frames += produced as u64;
        Ok(())
    }
}

/// Atalho para reamostrar um buffer inteiro (testes e o clipe de som da figurinha).
pub(crate) fn resample_all(input: &[f32], from: u32, to: u32, channels: usize) -> Result<Vec<f32>> {
    let mut rs = StreamResampler::new(from, to, channels)?;
    let mut out = Vec::new();
    rs.process(input, &mut out)?;
    rs.flush(&mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, freq: f32, secs: f32, channels: usize) -> Vec<f32> {
        let n = (rate as f32 * secs) as usize;
        let mut v = Vec::with_capacity(n * channels);
        for i in 0..n {
            let s = 0.5 * (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin();
            for _ in 0..channels {
                v.push(s);
            }
        }
        v
    }

    fn zero_crossings(mono: &[f32]) -> usize {
        mono.windows(2)
            .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
            .count()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn resample_44100_to_48000_keeps_length_pitch_and_energy() {
        let input = sine(44_100, 1_000.0, 1.0, 1);
        let out = resample_all(&input, 44_100, 48_000, 1).expect("resample");
        assert_eq!(out.len(), 48_000, "duração preservada");
        // Ignora as bordas (transientes do filtro).
        let mid = &out[2_000..46_000];
        let zc = zero_crossings(mid) as f32 / (mid.len() as f32 / 48_000.0);
        assert!((zc / 2.0 - 1_000.0).abs() < 5.0, "frequência: {}", zc / 2.0);
        let r = rms(mid);
        assert!((r - 0.5 / 2f32.sqrt()).abs() < 0.01, "rms {r}");
    }

    #[test]
    fn resample_stereo_streaming_in_odd_chunks() {
        let input = sine(16_000, 440.0, 0.5, 2);
        let mut rs = StreamResampler::new(16_000, 48_000, 2).expect("new");
        let mut out = Vec::new();
        for chunk in input.chunks(2 * 333) {
            rs.process(chunk, &mut out).expect("process");
        }
        rs.flush(&mut out).expect("flush");
        assert_eq!(out.len(), 24_000 * 2);
        // Canais continuam iguais.
        assert!(
            out.as_chunks::<2>()
                .0
                .iter()
                .all(|f| (f[0] - f[1]).abs() < 1e-6)
        );
    }

    #[test]
    fn same_rate_is_passthrough() {
        let input = sine(48_000, 440.0, 0.1, 1);
        let out = resample_all(&input, 48_000, 48_000, 1).expect("resample");
        assert_eq!(out, input);
    }
}
