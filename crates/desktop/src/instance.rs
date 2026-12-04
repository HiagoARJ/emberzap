//! Instância única por sessão de usuário.

/// Enquanto existir, outras chamadas a [`single_instance`](crate::single_instance)
/// com o mesmo `app_id` retornam `Ok(None)`.
#[derive(Debug)]
pub struct InstanceGuard {
    #[cfg(windows)]
    mapping: isize,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn object_name(app_id: &str) -> String {
    // `\` é reservado em nomes de objetos do kernel (fora do prefixo de namespace).
    let id: String = app_id
        .chars()
        .map(|c| if c == '\\' { '_' } else { c })
        .take(200)
        .collect();
    format!(r"Local\emberzap-instance-{id}")
}

#[cfg(not(windows))]
pub(crate) fn acquire(_app_id: &str) -> anyhow::Result<Option<InstanceGuard>> {
    Ok(Some(InstanceGuard {}))
}

#[cfg(not(windows))]
impl Drop for InstanceGuard {
    // Vazio, só para o tipo ter a mesma semântica de `drop` nas duas plataformas.
    fn drop(&mut self) {}
}

#[cfg(windows)]
pub(crate) use windows_impl::acquire;

#[cfg(windows)]
mod windows_impl {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    use anyhow::Context as _;
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM,
    };
    use windows::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
        PAGE_READWRITE, UnmapViewOfFile,
    };
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    use windows::core::{BOOL, HSTRING, PCWSTR};

    use super::{InstanceGuard, object_name};

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(HANDLE(self.mapping as *mut _)) };
        }
    }

    /// Um mapeamento de memória nomeado faz o papel do mutex e ainda carrega o PID
    /// da primeira instância, para a segunda achar a janela e trazê-la para frente.
    pub(crate) fn acquire(app_id: &str) -> anyhow::Result<Option<InstanceGuard>> {
        let name = HSTRING::from(object_name(app_id));
        let mapping = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                size_of::<u32>() as u32,
                PCWSTR(name.as_ptr()),
            )
        }
        .context("CreateFileMappingW")?;
        let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let guard = InstanceGuard {
            mapping: mapping.0 as isize,
        };

        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<u32>()) };
        if view.Value.is_null() {
            let err = windows::core::Error::from_thread();
            // Sem o PID ainda dá para garantir a exclusividade; só não ativamos a janela.
            log::warn!("MapViewOfFile falhou: {err}");
            return Ok((!already_running).then_some(guard));
        }
        // SAFETY: a visão tem pelo menos 4 bytes alinhados (granularidade de página).
        let pid_slot = unsafe { &*(view.Value as *const AtomicU32) };

        if !already_running {
            pid_slot.store(unsafe { GetCurrentProcessId() }, Ordering::Release);
            unmap(view);
            return Ok(Some(guard));
        }

        // A primeira instância pode ter acabado de criar o mapeamento e ainda não
        // ter gravado o PID.
        let mut pid = 0;
        for _ in 0..20 {
            pid = pid_slot.load(Ordering::Acquire);
            if pid != 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        unmap(view);
        drop(guard);
        if pid != 0 {
            activate_process_window(pid);
        }
        Ok(None)
    }

    fn unmap(view: MEMORY_MAPPED_VIEW_ADDRESS) {
        if let Err(err) = unsafe { UnmapViewOfFile(view) } {
            log::debug!("UnmapViewOfFile: {err}");
        }
    }

    struct Search {
        pid: u32,
        found: Option<HWND>,
    }

    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` aponta para o `Search` vivo em `activate_process_window`.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let is_top_level = unsafe { GetWindow(hwnd, GW_OWNER) }.is_err();
        if pid == search.pid && is_top_level && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            search.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }

    fn activate_process_window(pid: u32) {
        let mut search = Search { pid, found: None };
        // Retorna erro quando o callback interrompe a enumeração; é esperado.
        let _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize)) };
        let Some(hwnd) = search.found else {
            log::debug!("instância {pid} sem janela visível para ativar");
            return;
        };
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            // Funciona porque este processo acabou de ser iniciado pelo usuário e
            // ainda tem o direito de definir a janela em primeiro plano.
            if !SetForegroundWindow(hwnd).as_bool() {
                log::debug!("SetForegroundWindow recusado para a instância {pid}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_name_has_no_extra_backslashes() {
        assert_eq!(object_name(r"a\b"), r"Local\emberzap-instance-a_b");
    }

    #[test]
    fn second_acquire_in_same_process_is_rejected() {
        let id = format!("test-{}", std::process::id());
        let first = acquire(&id).expect("primeira");
        assert!(first.is_some());
        #[cfg(windows)]
        {
            assert!(acquire(&id).expect("segunda").is_none());
            drop(first);
            assert!(acquire(&id).expect("após liberar").is_some());
        }
    }
}
