//! Notificações toast.
//!
//! Quem chama só faz um `send` num canal; uma thread dedicada registra o app,
//! agrupa por conversa ([`Coalescer`](crate::throttle::Coalescer)) e fala com o WinRT.

#![cfg_attr(not(windows), allow(dead_code))]

/// Janela mínima entre dois toasts da mesma conversa.
pub(crate) const PER_CHAT_WINDOW: std::time::Duration = std::time::Duration::from_secs(3);

const MAX_TITLE_CHARS: usize = 120;
const MAX_BODY_CHARS: usize = 400;

/// AppUserModelID derivado do nome do app (só ASCII alfanumérico, como o Windows recomenda).
pub fn app_user_model_id(app_name: &str) -> String {
    let base: String = app_name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(64)
        .collect();
    let base = if base.is_empty() {
        "emberzap".to_owned()
    } else {
        base
    };
    format!("{base}.Desktop")
}

/// Tag estável por conversa: toasts com a mesma tag/grupo substituem o anterior
/// na Central de Notificações em vez de empilhar. O limite do Windows é 64 caracteres.
pub(crate) fn chat_tag(chat: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in chat.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub(crate) fn toast_xml(title: &str, body: &str) -> String {
    let mut xml = String::from(
        "<toast><visual><binding template=\"ToastGeneric\"><text hint-maxLines=\"1\">",
    );
    push_escaped(&mut xml, title, MAX_TITLE_CHARS);
    xml.push_str("</text><text>");
    push_escaped(&mut xml, body, MAX_BODY_CHARS);
    xml.push_str(
        "</text></binding></visual><audio src=\"ms-winsoundevent:Notification.IM\"/></toast>",
    );
    xml
}

fn push_escaped(out: &mut String, text: &str, max_chars: usize) {
    for (count, c) in text.chars().enumerate() {
        if count == max_chars {
            out.push('…');
            return;
        }
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Caracteres de controle não são válidos em XML 1.0 e fariam o LoadXml falhar.
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || c == '\u{fffe}' || c == '\u{ffff}' => out.push(' '),
            c => out.push(c),
        }
    }
}

#[cfg(windows)]
pub(crate) use windows_impl::spawn;

#[cfg(windows)]
mod windows_impl {
    use std::sync::Arc;
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::time::Instant;

    use anyhow::Context as _;
    use emberzap_core::{Notification, NotifySink};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{
        NotificationSetting, ToastNotification, ToastNotificationManager, ToastNotifier,
    };
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    use windows::core::{HSTRING, PCWSTR};

    use super::{PER_CHAT_WINDOW, app_user_model_id, chat_tag, toast_xml};
    use crate::throttle::Coalescer;

    /// AUMID do Windows PowerShell, que todo Windows 10/11 tem registrado com atalho no
    /// menu Iniciar. Só é usado se não conseguirmos registrar o nosso; o toast aparece
    /// então como vindo do "Windows PowerShell".
    const FALLBACK_AUMID: &str =
        r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";

    const GROUP: &str = "chats";

    pub(crate) fn spawn(app_name: &str) -> NotifySink {
        let (tx, rx) = mpsc::channel::<Notification>();
        let app_name = app_name.to_owned();
        let spawned = std::thread::Builder::new()
            .name("emberzap-toast".into())
            .spawn(move || worker(&app_name, rx));
        if let Err(err) = spawned {
            log::warn!("não foi possível iniciar a thread de notificações: {err}");
            return Arc::new(|_| {});
        }
        Arc::new(move |notification| {
            if tx.send(notification).is_err() {
                log::warn!("thread de notificações encerrada; aviso descartado");
            }
        })
    }

    struct ComGuard(bool);

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn worker(app_name: &str, rx: mpsc::Receiver<Notification>) {
        let _com = ComGuard(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok());

        let toaster = match Toaster::new(app_name) {
            Ok(toaster) => toaster,
            Err(err) => {
                log::warn!("notificações indisponíveis: {err:#}");
                // Continua drenando para quem envia não receber erro a cada mensagem.
                for _ in rx {}
                return;
            }
        };

        let mut coalescer = Coalescer::new(PER_CHAT_WINDOW);
        loop {
            let received = match coalescer.next_deadline() {
                Some(deadline) => {
                    let wait = deadline.saturating_duration_since(Instant::now());
                    rx.recv_timeout(wait)
                }
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match received {
                Ok(notification) => {
                    if let Some(now) = coalescer.push(notification, Instant::now()) {
                        toaster.show(&now);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            for due in coalescer.take_due(Instant::now()) {
                toaster.show(&due);
            }
        }
    }

    struct Toaster {
        notifier: ToastNotifier,
    }

    impl Toaster {
        fn new(app_name: &str) -> anyhow::Result<Self> {
            let aumid = app_user_model_id(app_name);
            let own = register_aumid(&aumid, app_name).and_then(|()| {
                ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(&aumid))
                    .context("CreateToastNotifierWithId")
            });
            let notifier = match own {
                Ok(notifier) => notifier,
                Err(err) => {
                    log::warn!("usando AUMID do PowerShell para notificações: {err:#}");
                    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(
                        FALLBACK_AUMID,
                    ))
                    .context("CreateToastNotifierWithId (fallback)")?
                }
            };
            match notifier.Setting() {
                Ok(NotificationSetting::Enabled) => {}
                Ok(setting) => log::warn!(
                    "o Windows informa notificações desativadas para {aumid} (NotificationSetting {})",
                    setting.0
                ),
                Err(err) => log::debug!("não foi possível ler NotificationSetting: {err}"),
            }
            Ok(Self { notifier })
        }

        fn show(&self, notification: &Notification) {
            if let Err(err) = self.try_show(notification) {
                log::warn!("falha ao exibir notificação: {err:#}");
            }
        }

        fn try_show(&self, notification: &Notification) -> anyhow::Result<()> {
            let doc = XmlDocument::new()?;
            doc.LoadXml(&HSTRING::from(toast_xml(
                &notification.title,
                &notification.body,
            )))
            .context("LoadXml")?;
            let toast = ToastNotification::CreateToastNotification(&doc)?;
            toast.SetTag(&HSTRING::from(chat_tag(&notification.chat)))?;
            toast.SetGroup(&HSTRING::from(GROUP))?;
            self.notifier.Show(&toast).context("ToastNotifier::Show")?;
            Ok(())
        }
    }

    /// Um app Win32 não empacotado não tem identidade de pacote. Em vez de criar um
    /// atalho no menu Iniciar com o AUMID (o caminho clássico), registramos o AUMID em
    /// `HKCU\Software\Classes\AppUserModelId\<aumid>` com `DisplayName` e `IconUri`: é o
    /// mesmo mecanismo que o Windows App SDK e o Community Toolkit usam para apps não
    /// empacotados, não exige privilégio de administrador e faz o toast aparecer com
    /// nome e ícone próprios.
    fn register_aumid(aumid: &str, display_name: &str) -> anyhow::Result<()> {
        let icon_path = crate::data_dir()?.join("notification-icon.png");
        let png = crate::icon::encode_png(&crate::icon::draw_app_icon(128));
        let up_to_date = std::fs::read(&icon_path).is_ok_and(|current| current == png);
        if !up_to_date {
            std::fs::write(&icon_path, &png)
                .with_context(|| format!("gravando {}", icon_path.display()))?;
        }

        let key = format!(r"Software\Classes\AppUserModelId\{aumid}");
        set_reg_string(&key, "DisplayName", display_name)?;
        set_reg_string(&key, "IconUri", &icon_path.to_string_lossy())?;
        Ok(())
    }

    fn set_reg_string(key: &str, name: &str, value: &str) -> anyhow::Result<()> {
        let key_w = HSTRING::from(key);
        let name_w = HSTRING::from(name);
        let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
        let bytes = u32::try_from(data.len() * 2).context("valor grande demais")?;
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key_w.as_ptr()),
                PCWSTR(name_w.as_ptr()),
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                bytes,
            )
        };
        if status != ERROR_SUCCESS {
            anyhow::bail!("RegSetKeyValueW({key}\\{name}) falhou: {status:?}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aumid_is_sanitized() {
        assert_eq!(app_user_model_id("emberzap"), "emberzap.Desktop");
        assert_eq!(app_user_model_id("Ferro Zap!"), "FerroZap.Desktop");
        assert_eq!(app_user_model_id("çã"), "emberzap.Desktop");
    }

    #[test]
    fn tag_is_stable_and_short() {
        let tag = chat_tag("5511999999999@s.whatsapp.net");
        assert_eq!(tag.len(), 16);
        assert_eq!(tag, chat_tag("5511999999999@s.whatsapp.net"));
        assert_ne!(tag, chat_tag("120363000000000000@g.us"));
    }

    #[test]
    fn xml_escapes_and_strips_control_chars() {
        let xml = toast_xml("A & B", "<oi>\u{0}\"x'\nfim");
        assert!(xml.contains(">A &amp; B<"));
        assert!(xml.contains(">&lt;oi&gt; &quot;x&apos;\nfim<"));
    }

    #[test]
    fn long_body_is_truncated() {
        let xml = toast_xml("t", &"a".repeat(1000));
        assert!(xml.contains(&format!("{}…", "a".repeat(MAX_BODY_CHARS))));
        assert!(!xml.contains(&"a".repeat(MAX_BODY_CHARS + 1)));
    }
}
