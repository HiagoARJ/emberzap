//! Figurinha animada a partir de um vídeo: os primeiros 10 s, a 12 quadros por segundo,
//! encaixados em 512×512 (fundo transparente) e codificados em WebP animado.
//!
//! O vídeo é lido pelo Media Foundation do Windows (o mesmo decodificador do app Filmes e TV:
//! MP4/H.264, HEVC, WebM…), sem ffmpeg. O WhatsApp só anima figurinhas de até 500 KB; se não
//! couber, cai a qualidade e depois a taxa de quadros até caber.

use image::{RgbaImage, imageops};

/// Limite do WhatsApp para figurinha animada.
pub const MAX_BYTES: usize = 500 * 1024;
/// Duração máxima: a mesma do som da figurinha.
pub const MAX_MS: u32 = 10_000;
const BASE_FPS: u32 = 12;
const SIDE: u32 = 512;

/// Um quadro já encaixado em 512×512 e o instante dele em ms.
pub struct Frame {
    pub image: RgbaImage,
    pub at_ms: u32,
}

/// Encaixa um quadro do vídeo em 512×512 sem distorcer, centralizado e com fundo transparente.
pub fn fit(frame: &RgbaImage) -> RgbaImage {
    let (w, h) = frame.dimensions();
    let scale = f64::from(SIDE) / f64::from(w.max(h));
    let (nw, nh) = (
        ((f64::from(w) * scale).round() as u32).clamp(1, SIDE),
        ((f64::from(h) * scale).round() as u32).clamp(1, SIDE),
    );
    let resized = imageops::resize(frame, nw, nh, imageops::FilterType::Triangle);
    let mut canvas = RgbaImage::new(SIDE, SIDE);
    imageops::overlay(
        &mut canvas,
        &resized,
        i64::from((SIDE - nw) / 2),
        i64::from((SIDE - nh) / 2),
    );
    canvas
}

/// (a cada quantos quadros base, qualidade): do melhor para o menor.
const ATTEMPTS: [(usize, f32); 7] = [
    (1, 75.0),
    (1, 55.0),
    (1, 40.0),
    (2, 50.0),
    (2, 35.0),
    (3, 35.0),
    (4, 25.0),
];

/// Codifica os quadros no menor esforço que caiba em [`MAX_BYTES`].
pub fn encode(frames: &[Frame]) -> Result<Vec<u8>, String> {
    if frames.is_empty() {
        return Err("O vídeo não tem quadros legíveis.".into());
    }
    let mut smallest = usize::MAX;
    for (step, quality) in ATTEMPTS {
        let webp = encode_with(frames, step, quality)?;
        if webp.len() <= MAX_BYTES {
            log::info!(
                "figurinha de vídeo: {} quadros a {} fps, qualidade {quality}, {} KB",
                frames.len().div_ceil(step),
                BASE_FPS / step as u32,
                webp.len() / 1024
            );
            return Ok(webp);
        }
        smallest = smallest.min(webp.len());
    }
    Err(format!(
        "Mesmo comprimida, a figurinha ficou com {} KB (o WhatsApp aceita até {} KB). Use um \
         trecho mais curto ou um vídeo com menos movimento.",
        smallest / 1024,
        MAX_BYTES / 1024
    ))
}

fn encode_with(frames: &[Frame], step: usize, quality: f32) -> Result<Vec<u8>, String> {
    use webp_animation::{Encoder, EncoderOptions, EncodingConfig};
    let options = EncoderOptions {
        encoding_config: Some(EncodingConfig {
            method: 4,
            ..EncodingConfig::new_lossy(quality)
        }),
        ..EncoderOptions::default()
    };
    let mut encoder = Encoder::new_with_options((SIDE, SIDE), options)
        .map_err(|e| format!("Não deu para iniciar a figurinha: {e:?}"))?;
    let kept: Vec<&Frame> = frames.iter().step_by(step).collect();
    for frame in &kept {
        encoder
            .add_frame(frame.image.as_raw(), frame.at_ms as i32)
            .map_err(|e| format!("Não deu para gerar a figurinha: {e:?}"))?;
    }
    let frame_ms = 1000 / BASE_FPS * step as u32;
    let end = kept.last().map_or(frame_ms, |f| f.at_ms + frame_ms);
    let webp = encoder
        .finalize(end as i32)
        .map_err(|e| format!("Não deu para gerar a figurinha: {e:?}"))?;
    Ok(webp.to_vec())
}

/// Lê os primeiros [`MAX_MS`] do vídeo a [`BASE_FPS`] quadros por segundo, já encaixados.
#[cfg(windows)]
pub fn read_frames(path: &std::path::Path) -> Result<Vec<Frame>, String> {
    mf::read_frames(path, MAX_MS, BASE_FPS)
}

#[cfg(not(windows))]
pub fn read_frames(_path: &std::path::Path) -> Result<Vec<Frame>, String> {
    Err("Figurinha de vídeo só no Windows, por enquanto.".into())
}

#[cfg(windows)]
mod mf {
    use std::path::Path;

    use image::RgbaImage;
    use windows::Win32::Media::MediaFoundation::{
        IMFMediaType, IMFSourceReader, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
        MF_MT_SUBTYPE, MF_MT_VIDEO_ROTATION, MF_SOURCE_READER_ALL_STREAMS,
        MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
        MF_SOURCE_READERF_ENDOFSTREAM, MF_VERSION, MFCreateAttributes, MFCreateMediaType,
        MFCreateSourceReaderFromURL, MFMediaType_Video, MFSTARTUP_FULL, MFShutdown, MFStartup,
        MFVideoFormat_RGB32,
    };
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::HSTRING;

    use super::{Frame, fit};

    fn err(context: &str) -> impl Fn(windows::core::Error) -> String + '_ {
        move |e| format!("{context}: {}", e.message())
    }

    /// Desliga o Media Foundation ao sair, mesmo com erro.
    struct Session;

    impl Drop for Session {
        fn drop(&mut self) {
            // SAFETY: par do `MFStartup` bem-sucedido abaixo.
            let _ = unsafe { MFShutdown() };
        }
    }

    pub fn read_frames(path: &Path, max_ms: u32, fps: u32) -> Result<Vec<super::Frame>, String> {
        // SAFETY: inicialização de COM/MF nesta thread (de `spawn_blocking`); `S_FALSE` (já
        // inicializado) também serve.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(err("Media Foundation indisponível"))?;
        }
        let _session = Session;
        // SAFETY: chamadas COM com objetos válidos durante a função.
        unsafe { read(path, max_ms, fps) }
    }

    unsafe fn read(path: &Path, max_ms: u32, fps: u32) -> Result<Vec<super::Frame>, String> {
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let reader: IMFSourceReader = unsafe {
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 1).map_err(err("Media Foundation"))?;
            let attributes = attributes.ok_or("Media Foundation sem atributos")?;
            // Converte qualquer formato para RGB32 (o decodificador sozinho entrega NV12).
            attributes
                .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
                .map_err(err("Media Foundation"))?;
            let url = HSTRING::from(path.as_os_str());
            let reader = MFCreateSourceReaderFromURL(&url, &attributes)
                .map_err(err("Não deu para abrir o vídeo"))?;
            reader
                .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
                .map_err(err("Vídeo"))?;
            reader
                .SetStreamSelection(stream, true)
                .map_err(err("O arquivo não tem vídeo"))?;
            let wanted: IMFMediaType = MFCreateMediaType().map_err(err("Vídeo"))?;
            wanted
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(err("Vídeo"))?;
            wanted
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(err("Vídeo"))?;
            reader
                .SetCurrentMediaType(stream, None, &wanted)
                .map_err(err("Esse formato de vídeo não é suportado"))?;
            reader
        };
        let current = unsafe { reader.GetCurrentMediaType(stream) }.map_err(err("Vídeo"))?;
        let size = unsafe { current.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(err("Vídeo"))?;
        let (width, height) = ((size >> 32) as u32, (size & 0xFFFF_FFFF) as u32);
        if width == 0 || height == 0 {
            return Err("O vídeo não informa o tamanho dos quadros.".into());
        }
        let stride = unsafe { current.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
            .map(|s| s as i32)
            .unwrap_or((width * 4) as i32);
        let rotation = unsafe { current.GetUINT32(&MF_MT_VIDEO_ROTATION) }.unwrap_or(0);

        let interval_ms = 1000 / fps;
        let mut frames = Vec::new();
        let mut next_ms = 0u32;
        loop {
            let mut flags = 0u32;
            let mut timestamp = 0i64;
            let mut sample = None;
            unsafe {
                reader.ReadSample(
                    stream,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut timestamp),
                    Some(&mut sample),
                )
            }
            .map_err(err("Não deu para ler o vídeo"))?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
            let Some(sample) = sample else {
                continue;
            };
            let at_ms = u32::try_from(timestamp.max(0) / 10_000).unwrap_or(u32::MAX);
            if at_ms >= max_ms {
                break;
            }
            if at_ms < next_ms {
                continue;
            }
            let buffer = unsafe { sample.ConvertToContiguousBuffer() }.map_err(err("Vídeo"))?;
            let mut data = std::ptr::null_mut();
            let mut length = 0u32;
            unsafe { buffer.Lock(&mut data, None, Some(&mut length)) }.map_err(err("Vídeo"))?;
            // SAFETY: `Lock` entrega `length` bytes válidos até o `Unlock`.
            let bytes = unsafe { std::slice::from_raw_parts(data, length as usize) };
            let image = to_rgba(bytes, width, height, stride);
            let _ = unsafe { buffer.Unlock() };
            let image = match image {
                Some(image) => rotate(image, rotation),
                None => continue,
            };
            frames.push(Frame {
                image: fit(&image),
                at_ms: frames.len() as u32 * interval_ms,
            });
            next_ms = at_ms.saturating_add(interval_ms);
        }
        if frames.is_empty() {
            return Err("Não deu para ler nenhum quadro do vídeo.".into());
        }
        Ok(frames)
    }

    /// RGB32 do Media Foundation é BGRX; linhas de baixo para cima quando o stride é negativo.
    fn to_rgba(bytes: &[u8], width: u32, height: u32, stride: i32) -> Option<RgbaImage> {
        let row = stride.unsigned_abs() as usize;
        let (w, h) = (width as usize, height as usize);
        if row < w * 4 || bytes.len() < row * h {
            return None;
        }
        let mut out = RgbaImage::new(width, height);
        for y in 0..h {
            let source_y = if stride < 0 { h - 1 - y } else { y };
            let line = &bytes[source_y * row..source_y * row + w * 4];
            for (x, px) in line.as_chunks::<4>().0.iter().enumerate() {
                out.put_pixel(x as u32, y as u32, image::Rgba([px[2], px[1], px[0], 255]));
            }
        }
        Some(out)
    }

    /// Vídeo de celular gravado em pé vem deitado, com a rotação só nos metadados.
    fn rotate(image: RgbaImage, degrees: u32) -> RgbaImage {
        match degrees {
            90 => image::imageops::rotate90(&image),
            180 => image::imageops::rotate180(&image),
            270 => image::imageops::rotate270(&image),
            _ => image,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(n: u32, noisy: bool) -> Vec<Frame> {
        (0..n)
            .map(|i| Frame {
                image: RgbaImage::from_fn(SIDE, SIDE, |x, y| {
                    let v = if noisy {
                        (x.wrapping_mul(31) ^ y.wrapping_mul(17) ^ i.wrapping_mul(97)) as u8
                    } else {
                        (i * 20) as u8
                    };
                    image::Rgba([v, 255 - v, (x / 2) as u8, 255])
                }),
                at_ms: i * (1000 / BASE_FPS),
            })
            .collect()
    }

    #[test]
    fn simple_clip_becomes_an_animated_webp_under_the_limit() {
        let webp = encode(&frames(24, false)).unwrap();
        assert!(webp.len() <= MAX_BYTES);
        assert_eq!(&webp[0..4], b"RIFF");
        assert_eq!(&webp[12..16], b"VP8X");
        assert_ne!(webp[20] & 0x02, 0, "marca de animação");
    }

    #[test]
    fn frames_are_fitted_into_a_transparent_square() {
        let wide = RgbaImage::from_pixel(1920, 1080, image::Rgba([10, 20, 30, 255]));
        let fitted = fit(&wide);
        assert_eq!(fitted.dimensions(), (SIDE, SIDE));
        assert_eq!(fitted.get_pixel(0, 0)[3], 0, "faixa transparente em cima");
        assert_eq!(fitted.get_pixel(256, 256), &image::Rgba([10, 20, 30, 255]));
    }

    #[test]
    fn empty_video_is_an_error() {
        assert!(encode(&[]).is_err());
    }
}
