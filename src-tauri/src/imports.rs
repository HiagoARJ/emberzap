//! Imagens que o usuário escolhe para personalizar o app, copiadas para a pasta de dados:
//!
//! - fundos de conversa em `data_dir/backgrounds/<sha256 do conteúdo>.<jpg|png>`, reduzidos a
//!   no máximo 2560 px no lado maior (JPEG q88; PNG quando há transparência). O nome pelo
//!   conteúdo faz a mesma imagem importada duas vezes virar um arquivo só;
//! - o ícone do programa em `data_dir/icon/custom.png` (256×256) e `custom-32.png`, recortado
//!   ao centro em quadrado.
//!
//! Os fundos que nenhuma configuração usa mais são apagados por `clean_backgrounds` (a cada
//! `set_settings` e na abertura). Um fundo recém-importado que a interface ainda não gravou nas
//! configurações fica protegido em `AppState::pending_backgrounds` até o fim da sessão.
//!
//! Tudo aqui é bloqueante (decodificar e redimensionar): os comandos chamam em `spawn_blocking`.

use std::collections::HashSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, anyhow, bail};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, ImageReader, RgbaImage};
use sha2::{Digest as _, Sha256};

use crate::dto::Settings;
use crate::state::{AppState, lock};

/// Lado maior de um fundo importado.
pub const MAX_BACKGROUND_SIDE: u32 = 2560;
const JPEG_QUALITY: u8 = 88;
/// Arquivo de origem maior que isso nem é lido (fotos de câmera ficam bem abaixo).
const MAX_SOURCE_BYTES: u64 = 100 * 1024 * 1024;

pub const ICON_SIZE: u32 = 256;
pub const ICON_SMALL_SIZE: u32 = 32;
pub const CUSTOM_ICON: &str = "custom.png";
pub const CUSTOM_ICON_SMALL: &str = "custom-32.png";

const BACKGROUND_FORMATS: &[ImageFormat] = &[
    ImageFormat::Png,
    ImageFormat::Jpeg,
    ImageFormat::WebP,
    ImageFormat::Gif,
];
const ICON_FORMATS: &[ImageFormat] = &[
    ImageFormat::Png,
    ImageFormat::Jpeg,
    ImageFormat::WebP,
    ImageFormat::Ico,
];

fn format_names(formats: &[ImageFormat]) -> String {
    let names: Vec<&str> = formats
        .iter()
        .map(|f| match f {
            ImageFormat::Png => "PNG",
            ImageFormat::Jpeg => "JPG",
            ImageFormat::WebP => "WebP",
            ImageFormat::Gif => "GIF",
            ImageFormat::Ico => "ICO",
            _ => "?",
        })
        .collect();
    names.join(", ")
}

/// Lê e decodifica, conferindo o formato pelo conteúdo (não pela extensão). GIF animado vira
/// o primeiro quadro.
fn decode(source: &Path, formats: &[ImageFormat]) -> anyhow::Result<DynamicImage> {
    let meta = std::fs::metadata(source)
        .with_context(|| format!("Arquivo não encontrado: {}", source.display()))?;
    if !meta.is_file() {
        bail!("Não é um arquivo: {}", source.display());
    }
    if meta.len() > MAX_SOURCE_BYTES {
        bail!(
            "Imagem grande demais ({} MB; o máximo é {} MB).",
            meta.len() / (1024 * 1024),
            MAX_SOURCE_BYTES / (1024 * 1024)
        );
    }
    let bytes = std::fs::read(source)
        .with_context(|| format!("Não deu para abrir {}", source.display()))?;
    // Só pelos bytes mágicos: `ImageReader::with_guessed_format` cairia na extensão.
    let format = match image::guess_format(&bytes) {
        Ok(format) if formats.contains(&format) => format,
        _ => bail!(
            "Formato de imagem não suportado. Use {}.",
            format_names(formats)
        ),
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    // Limites padrão da crate (512 MB de memória): uma "bomba" de pixels falha em vez de travar.
    reader.limits(image::Limits::default());
    reader
        .decode()
        .map_err(|e| anyhow!("Não deu para ler a imagem (arquivo corrompido?): {e}"))
}

fn encode_png(image: &RgbaImage) -> anyhow::Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// Grava num temporário e renomeia: um arquivo pela metade nunca fica com o nome final.
fn write_atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("criando {}", dir.display()))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes).with_context(|| format!("gravando {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("gravando {}", path.display()))?;
    Ok(())
}

/// Fundo pronto para gravar: nome pelo conteúdo e os bytes já codificados.
#[derive(Debug)]
pub struct PreparedBackground {
    pub file_name: String,
    pub bytes: Vec<u8>,
}

impl PreparedBackground {
    /// Grava em `dir` (se a mesma imagem já estiver lá, só devolve o caminho).
    pub fn write_to(&self, dir: &Path) -> anyhow::Result<PathBuf> {
        let path = dir.join(&self.file_name);
        if !path.is_file() {
            write_atomic(&path, &self.bytes)?;
        }
        Ok(path)
    }
}

pub fn prepare_background(source: &Path) -> anyhow::Result<PreparedBackground> {
    let mut image = decode(source, BACKGROUND_FORMATS)?;
    if image.width().max(image.height()) > MAX_BACKGROUND_SIDE {
        // `resize` mantém a proporção dentro da caixa.
        image = image.resize(
            MAX_BACKGROUND_SIDE,
            MAX_BACKGROUND_SIDE,
            FilterType::Lanczos3,
        );
    }
    let transparent = image.color().has_alpha().then(|| image.to_rgba8());
    let (bytes, ext) = match transparent {
        Some(rgba) if rgba.pixels().any(|p| p.0[3] < u8::MAX) => (encode_png(&rgba)?, "png"),
        _ => {
            let mut out = Vec::new();
            JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
                .encode_image(&image.to_rgb8())
                .context("Não deu para converter a imagem")?;
            (out, "jpg")
        }
    };
    let digest = Sha256::digest(&bytes);
    let hash: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    Ok(PreparedBackground {
        file_name: format!("{hash}.{ext}"),
        bytes,
    })
}

/// Recorta ao centro, gera `custom.png` (256) e `custom-32.png` em `dir`; devolve o de 256.
pub fn import_app_icon(source: &Path, dir: &Path) -> anyhow::Result<PathBuf> {
    let image = decode(source, ICON_FORMATS)?;
    let (width, height) = (image.width(), image.height());
    let side = width.min(height);
    if side == 0 {
        bail!("Imagem vazia.");
    }
    let square = image.crop_imm((width - side) / 2, (height - side) / 2, side, side);
    let big = square
        .resize_exact(ICON_SIZE, ICON_SIZE, FilterType::Lanczos3)
        .to_rgba8();
    let small =
        image::imageops::resize(&big, ICON_SMALL_SIZE, ICON_SMALL_SIZE, FilterType::Lanczos3);
    let big_path = dir.join(CUSTOM_ICON);
    // O pequeno primeiro: quem vê o `custom.png` novo já encontra o par.
    write_atomic(&dir.join(CUSTOM_ICON_SMALL), &encode_png(&small)?)?;
    write_atomic(&big_path, &encode_png(&big)?)?;
    Ok(big_path)
}

/// Teto da fonte de emoji (a da Apple convertida passa de 100 MB).
const MAX_EMOJI_FONT_BYTES: u64 = 400 * 1024 * 1024;

/// Extensão pelo conteúdo (não pelo nome): TrueType, OpenType, coleção, WOFF e WOFF2.
fn font_extension(head: &[u8]) -> Option<&'static str> {
    match head.get(..4)? {
        [0x00, 0x01, 0x00, 0x00] | b"true" => Some("ttf"),
        b"OTTO" => Some("otf"),
        b"ttcf" => Some("ttc"),
        b"wOFF" => Some("woff"),
        b"wOF2" => Some("woff2"),
        _ => None,
    }
}

/// Copia a fonte de emoji para `dir/emoji-<hash>.<ext>` (o nome muda com o conteúdo, então o
/// WebView não reaproveita a anterior do cache) e apaga as importadas antes. Devolve o caminho.
pub fn import_emoji_font(source: &Path, dir: &Path) -> anyhow::Result<PathBuf> {
    let size = std::fs::metadata(source)
        .with_context(|| format!("Não deu para ler {}", source.display()))?
        .len();
    if size > MAX_EMOJI_FONT_BYTES {
        bail!("Arquivo grande demais para uma fonte de emoji (máx. 400 MB).");
    }
    let bytes =
        std::fs::read(source).with_context(|| format!("Não deu para ler {}", source.display()))?;
    let Some(ext) = font_extension(&bytes) else {
        bail!("Esse arquivo não é uma fonte (use .ttf, .otf, .ttc, .woff ou .woff2).");
    };
    let limit = crate::emoji_font::WEBFONT_LIMIT;
    let bytes = if bytes.len() > limit && (ext == "ttf" || ext == "otf") {
        match crate::emoji_font::shrink_bitmap_font(&bytes) {
            Ok(Some(small)) => {
                log::info!(
                    "fonte de emoji reduzida de {} MB para {} MB (um tamanho de bitmap)",
                    bytes.len() / 1_048_576,
                    small.len() / 1_048_576
                );
                small
            }
            Ok(None) => bytes,
            Err(e) => {
                log::warn!("não deu para reduzir a fonte de emoji: {e:#}");
                bytes
            }
        }
    } else {
        bytes
    };
    if bytes.len() > limit {
        bail!(
            "Fonte grande demais ({} MB): o WebView só aceita fontes de até 30 MB. Use uma versão menor da fonte.",
            bytes.len() / 1_048_576
        );
    }
    let digest = Sha256::digest(&bytes);
    let hash: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    std::fs::create_dir_all(dir).with_context(|| format!("criando {}", dir.display()))?;
    let path = dir.join(format!("emoji-{hash}.{ext}"));
    write_atomic(&path, &bytes)?;
    // Só uma fonte importada por vez: as anteriores saem (a em uso agora é a nova).
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if p != path && name.starts_with("emoji-") {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    Ok(path)
}

/// Reduz uma fonte de emoji já importada que passe do limite do WebView; falhas só vão ao log.
pub fn shrink_emoji_font_in_place(path: &Path) {
    let too_big = std::fs::metadata(path)
        .map(|m| m.len() > crate::emoji_font::WEBFONT_LIMIT as u64)
        .unwrap_or(false);
    if !too_big {
        return;
    }
    let result = std::fs::read(path)
        .map_err(anyhow::Error::from)
        .and_then(|bytes| crate::emoji_font::shrink_bitmap_font(&bytes));
    match result {
        Ok(Some(small)) => match write_atomic(path, &small) {
            Ok(()) => log::info!(
                "fonte de emoji reduzida para {} MB",
                small.len() / 1_048_576
            ),
            Err(e) => log::warn!("não deu para gravar a fonte de emoji reduzida: {e:#}"),
        },
        Ok(None) => log::warn!("fonte de emoji grande demais e sem bitmaps para reduzir"),
        Err(e) => log::warn!("não deu para reduzir a fonte de emoji: {e:#}"),
    }
}

/// Nome para comparar arquivos da mesma pasta (o NTFS não diferencia caixa).
pub fn name_key(name: &str) -> String {
    if cfg!(windows) {
        name.to_lowercase()
    } else {
        name.to_owned()
    }
}

/// Nomes dos arquivos de `dir` usados como imagem de fundo nas configurações.
pub fn referenced_backgrounds(settings: &Settings, dir: &Path) -> HashSet<String> {
    settings
        .backgrounds()
        .filter_map(|b| b.image_path.as_deref())
        .map(Path::new)
        .filter(|p| crate::settings::is_inside(p, dir))
        .filter_map(|p| p.file_name())
        .map(|n| name_key(&n.to_string_lossy()))
        .collect()
}

/// Apaga de `dir` os arquivos fora de `keep` (e os `.tmp` esquecidos); devolve quantos.
pub fn remove_unused(dir: &Path, keep: &HashSet<String>) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = name_key(&entry.file_name().to_string_lossy());
        // `.tmp` de uma importação em andamento é recente; os velhos sobraram de uma queda.
        if name.ends_with(".tmp") && !is_stale(&path) {
            continue;
        }
        if keep.contains(&name) {
            continue;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => removed += 1,
            Err(e) => log::warn!("não deu para apagar o fundo {}: {e}", path.display()),
        }
    }
    removed
}

fn is_stale(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age.as_secs() > 3600)
}

/// Apaga os fundos que nenhuma configuração usa. Lê as configurações e as importações
/// pendentes na hora (não uma cópia de quando foi agendado), para duas gravações seguidas não
/// apagarem o fundo que a mais nova acabou de escolher.
pub fn clean_backgrounds(state: &AppState) {
    let dir = crate::settings::backgrounds_dir(&state.data_dir);
    let keep = {
        let settings = lock(&state.settings);
        let mut keep = referenced_backgrounds(&settings, &dir);
        keep.extend(lock(&state.pending_backgrounds).iter().cloned());
        keep
    };
    let removed = remove_unused(&dir, &keep);
    if removed > 0 {
        log::info!("{removed} imagem(ns) de fundo sem uso apagada(s)");
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage, Rgba};

    use super::*;
    use crate::dto::{ChatBackground, ChatBackgroundKind};

    #[test]
    fn emoji_font_by_content_and_replaces_previous() {
        let dir = temp_dir("emoji-font");
        let src = dir.join("qualquer-nome.bin");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&src, [0x00, 0x01, 0x00, 0x00, 1, 2, 3]).unwrap();
        let fonts = dir.join("fonts");
        let first = import_emoji_font(&src, &fonts).unwrap();
        assert_eq!(first.extension().unwrap(), "ttf");
        std::fs::write(&src, b"wOF2-outra").unwrap();
        let second = import_emoji_font(&src, &fonts).unwrap();
        assert_eq!(second.extension().unwrap(), "woff2");
        assert!(!first.exists(), "a anterior sai");
        std::fs::write(&src, b"PNG\x00nao e fonte").unwrap();
        assert!(import_emoji_font(&src, &fonts).is_err());
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ferrozap-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn save(image: &DynamicImage, path: &Path, format: ImageFormat) {
        image.save_with_format(path, format).unwrap();
    }

    fn opaque(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
            Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        }))
    }

    #[test]
    fn big_opaque_background_becomes_resized_jpeg() {
        let dir = temp_dir("import-bg");
        let source = dir.join("foto.png");
        save(&opaque(3000, 1500), &source, ImageFormat::Png);
        let prepared = prepare_background(&source).unwrap();
        assert!(
            prepared.file_name.ends_with(".jpg"),
            "{}",
            prepared.file_name
        );
        assert_eq!(prepared.file_name.len(), 32 + 4);
        let out_dir = dir.join("backgrounds");
        let path = prepared.write_to(&out_dir).unwrap();
        let written = image::open(&path).unwrap();
        assert_eq!((written.width(), written.height()), (2560, 1280));
        // Mesmo conteúdo, mesmo arquivo.
        let again = prepare_background(&source)
            .unwrap()
            .write_to(&out_dir)
            .unwrap();
        assert_eq!(again, path);
        assert_eq!(std::fs::read_dir(&out_dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn transparent_background_stays_png_and_small_is_not_upscaled() {
        let dir = temp_dir("import-bg-alpha");
        let source = dir.join("logo.webp");
        let rgba = RgbaImage::from_fn(300, 200, |x, _| {
            Rgba([10, 20, 30, if x < 150 { 0 } else { 255 }])
        });
        save(&DynamicImage::ImageRgba8(rgba), &source, ImageFormat::WebP);
        let prepared = prepare_background(&source).unwrap();
        assert!(prepared.file_name.ends_with(".png"));
        let decoded = image::load_from_memory(&prepared.bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (300, 200));

        // Canal alfa todo opaco: vira JPEG.
        let source = dir.join("opaco.png");
        save(
            &DynamicImage::ImageRgba8(RgbaImage::from_pixel(64, 64, Rgba([1, 2, 3, 255]))),
            &source,
            ImageFormat::Png,
        );
        assert!(
            prepare_background(&source)
                .unwrap()
                .file_name
                .ends_with(".jpg")
        );

        // GIF (estático) e JPG também entram.
        for (name, format) in [("a.gif", ImageFormat::Gif), ("a.jpg", ImageFormat::Jpeg)] {
            let source = dir.join(name);
            save(&opaque(40, 30), &source, format);
            prepare_background(&source).unwrap();
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_sources_are_rejected_in_portuguese() {
        let dir = temp_dir("import-bad");
        let fake = dir.join("nao-e-imagem.png");
        std::fs::write(&fake, b"isto nao e uma imagem").unwrap();
        let error = format!("{:#}", prepare_background(&fake).unwrap_err());
        assert!(error.contains("Formato de imagem não suportado"), "{error}");
        let error = format!(
            "{:#}",
            prepare_background(&dir.join("sumiu.png")).unwrap_err()
        );
        assert!(error.contains("Arquivo não encontrado"), "{error}");
        // ICO serve para ícone, não para fundo; GIF o contrário.
        let ico = dir.join("a.ico");
        save(&opaque(32, 32), &ico, ImageFormat::Ico);
        assert!(prepare_background(&ico).is_err());
        let gif = dir.join("a.gif");
        save(&opaque(32, 32), &gif, ImageFormat::Gif);
        assert!(import_app_icon(&gif, &dir.join("icon")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn app_icon_is_center_cropped_square() {
        let dir = temp_dir("import-icon");
        // 300×100: a faixa do meio (x 100–199) é vermelha, as laterais azuis.
        let source = dir.join("wide.jpg");
        let wide = RgbImage::from_fn(300, 100, |x, _| {
            if (100..200).contains(&x) {
                Rgb([255, 0, 0])
            } else {
                Rgb([0, 0, 255])
            }
        });
        save(&DynamicImage::ImageRgb8(wide), &source, ImageFormat::Jpeg);
        let icon_dir = dir.join("icon");
        let path = import_app_icon(&source, &icon_dir).unwrap();
        assert_eq!(path, icon_dir.join(CUSTOM_ICON));
        let big = image::open(&path).unwrap().to_rgba8();
        assert_eq!(big.dimensions(), (256, 256));
        let corner = big.get_pixel(5, 5).0;
        assert!(
            corner[0] > 200 && corner[2] < 60,
            "recorte do centro: {corner:?}"
        );
        let small = image::open(icon_dir.join(CUSTOM_ICON_SMALL)).unwrap();
        assert_eq!((small.width(), small.height()), (32, 32));

        // ICO de entrada (o decodificador de ICO só aceita entradas RGBA, como as reais).
        let ico = dir.join("in.ico");
        save(
            &DynamicImage::ImageRgba8(opaque(64, 48).to_rgba8()),
            &ico,
            ImageFormat::Ico,
        );
        import_app_icon(&ico, &icon_dir).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unused_backgrounds_are_removed() {
        let dir = temp_dir("bg-clean");
        for name in [
            "usado.jpg",
            "velho.jpg",
            "pendente.png",
            "importando.jpg.tmp",
        ] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let mut settings = Settings::default();
        settings.chat_background_overrides.insert(
            "c".into(),
            ChatBackground {
                kind: ChatBackgroundKind::Image,
                image_path: Some(dir.join("usado.jpg").to_string_lossy().into()),
                ..ChatBackground::default()
            },
        );
        let mut keep = referenced_backgrounds(&settings, &dir);
        assert_eq!(keep.len(), 1);
        keep.insert(name_key("pendente.png"));
        assert_eq!(remove_unused(&dir, &keep), 1);
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["importando.jpg.tmp", "pendente.png", "usado.jpg"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
