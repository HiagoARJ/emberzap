//! Log em arquivo para diagnóstico: `%LOCALAPPDATA%\ferrozap\logs\ferrozap.log`, com rotação
//! (o atual mais `ferrozap.1.log`…`ferrozap.4.log`, até 5 MB cada).
//!
//! Nível `info` por padrão; `RUST_LOG` vale como no `env_logger`. Em debug a saída também vai
//! para o console. Nenhum log carrega texto de mensagem (é regra de quem escreve o log); aqui
//! só se garante que JIDs e números de telefone saiam mascarados, com os 4 últimos dígitos.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

const FILE_NAME: &str = "ferrozap";
const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Arquivos guardados, contando o atual.
const KEEP: usize = 5;
/// Sequência de dígitos a partir da qual um número solto é tratado como telefone.
const MIN_PHONE_DIGITS: usize = 10;

pub fn logs_dir() -> anyhow::Result<PathBuf> {
    Ok(ferrozap_desktop::data_dir()?.join("logs"))
}

/// Liga o logger global. Sem pasta de dados (raro) fica só o console.
pub fn init() {
    let file = match logs_dir() {
        Ok(dir) => match RotatingFile::open(dir) {
            Ok(file) => Some(file),
            Err(e) => {
                eprintln!("log em arquivo desligado: {e:#}");
                None
            }
        },
        Err(e) => {
            eprintln!("log em arquivo desligado: {e:#}");
            None
        }
    };
    let pipe = Pipe {
        file,
        console: cfg!(debug_assertions),
    };
    let result =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
            .format(|buf, record| {
                writeln!(
                    buf,
                    "{} {:<5} {}: {}",
                    buf.timestamp_millis(),
                    record.level(),
                    record.target(),
                    mask(&record.args().to_string())
                )
            })
            .write_style(env_logger::WriteStyle::Never)
            .target(env_logger::Target::Pipe(Box::new(pipe)))
            .try_init();
    if let Err(e) = result {
        eprintln!("logger já iniciado: {e}");
        return;
    }
    // Pânico também vai para o arquivo (no release não há console para vê-lo).
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("pânico: {info}");
        previous(info);
    }));
    log::info!("ferrozap {} iniciando", env!("CARGO_PKG_VERSION"));
}

/// Abre a pasta dos logs no Explorer (Ajuda › relatar um problema).
#[tauri::command]
pub async fn open_logs_folder() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let dir = logs_dir().map_err(|e| format!("Pasta de dados indisponível: {e:#}"))?;
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Não deu para criar a pasta de logs: {e}"))?;
        open_folder(&dir)
    })
    .await
    .map_err(|e| format!("Tarefa interrompida: {e}"))?
}

fn open_folder(dir: &Path) -> Result<(), String> {
    let program = if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(dir)
        .spawn()
        .map_err(|e| format!("Não deu para abrir a pasta de logs: {e}"))?;
    Ok(())
}

/// Destino do `env_logger` (que já serializa as escritas com um mutex).
struct Pipe {
    file: Option<RotatingFile>,
    console: bool,
}

impl Write for Pipe {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.console {
            let _ = std::io::stderr().write_all(buf);
        }
        if let Some(file) = &mut self.file {
            // Falha de disco não pode derrubar quem logou.
            let _ = file.write_record(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(file) = &mut self.file {
            file.flush();
        }
        Ok(())
    }
}

struct RotatingFile {
    dir: PathBuf,
    file: Option<File>,
    size: u64,
    max_bytes: u64,
}

impl RotatingFile {
    fn open(dir: PathBuf) -> anyhow::Result<Self> {
        Self::open_with(dir, MAX_BYTES)
    }

    fn open_with(dir: PathBuf, max_bytes: u64) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        let mut this = Self {
            dir,
            file: None,
            size: 0,
            max_bytes,
        };
        this.reopen()?;
        Ok(this)
    }

    fn path(&self, index: usize) -> PathBuf {
        if index == 0 {
            self.dir.join(format!("{FILE_NAME}.log"))
        } else {
            self.dir.join(format!("{FILE_NAME}.{index}.log"))
        }
    }

    fn reopen(&mut self) -> std::io::Result<()> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path(0))?;
        self.size = file.metadata().map_or(0, |m| m.len());
        self.file = Some(file);
        Ok(())
    }

    fn write_record(&mut self, buf: &[u8]) -> std::io::Result<()> {
        let len = buf.len() as u64;
        if self.size > 0 && self.size + len > self.max_bytes {
            self.rotate();
        }
        if self.file.is_none() {
            self.reopen()?;
        }
        if let Some(file) = &mut self.file {
            file.write_all(buf)?;
            self.size += len;
        }
        Ok(())
    }

    /// `ferrozap.log` → `.1.log` → … → `.4.log`; o mais velho é apagado.
    fn rotate(&mut self) {
        self.file = None;
        let _ = std::fs::remove_file(self.path(KEEP - 1));
        for index in (0..KEEP - 1).rev() {
            let _ = std::fs::rename(self.path(index), self.path(index + 1));
        }
        self.size = 0;
    }

    fn flush(&mut self) {
        if let Some(file) = &mut self.file {
            let _ = file.flush();
        }
    }
}

fn is_user_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':')
}

/// Troca o usuário de cada JID (`5511999998888@s.whatsapp.net`, `…:12@lid`, grupos) e cada
/// número solto de 10+ dígitos por `***` mais os 4 últimos dígitos/caracteres.
pub fn mask(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if is_user_byte(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_user_byte(bytes[i]) {
                i += 1;
            }
            // Só bytes ASCII entram no token: os cortes caem em fronteira de caractere.
            let token = &text[start..i];
            let is_jid = bytes.get(i) == Some(&b'@')
                && bytes.get(i + 1).is_some_and(u8::is_ascii_alphabetic);
            if is_jid {
                out.push_str(&mask_user(token));
            } else {
                mask_digit_runs(token, &mut out);
            }
        } else if let Some(ch) = text[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn mask_user(user: &str) -> String {
    // Sem o sufixo de aparelho (`:12`).
    let base = user.split(':').next().unwrap_or(user);
    // `status@broadcast` e afins não identificam ninguém.
    if !base.bytes().any(|b| b.is_ascii_digit()) {
        return user.to_owned();
    }
    let tail: Vec<char> = base
        .chars()
        .rev()
        .filter(char::is_ascii_alphanumeric)
        .take(4)
        .collect();
    let mut masked = String::from("***");
    masked.extend(tail.into_iter().rev());
    masked
}

fn mask_digit_runs(token: &str, out: &mut String) {
    let bytes = token.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let glued = |at: Option<&u8>| at.is_some_and(u8::is_ascii_alphanumeric);
            let isolated =
                !glued(start.checked_sub(1).and_then(|p| bytes.get(p))) && !glued(bytes.get(i));
            let run = &token[start..i];
            if isolated && run.len() >= MIN_PHONE_DIGITS {
                out.push_str("***");
                out.push_str(&run[run.len() - 4..]);
            } else {
                out.push_str(run);
            }
        } else {
            out.push(char::from(bytes[i]));
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jids_and_phones_keep_only_last_four_digits() {
        assert_eq!(
            mask("mensagem de 5511999998888@s.whatsapp.net em 120363012345678901@g.us"),
            "mensagem de ***8888@s.whatsapp.net em ***8901@g.us"
        );
        assert_eq!(
            mask("aparelho 5511999998888:12@s.whatsapp.net e 98765432109876@lid"),
            "aparelho ***8888@s.whatsapp.net e ***9876@lid"
        );
        assert_eq!(mask("código para +5511999998888"), "código para +***8888");
        assert_eq!(
            mask(r"C:\x\avatars\5511999998888_s.whatsapp.net-17.jpg"),
            r"C:\x\avatars\***8888_s.whatsapp.net-17.jpg"
        );
        // Ids de mensagem, números curtos e texto acentuado ficam como estão.
        assert_eq!(
            mask("download de mídia 3EB0123456789ABCDEF falhou (tentativa 2): HTTP 404"),
            "download de mídia 3EB0123456789ABCDEF falhou (tentativa 2): HTTP 404"
        );
        assert_eq!(mask("conexão: online ✓"), "conexão: online ✓");
        assert_eq!(mask("status@broadcast"), "status@broadcast");
        assert_eq!(mask("fim com @ solto e x@"), "fim com @ solto e x@");
    }

    #[test]
    fn rotation_keeps_five_files() {
        let dir = std::env::temp_dir().join(format!("ferrozap-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut file = RotatingFile::open_with(dir.clone(), 100).unwrap();
        for i in 0..40 {
            file.write_record(format!("linha {i:04} com uns trinta bytes\n").as_bytes())
                .unwrap();
        }
        file.flush();
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "ferrozap.1.log",
                "ferrozap.2.log",
                "ferrozap.3.log",
                "ferrozap.4.log",
                "ferrozap.log"
            ]
        );
        for name in &names {
            let len = std::fs::metadata(dir.join(name)).unwrap().len();
            assert!(len <= 100, "{name}: {len}");
        }
        let current = std::fs::read_to_string(dir.join("ferrozap.log")).unwrap();
        assert!(current.contains("linha 0039"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
