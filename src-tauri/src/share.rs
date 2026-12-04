//! "Compartilhar" de uma mídia pela janela do Windows (e-mail, Teams, Nearby Share, outros
//! apps). Um app Win32 abre a janela pelo `IDataTransferManagerInterop` da sua janela e entrega
//! o arquivo no evento `DataRequested`, que o Windows dispara logo depois.
//!
//! O `StorageFile` é obtido antes, fora da thread da janela: esperar a operação assíncrona
//! nela poderia travar a interface. O manipulador anterior é retirado a cada pedido, para o
//! evento não entregar o arquivo de um compartilhamento antigo.

use std::path::PathBuf;

use tauri::AppHandle;

pub fn show(app: &AppHandle, file: PathBuf) -> Result<(), String> {
    platform::show(app, file)
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::sync::Mutex;

    use tauri::AppHandle;
    use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::{IStorageItem, StorageFile};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::IDataTransferManagerInterop;
    use windows::core::{AgileReference, HSTRING, Interface};
    use windows_collections::IIterable;

    use crate::state::lock;

    /// Token do `DataRequested` registrado por último.
    static HANDLER: Mutex<Option<i64>> = Mutex::new(None);

    pub fn show(app: &AppHandle, file: PathBuf) -> Result<(), String> {
        let window = crate::window::main_window(app).ok_or("A janela não está aberta.")?;
        let hwnd = crate::window::hwnd(&window).ok_or("A janela não está pronta.")?;
        let path = HSTRING::from(file.as_os_str());
        // Referência ágil: o objeto COM nasce aqui e é usado na thread da janela.
        let storage = StorageFile::GetFileFromPathAsync(&path)
            .and_then(|op| op.join())
            .and_then(|file| file.cast::<IStorageItem>())
            .and_then(|item| AgileReference::new(&item))
            .map_err(|e| format!("Não deu para preparar o arquivo: {e}"))?;
        let title = HSTRING::from(
            file.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
        app.run_on_main_thread(move || {
            if let Err(e) = open(hwnd, storage, title) {
                log::warn!("janela de compartilhar não abriu: {e}");
            }
        })
        .map_err(|e| format!("Não deu para abrir a janela de compartilhar: {e}"))
    }

    fn open(
        hwnd: isize,
        item: AgileReference<IStorageItem>,
        title: HSTRING,
    ) -> windows::core::Result<()> {
        let hwnd = HWND(hwnd as *mut c_void);
        let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
        // SAFETY: `hwnd` é a janela principal, viva enquanto o app roda; estamos na thread dela.
        let manager: DataTransferManager = unsafe { interop.GetForWindow(hwnd)? };
        if let Some(old) = lock(&HANDLER).take() {
            let _ = manager.RemoveDataRequested(old);
        }
        let token = manager.DataRequested(&TypedEventHandler::<
            DataTransferManager,
            DataRequestedEventArgs,
        >::new(move |_, args| {
            let Some(args) = args.as_ref() else {
                return Ok(());
            };
            let data = args.Request()?.Data()?;
            data.Properties()?.SetTitle(&title)?;
            data.SetStorageItemsReadOnly(&IIterable::from(vec![Some(item.resolve()?)]))?;
            Ok(())
        }))?;
        *lock(&HANDLER) = Some(token);
        // SAFETY: idem.
        unsafe { interop.ShowShareUIForWindow(hwnd) }
    }
}

#[cfg(not(windows))]
mod platform {
    use std::path::PathBuf;

    use tauri::AppHandle;

    pub fn show(_app: &AppHandle, _file: PathBuf) -> Result<(), String> {
        Err("Compartilhar só existe no Windows.".into())
    }
}
