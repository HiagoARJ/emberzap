//! Saída limpa e pedidos de "abrir conversa" vindos da linha de comando.

use std::sync::atomic::Ordering;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use ferrozap_core::Command;
use tauri::{AppHandle, Emitter, Manager};

use crate::dto::OpenChat;
use crate::state::{AppState, lock};

/// Limite de espera pelo backend ao sair.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);

pub const OPEN_CHAT_EVENT: &str = "app://open-chat";

/// Sai do app: manda `Shutdown`, espera o backend soltar o `EventSink` (até 3 s), para o
/// áudio e chama `app.exit(0)`. Pode ser chamado de qualquer thread, mais de uma vez.
pub fn quit(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.quitting.swap(true, Ordering::SeqCst) {
        return;
    }
    log::info!("saindo: encerrando o backend");
    if let Some(window) = crate::window::main_window(app) {
        let _ = window.hide();
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("ferrozap-shutdown".into())
        .spawn(move || {
            let state = app.state::<AppState>();
            let sender = lock(&state.commands).take();
            if let Some(sender) = sender {
                sender.send(Command::Shutdown);
                // Solta o nosso `CommandSender` também: o demo encerra quando o canal fecha.
                drop(sender);
            }
            let done = lock(&state.backend_done).take();
            if let Some(done) = done {
                match done.recv_timeout(SHUTDOWN_TIMEOUT) {
                    Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                        log::info!("backend encerrado")
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        log::warn!(
                            "o backend não encerrou em {SHUTDOWN_TIMEOUT:?}; saindo assim mesmo"
                        )
                    }
                }
            }
            state.audio.shutdown();
            app.exit(0);
        });
    if let Err(err) = spawned {
        log::error!("não deu para criar a thread de saída: {err}");
    }
}

/// JID pedido em `--open-chat <jid>` ou num link `whatsapp://send?phone=<número>`.
pub fn open_chat_arg(args: &[String]) -> Option<String> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--open-chat" {
            return iter
                .next()
                .map(|jid| normalize_jid(jid))
                .filter(|j| !j.is_empty());
        }
        if let Some(jid) = arg.strip_prefix("--open-chat=") {
            return Some(normalize_jid(jid)).filter(|j| !j.is_empty());
        }
        if let Some(jid) = whatsapp_link(arg) {
            return Some(jid);
        }
    }
    None
}

/// `5511999999999` → `5511999999999@s.whatsapp.net`; JIDs completos ficam como estão.
fn normalize_jid(text: &str) -> String {
    let text = text.trim();
    if text.contains('@') {
        return text.to_owned();
    }
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        String::new()
    } else {
        format!("{digits}@s.whatsapp.net")
    }
}

fn whatsapp_link(arg: &str) -> Option<String> {
    let lower = arg.to_ascii_lowercase();
    let rest = lower.strip_prefix("whatsapp://")?;
    let query = rest.split_once('?').map(|(_, q)| q)?;
    let phone = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("phone="))?;
    // `%2B5511...` (o "+" codificado) e espaços/traços somem junto com o resto não numérico.
    let phone = phone.replace("%2b", "");
    let jid = normalize_jid(&phone);
    (!jid.is_empty()).then_some(jid)
}

pub fn emit_open_chat(app: &AppHandle, jid: String) {
    crate::window::show_main(app);
    log::info!("abrindo a conversa {jid}");
    let _ = app.emit(OPEN_CHAT_EVENT, OpenChat { jid });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parses_open_chat_and_whatsapp_links() {
        assert_eq!(
            open_chat_arg(&args(&["ferrozap.exe", "--open-chat", "123@g.us"])).as_deref(),
            Some("123@g.us")
        );
        assert_eq!(
            open_chat_arg(&args(&["x", "--open-chat=5511999"])).as_deref(),
            Some("5511999@s.whatsapp.net")
        );
        assert_eq!(
            open_chat_arg(&args(&[
                "x",
                "whatsapp://send?phone=+55 11 99999-0000&text=oi"
            ]))
            .as_deref(),
            Some("5511999990000@s.whatsapp.net")
        );
        assert_eq!(
            open_chat_arg(&args(&[
                "x",
                "WHATSAPP://send/?text=a&phone=%2B5511988887777"
            ]))
            .as_deref(),
            Some("5511988887777@s.whatsapp.net")
        );
        assert_eq!(
            open_chat_arg(&args(&["x", "whatsapp://send?text=oi"])),
            None
        );
        assert_eq!(open_chat_arg(&args(&["x", "--demo"])), None);
    }
}
