//! Selo de não lidas e piscar do botão na barra de tarefas.

#[cfg(not(windows))]
pub(crate) fn set_badge(_hwnd: isize, _unread: u32) {}

#[cfg(not(windows))]
pub(crate) fn flash(_hwnd: isize, _on: bool) {}

#[cfg(windows)]
pub(crate) use windows_impl::{flash, set_badge};

#[cfg(windows)]
mod windows_impl {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use anyhow::Context as _;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIcon, DestroyIcon, FLASHW_STOP, FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO,
        FlashWindowEx, HICON,
    };
    use windows::core::{HSTRING, PCWSTR};

    use crate::icon::{AppIcon, draw_badge};

    const BADGE_SIZE: u32 = 32;

    /// Último valor aplicado por janela, para a interface poder chamar a cada quadro
    /// sem refazer a chamada COM.
    static APPLIED: Mutex<Option<HashMap<isize, u32>>> = Mutex::new(None);

    pub(crate) fn set_badge(hwnd: isize, unread: u32) {
        let shown = unread.min(10);
        {
            let Ok(mut applied) = APPLIED.lock() else {
                return;
            };
            let map = applied.get_or_insert_with(HashMap::new);
            if map.get(&hwnd) == Some(&shown) {
                return;
            }
            map.insert(hwnd, shown);
        }
        // Em caso de falha o valor continua em cache de propósito: tentar de novo a cada
        // quadro só repetiria o aviso; a próxima mudança de contagem tenta outra vez.
        if let Err(err) = apply_overlay(HWND(hwnd as *mut _), unread) {
            log::warn!("falha ao atualizar o selo da barra de tarefas: {err:#}");
        }
    }

    fn apply_overlay(hwnd: HWND, unread: u32) -> anyhow::Result<()> {
        // A thread da interface do winit já está em STA (OleInitialize); aqui só
        // incrementamos a contagem, ou inicializamos se for outra thread.
        let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let result = (|| {
            let taskbar: ITaskbarList3 =
                unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) }
                    .context("CoCreateInstance(TaskbarList)")?;
            unsafe { taskbar.HrInit() }.context("HrInit")?;
            if unread == 0 {
                unsafe { taskbar.SetOverlayIcon(hwnd, HICON::default(), PCWSTR::null()) }
                    .context("SetOverlayIcon")?;
                return Ok(());
            }
            let icon = create_icon(&draw_badge(unread, BADGE_SIZE))?;
            let description = HSTRING::from(if unread == 1 {
                "1 mensagem não lida".to_owned()
            } else {
                format!("{unread} mensagens não lidas")
            });
            let set = unsafe { taskbar.SetOverlayIcon(hwnd, icon, PCWSTR(description.as_ptr())) };
            // A barra de tarefas guarda sua própria cópia do ícone.
            let _ = unsafe { DestroyIcon(icon) };
            set.context("SetOverlayIcon")
        })();
        if initialized {
            unsafe { CoUninitialize() };
        }
        result
    }

    fn create_icon(image: &AppIcon) -> anyhow::Result<HICON> {
        let bgra: Vec<u8> = image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, a]| [b, g, r, a])
            .collect();
        // Máscara AND de 1 bit, linhas alinhadas a 16 bits; zerada porque o alfa manda.
        let mask_row = image.width.div_ceil(16) as usize * 2;
        let mask = vec![0u8; mask_row * image.height as usize];
        unsafe {
            CreateIcon(
                None,
                image.width as i32,
                image.height as i32,
                1,
                32,
                mask.as_ptr(),
                bgra.as_ptr(),
            )
        }
        .context("CreateIcon")
    }

    pub(crate) fn flash(hwnd: isize, on: bool) {
        let info = FLASHWINFO {
            cbSize: size_of::<FLASHWINFO>() as u32,
            hwnd: HWND(hwnd as *mut _),
            // TIMERNOFG: pisca até a janela vir para frente, e então para sozinho.
            dwFlags: if on {
                FLASHW_TRAY | FLASHW_TIMERNOFG
            } else {
                FLASHW_STOP
            },
            uCount: 0,
            dwTimeout: 0,
        };
        // O retorno só indica o estado anterior da janela, não erro.
        let _ = unsafe { FlashWindowEx(&info) };
    }
}
