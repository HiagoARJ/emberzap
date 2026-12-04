//! "Iniciar o EmberZap ao entrar no Windows": valor `EmberZap` em
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` com o caminho do executável e
//! `--minimized` (abre direto na bandeja). HKCU não pede elevação e vale só para o usuário.

/// Argumento que a entrada de inicialização passa: começa escondido na bandeja.
pub const MINIMIZED_ARG: &str = "--minimized";

/// Linha de comando gravada no registro.
pub fn command_line(exe: &std::path::Path) -> String {
    format!("\"{}\" {MINIMIZED_ARG}", exe.display())
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    use windows::core::{HSTRING, w};

    const RUN_KEY: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    const VALUE: windows::core::PCWSTR = w!("EmberZap");
    /// Entrada do nome antigo do projeto: apagada sempre, senão o app abriria duas vezes.
    const LEGACY_VALUE: windows::core::PCWSTR = w!("ferrozap");

    pub fn set(enabled: bool) -> Result<(), String> {
        // SAFETY: só ponteiros para literais estáticos. Ausente não é erro.
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, LEGACY_VALUE) };
        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Não deu para achar o executável: {e}"))?;
            let line = HSTRING::from(super::command_line(&exe));
            // REG_SZ: UTF-16 com o terminador nulo incluído no tamanho.
            let bytes = (line.len() + 1) * std::mem::size_of::<u16>();
            // SAFETY: `line` vive até o fim da chamada e `bytes` cobre o texto + o nulo
            // que o HSTRING mantém no fim do buffer.
            let status = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    RUN_KEY,
                    VALUE,
                    REG_SZ.0,
                    Some(line.as_ptr().cast()),
                    u32::try_from(bytes).map_err(|_| "Caminho longo demais.".to_owned())?,
                )
            };
            if status != ERROR_SUCCESS {
                return Err(format!(
                    "Não deu para ativar a inicialização com o Windows (erro {}).",
                    status.0
                ));
            }
        } else {
            // SAFETY: só ponteiros para literais estáticos.
            let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE) };
            if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
                return Err(format!(
                    "Não deu para desativar a inicialização com o Windows (erro {}).",
                    status.0
                ));
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn set(_enabled: bool) -> Result<(), String> {
        Ok(())
    }
}

/// Cria ou remove a entrada. Remover uma que não existe não é erro. Só a conta principal
/// mexe na entrada: ela abre as contas extras ao iniciar (`accounts.rs`).
pub fn set(enabled: bool) -> Result<(), String> {
    if emberzap_desktop::profile().is_some() {
        return Ok(());
    }
    imp::set(enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quotes_path_and_starts_minimized() {
        assert_eq!(
            command_line(std::path::Path::new(
                r"C:\Program Files\emberzap\emberzap.exe"
            )),
            r#""C:\Program Files\emberzap\emberzap.exe" --minimized"#
        );
    }
}
