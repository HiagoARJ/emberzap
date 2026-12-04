//! Ícone do programa escolhido nas configurações (`appIcon`), aplicado em tempo de execução
//! na janela (`ICON_SMALL` pelo Tauri e `ICON_BIG` direto pelo Win32 — o botão da barra de
//! tarefas e o Alt+Tab usam o grande) e na bandeja.
//!
//! - Variantes embutidas: `icons/variants/<id>.png` (256) e `<id>-32.png`, incluídas pelo
//!   `build.rs` com `include_bytes!` só se existirem na compilação. Variante ausente cai na
//!   `default`, e esta no ícone base (`icons/128x128@2x.png` e `icons/32x32.png`).
//! - `custom`: `data_dir/icon/custom.png` e `custom-32.png` (de `import_app_icon`), lidos do
//!   disco; se faltarem ou forem inválidos, cai no `default` com aviso no log.
//!
//! Fora da janela: bandeja aqui mesmo; botão da barra de tarefas e o ícone do `.exe` no
//! Explorer em `shell_icon.rs`. O das notificações (`IconUri` do AUMID, ver `toast.rs`)
//! continua a marca.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use image::RgbaImage;
use image::imageops::FilterType;
use tauri::image::Image;
use tauri::{AppHandle, Manager};

use crate::dto::{AppIconId, Settings};
use crate::imports::{CUSTOM_ICON_SMALL, ICON_SMALL_SIZE};
use crate::state::{AppState, lock};

/// Uma variante embutida: `None` quando o PNG não existia na compilação.
struct Variant {
    id: &'static str,
    /// `icons/variants/<id>.png` (256 px).
    big: Option<&'static [u8]>,
    /// `icons/variants/<id>-32.png`.
    small: Option<&'static [u8]>,
}

// `const VARIANTS: &[Variant]`, gerado pelo `build.rs`.
include!(concat!(env!("OUT_DIR"), "/icon_variants.rs"));

const BASE_BIG: &[u8] = include_bytes!("../icons/128x128@2x.png");
const BASE_SMALL: &[u8] = include_bytes!("../icons/32x32.png");
/// Marca da bandeja (com o ícone "Padrão") e das notificações: o Emblema Z em 32 px.
const BRAND_TRAY: &[u8] = include_bytes!("../icons/brand-32.png");

/// Ícone da bandeja com o "Padrão": a marca. Com outro ícone escolhido, `apply` troca.
pub fn tray_icon() -> Option<Image<'static>> {
    decode(BRAND_TRAY).map(|i| to_image(&i))
}

pub struct Icons {
    pub big: RgbaImage,
    pub small: RgbaImage,
    /// Para o log: de onde saiu.
    pub source: String,
}

/// O que foi aplicado por último; `set_settings` só reaplica se mudar. Para `custom` entra a
/// data do arquivo, porque reimportar grava por cima do mesmo `custom.png`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedIcon {
    id: AppIconId,
    custom: Option<(PathBuf, Option<SystemTime>)>,
}

fn applied_key(settings: &Settings) -> AppliedIcon {
    let custom = (settings.app_icon == AppIconId::Custom).then(|| {
        let path = PathBuf::from(settings.custom_icon_path.clone().unwrap_or_default());
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        (path, modified)
    });
    AppliedIcon {
        id: settings.app_icon,
        custom,
    }
}

fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    image::load_from_memory(bytes).ok().map(|i| i.to_rgba8())
}

fn shrink(image: &RgbaImage, size: u32) -> RgbaImage {
    if image.width() == size && image.height() == size {
        image.clone()
    } else {
        image::imageops::resize(image, size, size, FilterType::Lanczos3)
    }
}

fn embedded(id: &str) -> Option<Icons> {
    let variant = VARIANTS.iter().find(|v| v.id == id)?;
    let big = decode(variant.big?).or_else(|| {
        log::warn!("icons/variants/{id}.png embutido não é um PNG válido");
        None
    })?;
    let small = variant
        .small
        .and_then(decode)
        .unwrap_or_else(|| shrink(&big, ICON_SMALL_SIZE));
    Some(Icons {
        big,
        small,
        source: format!("variante \"{id}\""),
    })
}

/// O ícone base do app (sempre existe: é o mesmo do `.exe`).
fn base() -> Icons {
    let big = decode(BASE_BIG).unwrap_or_else(|| RgbaImage::new(256, 256));
    let small = decode(BASE_SMALL).unwrap_or_else(|| shrink(&big, ICON_SMALL_SIZE));
    Icons {
        big,
        small,
        source: "ícone base (icons/128x128@2x.png)".into(),
    }
}

fn builtin(id: AppIconId) -> Icons {
    if let Some(icons) = embedded(id.as_str()) {
        return icons;
    }
    if id != AppIconId::Default {
        log::warn!(
            "a variante de ícone \"{}\" não foi embutida nesta compilação \
             (icons/variants/{}.png ausente); usando a padrão",
            id.as_str(),
            id.as_str()
        );
    }
    embedded(AppIconId::Default.as_str()).unwrap_or_else(base)
}

fn custom(path: &Path) -> anyhow::Result<Icons> {
    let big = image::open(path)?.to_rgba8();
    let small_path = path.with_file_name(CUSTOM_ICON_SMALL);
    let small = image::open(&small_path)
        .map(|i| i.to_rgba8())
        .unwrap_or_else(|_| shrink(&big, ICON_SMALL_SIZE));
    Ok(Icons {
        big,
        small,
        source: format!("personalizado ({})", path.display()),
    })
}

/// Imagens do ícone escolhido; nunca falha (no pior caso, o ícone base).
pub fn resolve(settings: &Settings) -> Icons {
    if settings.app_icon != AppIconId::Custom {
        return builtin(settings.app_icon);
    }
    let result = match settings.custom_icon_path.as_deref() {
        Some(path) => custom(Path::new(path)),
        None => Err(anyhow::anyhow!("nenhuma imagem importada")),
    };
    result.unwrap_or_else(|e| {
        log::warn!("ícone personalizado indisponível, usando o padrão: {e:#}");
        builtin(AppIconId::Default)
    })
}

fn to_image(image: &RgbaImage) -> Image<'static> {
    Image::new_owned(image.as_raw().clone(), image.width(), image.height())
}

/// Aplica o ícone das configurações atuais se ele mudou desde a última vez.
pub fn apply_if_changed(app: &AppHandle) {
    let state = app.state::<AppState>();
    let key = applied_key(&state.settings());
    if lock(&state.applied_icon).as_ref() == Some(&key) {
        return;
    }
    apply(app);
}

/// Aplica o ícone das configurações atuais na janela (e, por ela, na barra de tarefas).
pub fn apply(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = state.settings();
    let key = applied_key(&settings);
    let icons = resolve(&settings);
    if let Some(window) = crate::window::main_window(app) {
        if let Err(e) = window.set_icon(to_image(&icons.small)) {
            log::warn!("não deu para trocar o ícone da janela: {e}");
        }
        #[cfg(windows)]
        if let Some(hwnd) = crate::window::hwnd(&window) {
            win::set_big_icon(app, hwnd, &icons.big);
        }
    }
    // Fora da janela: bandeja, botão da barra de tarefas e o `.exe` no Explorer. No "Padrão"
    // a bandeja fica com a marca e a barra/Explorer com o ícone original do `.exe`.
    let is_default = settings.app_icon == AppIconId::Default;
    if let Some(tray) = app.tray_by_id(crate::tray::ID) {
        let icon = if is_default {
            tray_icon()
        } else {
            Some(to_image(&icons.small))
        };
        if let Err(e) = tray.set_icon(icon) {
            log::warn!("não deu para trocar o ícone da bandeja: {e}");
        }
    }
    let ico = crate::shell_icon::ico_bytes((!is_default).then_some((&icons.big, &icons.small)));
    crate::shell_icon::apply(app, ico, is_default);
    log::info!("ícone do programa aplicado: {}", icons.source);
    *lock(&state.applied_icon) = Some(key);
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::sync::Mutex;

    use image::RgbaImage;
    use tauri::AppHandle;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIcon, DestroyIcon, GetSystemMetrics, HICON, ICON_BIG, SM_CXICON, SendMessageW,
        WM_SETICON,
    };

    use crate::state::lock;

    /// `HICON` grande em uso (0 = nenhum nosso); destruído quando outro o substitui.
    static CURRENT: Mutex<isize> = Mutex::new(0);

    /// `WM_SETICON(ICON_BIG)`. O Tauri só define o `ICON_SMALL`; sem o grande o Windows estica
    /// o pequeno (ou usa o do `.exe`) no botão da barra de tarefas e no Alt+Tab.
    pub fn set_big_icon(app: &AppHandle, hwnd: isize, image: &RgbaImage) {
        // SAFETY: função sem pré-condições.
        let size = unsafe { GetSystemMetrics(SM_CXICON) }.clamp(16, 256) as u32;
        let mut bgra = super::shrink(image, size).into_raw();
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let run = move || {
            // Máscara AND monocromática (linhas alinhadas a 16 bits), toda zero: quem manda é o
            // canal alfa da imagem de 32 bits.
            let row = size.div_ceil(16) as usize * 2;
            let mask = vec![0u8; row * size as usize];
            // SAFETY: `mask` e `bgra` têm o tamanho que `CreateIcon` lê para `size`×`size`.
            let icon = unsafe {
                CreateIcon(
                    None,
                    size as i32,
                    size as i32,
                    1,
                    32,
                    mask.as_ptr(),
                    bgra.as_ptr(),
                )
            };
            let icon = match icon {
                Ok(icon) => icon,
                Err(e) => {
                    log::warn!("CreateIcon falhou: {e}");
                    return;
                }
            };
            // SAFETY: `hwnd` é a janela principal, viva enquanto o app roda.
            unsafe {
                SendMessageW(
                    HWND(hwnd as *mut c_void),
                    WM_SETICON,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(icon.0 as isize)),
                );
            }
            let old = std::mem::replace(&mut *lock(&CURRENT), icon.0 as isize);
            if old != 0 {
                // SAFETY: criado por nós e já substituído na janela.
                let _ = unsafe { DestroyIcon(HICON(old as *mut c_void)) };
            }
        };
        // Na thread da janela; daqui o `SendMessageW` não espera por ninguém.
        if let Err(e) = app.run_on_main_thread(run) {
            log::warn!("não deu para trocar o ícone grande: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_icon_is_valid_and_every_id_resolves() {
        let icons = base();
        assert!(icons.big.width() >= 128);
        assert_eq!(icons.small.dimensions(), (32, 32));
        for id in [
            AppIconId::Default,
            AppIconId::Graphite,
            AppIconId::Light,
            AppIconId::Ocean,
            AppIconId::Sunset,
            AppIconId::Mono,
            AppIconId::Classic,
        ] {
            assert!(VARIANTS.iter().any(|v| v.id == id.as_str()), "{id:?}");
            let icons = builtin(id);
            assert!(icons.big.width() > 0 && icons.small.width() > 0);
        }
    }

    #[test]
    fn missing_custom_icon_falls_back_to_default() {
        let settings = Settings {
            app_icon: AppIconId::Custom,
            custom_icon_path: Some(
                std::env::temp_dir()
                    .join("emberzap-nao-existe")
                    .join("custom.png")
                    .to_string_lossy()
                    .into(),
            ),
            ..Settings::default()
        };
        let icons = resolve(&settings);
        assert!(
            !icons.source.starts_with("personalizado"),
            "{}",
            icons.source
        );
    }

    #[test]
    fn imported_custom_icon_is_used() {
        let dir = std::env::temp_dir().join(format!("emberzap-icon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("in.png");
        RgbaImage::from_pixel(100, 80, image::Rgba([0, 200, 0, 255]))
            .save(&source)
            .unwrap();
        let path = crate::imports::import_app_icon(&source, &dir.join("icon")).unwrap();
        let settings = Settings {
            app_icon: AppIconId::Custom,
            custom_icon_path: Some(path.to_string_lossy().into()),
            ..Settings::default()
        };
        let icons = resolve(&settings);
        assert!(icons.source.starts_with("personalizado"));
        assert_eq!(icons.big.dimensions(), (256, 256));
        assert_eq!(icons.small.dimensions(), (32, 32));
        assert_eq!(icons.small.get_pixel(16, 16).0, [0, 200, 0, 255]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
