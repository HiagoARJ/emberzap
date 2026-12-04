//! Janela sem moldura com vidro real (Mica, com Acrylic e fundo sólido de reserva), tema,
//! selo de não lidas e "mostrar a janela".
//!
//! Mesma abordagem do Relay: o `tauri.conf.json` cria a janela com `decorations: false` e
//! `transparent: true`, o DWM pinta o material por trás da interface e a interface desenha a
//! barra de título (arrastar/maximizar/fechar pela API de janela do Tauri, liberada em
//! `capabilities/default.json`). Aqui ficam:
//!
//! 1. o material: Mica (`DWMSBT_MAINWINDOW`, desenhado pelo compositor); se não existir,
//!    Acrylic; se nada der, `none` e um fundo sólido do tema;
//! 2. cantos arredondados (`DWMWA_WINDOW_CORNER_PREFERENCE`), que o DWM não aplica sozinho
//!    numa janela sem moldura;
//! 3. a borda/sombra escura (`DWMWA_USE_IMMERSIVE_DARK_MODE` + `DWMWA_BORDER_COLOR`).
//!
//! A janela nasce escondida (`visible: false`) e só aparece depois do material aplicado,
//! para não piscar um quadro branco.

use tauri::{AppHandle, Manager, WebviewWindow};

use crate::dto::{Settings, ThemeMode, WindowEffect};
use crate::state::{AppState, lock};

pub const MAIN: &str = "main";

pub fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN)
}

/// Mostra, restaura e foca a janela principal.
pub fn show_main(app: &AppHandle) {
    if let Some(window) = main_window(app) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        sync_webview(app);
    }
}

/// Último estado avisado ao WebView2 (evita repetir a cada `Resized`).
static WEBVIEW_ACTIVE: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);

/// Avisa o WebView2 se a janela está à vista. Ele só devolve a memória da placa de vídeo (e
/// enxuga o resto) quando o programa diz que a tela não está à vista, e o `wry` não diz isso ao
/// minimizar nem ao esconder na bandeja: minimizado, o app segurava ~230 MB de GPU contra ~27 MB
/// do WhatsApp oficial. Fora de vista: `IsVisible = false` e uso de memória baixo; à vista: o
/// normal. O JavaScript continua rodando (eventos e notificações não dependem da tela).
pub fn sync_webview(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    let active = window.is_visible().unwrap_or(true) && !window.is_minimized().unwrap_or(false);
    {
        let mut last = lock(&WEBVIEW_ACTIVE);
        if *last == Some(active) {
            return;
        }
        *last = Some(active);
    }
    #[cfg(windows)]
    {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_19,
        };
        use windows::core::Interface;
        let result = window.with_webview(move |webview| {
            let controller = webview.controller();
            // SAFETY: chamadas COM no thread da interface (o `with_webview` roda lá), com o
            // controlador vivo enquanto a janela existir.
            unsafe {
                if let Err(e) = controller.SetIsVisible(active) {
                    log::warn!("WebView2 SetIsVisible({active}): {e}");
                }
                let level = if active {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                };
                if let Ok(core) = controller.CoreWebView2()
                    && let Ok(core) = core.cast::<ICoreWebView2_19>()
                    && let Err(e) = core.SetMemoryUsageTargetLevel(level)
                {
                    log::warn!("WebView2 SetMemoryUsageTargetLevel: {e}");
                }
            }
            log::debug!(
                "WebView2 {}",
                if active { "à vista" } else { "fora de vista" }
            );
        });
        if let Err(e) = result {
            log::warn!("não deu para avisar o WebView2 da visibilidade: {e}");
        }
    }
}

#[cfg(windows)]
pub fn hwnd(window: &WebviewWindow) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

#[cfg(windows)]
mod dwm {
    use std::ffi::c_void;

    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_ROUND, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
    };

    /// `false` quando a versão do Windows não conhece o atributo (esperado em máquinas antigas).
    fn set<T>(hwnd: isize, attr: DWMWINDOWATTRIBUTE, value: &T) -> bool {
        // SAFETY: `hwnd` é de uma janela viva e passamos o tamanho exato de `T`.
        unsafe {
            DwmSetWindowAttribute(
                HWND(hwnd as *mut c_void),
                attr,
                std::ptr::from_ref(value).cast(),
                size_of::<T>() as u32,
            )
        }
        .is_ok()
    }

    pub fn frame(hwnd: isize, dark: bool) {
        set(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND);
        set(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &u32::from(dark));
        // Borda sutil na cor do vidro (0x00BBGGRR), não na cor de destaque.
        let border: u32 = if dark { 0x0024_1C18 } else { 0x00E6_E2DC };
        set(hwnd, DWMWA_BORDER_COLOR, &border);
    }
}

/// Fundo opaco quando não há vidro (a interface pinta o resto).
fn solid(dark: bool) -> tauri::window::Color {
    if dark {
        tauri::window::Color(17, 20, 24, 255)
    } else {
        tauri::window::Color(240, 242, 245, 255)
    }
}

fn is_dark(window: &WebviewWindow, theme: ThemeMode) -> bool {
    match theme {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => !matches!(window.theme(), Ok(tauri::Theme::Light)),
    }
}

/// Aplica tema e material; devolve o material que ficou valendo.
pub fn apply(window: &WebviewWindow, settings: &Settings) -> WindowEffect {
    // Tema da janela fixo (exceto "sistema"): senão o `tao` reaplica o claro/escuro do Windows
    // a cada WM_SETTINGCHANGE e o vidro claro aparece atrás de uma interface escura.
    let theme = match settings.theme {
        ThemeMode::Dark => Some(tauri::Theme::Dark),
        ThemeMode::Light => Some(tauri::Theme::Light),
        ThemeMode::System => None,
    };
    let _ = window.set_theme(theme);
    let dark = is_dark(window, settings.theme);
    apply_effect(window, settings.effect, dark)
}

#[cfg(windows)]
fn apply_effect(window: &WebviewWindow, wanted: WindowEffect, dark: bool) -> WindowEffect {
    if let Some(hwnd) = hwnd(window) {
        dwm::frame(hwnd, dark);
    }
    let _ = window_vibrancy::clear_mica(window);
    let _ = window_vibrancy::clear_acrylic(window);
    if wanted == WindowEffect::None {
        let _ = window.set_background_color(Some(solid(dark)));
        return WindowEffect::None;
    }
    let _ = window.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
    if wanted == WindowEffect::Mica && window_vibrancy::apply_mica(window, Some(dark)).is_ok() {
        return WindowEffect::Mica;
    }
    // Acrylic: no Windows 11 é `DWMSBT_TRANSIENTWINDOW`; no 10 é a API antiga, que pede uma
    // tintura (senão o desfoque sai cinza).
    let tint: window_vibrancy::Color = if dark {
        (18, 20, 24, 190)
    } else {
        (248, 248, 250, 190)
    };
    if window_vibrancy::apply_acrylic(window, Some(tint)).is_ok() {
        return WindowEffect::Acrylic;
    }
    let _ = window.set_background_color(Some(solid(dark)));
    WindowEffect::None
}

#[cfg(not(windows))]
fn apply_effect(window: &WebviewWindow, _wanted: WindowEffect, dark: bool) -> WindowEffect {
    let _ = window.set_background_color(Some(solid(dark)));
    WindowEffect::None
}

/// Reaplica a partir das configurações atuais e guarda o resultado no estado.
pub fn reapply(app: &AppHandle) -> WindowEffect {
    let state = app.state::<AppState>();
    let settings = state.settings();
    let effect = main_window(app).map_or(WindowEffect::None, |w| apply(&w, &settings));
    *lock(&state.effect) = effect;
    effect
}

/// Selo de não lidas sobre o botão da barra de tarefas.
pub fn set_taskbar_badge(app: &AppHandle, count: u32) {
    #[cfg(windows)]
    {
        let Some(window) = main_window(app) else {
            return;
        };
        let Some(hwnd) = hwnd(&window) else {
            return;
        };
        // Chamada COM (ITaskbarList3): na thread principal, que já está em STA.
        let _ = app.run_on_main_thread(move || ferrozap_desktop::set_taskbar_badge(hwnd, count));
    }
    #[cfg(not(windows))]
    {
        let _ = (app, count);
    }
}
