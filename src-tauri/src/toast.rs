//! Toasts do Windows com clique que abre a conversa.
//!
//! Por que não `emberzap_desktop::notifier` nem `tauri-plugin-notification`: nenhum dos dois
//! avisa o clique no desktop (o plugin só trata ações no mobile; o notifier da crate desktop
//! não assina o `Activated`). Aqui fazemos o mesmo que o notifier — AUMID `emberzap.Desktop`
//! registrado em `HKCU\Software\Classes\AppUserModelId` (nome e ícone próprios, sem atalho
//! nem administrador), tag por conversa e no máximo um toast por conversa a cada 3 s, com a
//! mais recente substituindo — e assinamos `ToastNotification::Activated`, que o Windows
//! dispara neste processo enquanto ele está rodando. O clique mostra a janela e emite
//! `app://open-chat`. Com o app fechado o clique não reabre nada (precisaria de um ativador
//! COM registrado).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use tauri::AppHandle;

/// Janela mínima entre dois toasts da mesma conversa.
const PER_CHAT_WINDOW: Duration = Duration::from_secs(3);
const MAX_TITLE_CHARS: usize = 120;
const MAX_BODY_CHARS: usize = 400;

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub chat: String,
    pub title: String,
    pub body: String,
    /// Foto da conversa, à esquerda e em círculo (`toast_avatar`); `None` = ícone do app.
    pub image: Option<PathBuf>,
}

/// Canal para a thread dos toasts; `send` nunca bloqueia.
#[derive(Clone)]
pub struct Toaster(mpsc::Sender<Toast>);

impl Toaster {
    pub fn spawn(app: AppHandle) -> Self {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("emberzap-toast".into())
            .spawn(move || worker(&app, &rx));
        if let Err(err) = spawned {
            log::warn!("sem thread de notificações: {err}");
        }
        Self(tx)
    }

    pub fn show(&self, toast: Toast) {
        let _ = self.0.send(toast);
    }
}

/// Agrupamento por conversa (mesma regra do `emberzap-desktop`).
#[derive(Default)]
struct Coalescer {
    chats: HashMap<String, (Instant, Option<Toast>)>,
}

impl Coalescer {
    fn push(&mut self, toast: Toast, now: Instant) -> Option<Toast> {
        match self.chats.get_mut(&toast.chat) {
            Some((last, pending)) if now.saturating_duration_since(*last) < PER_CHAT_WINDOW => {
                *pending = Some(toast);
                None
            }
            _ => {
                self.chats.insert(toast.chat.clone(), (now, None));
                Some(toast)
            }
        }
    }

    fn take_due(&mut self, now: Instant) -> Vec<Toast> {
        let mut due = Vec::new();
        self.chats.retain(|_, (last, pending)| {
            if now.saturating_duration_since(*last) < PER_CHAT_WINDOW {
                return true;
            }
            match pending.take() {
                Some(toast) => {
                    due.push(toast);
                    *last = now;
                    true
                }
                None => false,
            }
        });
        due
    }

    fn next_deadline(&self) -> Option<Instant> {
        self.chats
            .values()
            .filter(|(_, pending)| pending.is_some())
            .map(|(last, _)| *last + PER_CHAT_WINDOW)
            .min()
    }
}

fn worker(app: &AppHandle, rx: &mpsc::Receiver<Toast>) {
    let backend = platform::Backend::new(app);
    let mut coalescer = Coalescer::default();
    loop {
        let received = match coalescer.next_deadline() {
            Some(deadline) => rx.recv_timeout(deadline.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match received {
            Ok(toast) => {
                if let Some(now) = coalescer.push(toast, Instant::now()) {
                    backend.show(&now);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        for due in coalescer.take_due(Instant::now()) {
            backend.show(&due);
        }
    }
}

/// `account`: com várias contas, o nome da conta vai na linha de atribuição (embaixo, menor).
fn toast_xml(title: &str, body: &str, image: Option<&Path>, account: Option<&str>) -> String {
    let mut xml = String::from("<toast><visual><binding template=\"ToastGeneric\">");
    if let Some(image) = image {
        xml.push_str("<image placement=\"appLogoOverride\" hint-crop=\"circle\" src=\"");
        push_escaped(&mut xml, &crate::toast_avatar::file_uri(image), usize::MAX);
        xml.push_str("\"/>");
    }
    xml.push_str("<text hint-maxLines=\"1\">");
    push_escaped(&mut xml, title, MAX_TITLE_CHARS);
    xml.push_str("</text><text>");
    push_escaped(&mut xml, body, MAX_BODY_CHARS);
    xml.push_str("</text>");
    if let Some(account) = account {
        xml.push_str("<text placement=\"attribution\">");
        push_escaped(&mut xml, account, MAX_TITLE_CHARS);
        xml.push_str("</text>");
    }
    xml.push_str("</binding></visual><audio src=\"ms-winsoundevent:Notification.IM\"/></toast>");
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
            '\t' | '\n' | '\r' => out.push(c),
            c if c < ' ' || c == '\u{fffe}' || c == '\u{ffff}' => out.push(' '),
            c => out.push(c),
        }
    }
}

/// Tag estável e curta (limite do Windows: 64 caracteres) por conversa.
fn chat_tag(chat: &str) -> String {
    let hash = chat.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

#[cfg(windows)]
mod platform {
    use std::collections::HashMap;

    use anyhow::Context as _;
    use tauri::{AppHandle, Manager};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::TypedEventHandler;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager, ToastNotifier};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteTreeW, RegSetKeyValueW,
    };
    use windows::core::{HSTRING, IInspectable, PCWSTR};

    use super::{Toast, chat_tag, toast_xml};

    /// Gera o AUMID `EmberZap.Desktop`. Cada nome do app ganhou um AUMID novo: o Windows guarda
    /// o nome da primeira vez que vê um AUMID, e as notificações continuavam saindo com o nome
    /// antigo mesmo com o `DisplayName` trocado. Igual ao `AppUserModelID` de
    /// `packaging/emberzap.iss`.
    const APP_NAME: &str = "EmberZap";
    /// Registros dos nomes anteriores ("ferrozap", "WhatsApp (Rust)"), apagados na
    /// inicialização para não sobrarem nas configurações de notificação do Windows. Nunca o
    /// atual: o registro não diferencia maiúsculas.
    const OLD_AUMIDS: [&str; 2] = ["ferrozap.Desktop", "WhatsAppRust.Desktop"];
    const GROUP: &str = "chats";
    /// Usado só se o registro do nosso AUMID falhar (o toast sai como "Windows PowerShell").
    const FALLBACK_AUMID: &str =
        r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";
    /// A marca (o Emblema Z), não o ícone do programa escolhido.
    const ICON_PNG: &[u8] = include_bytes!("../icons/brand-128.png");

    pub struct Backend {
        app: AppHandle,
        notifier: Option<ToastNotifier>,
        /// O último toast de cada conversa fica vivo para o `Activated` continuar chegando.
        alive: std::cell::RefCell<HashMap<String, ToastNotification>>,
    }

    impl Backend {
        pub fn new(app: &AppHandle) -> Self {
            // A thread é só nossa: MTA, sem nunca desinicializar (vive até o fim do processo).
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let notifier = create_notifier()
                .map_err(|err| log::warn!("notificações indisponíveis: {err:#}"))
                .ok();
            Self {
                app: app.clone(),
                notifier,
                alive: Default::default(),
            }
        }

        pub fn show(&self, toast: &Toast) {
            let Some(notifier) = &self.notifier else {
                return;
            };
            match self.build(toast).and_then(|n| {
                notifier.Show(&n).context("ToastNotifier::Show")?;
                Ok(n)
            }) {
                Ok(notification) => {
                    // Sem o título: é o nome do contato, e o log não guarda dados pessoais.
                    log::info!("notificação exibida");
                    self.alive
                        .borrow_mut()
                        .insert(toast.chat.clone(), notification);
                }
                Err(err) => log::warn!("falha ao exibir notificação: {err:#}"),
            }
        }

        fn build(&self, toast: &Toast) -> anyhow::Result<ToastNotification> {
            let doc = XmlDocument::new()?;
            let account = crate::accounts::has_several()
                .then(|| crate::accounts::label(&self.app.state::<crate::state::AppState>()));
            doc.LoadXml(&HSTRING::from(toast_xml(
                &toast.title,
                &toast.body,
                toast.image.as_deref(),
                account.as_deref(),
            )))
            .context("LoadXml")?;
            let notification = ToastNotification::CreateToastNotification(&doc)?;
            // Todas as contas usam o mesmo AUMID: a tag leva a conta para o toast de um grupo
            // em comum não substituir o da outra conta.
            let tag_key = match emberzap_desktop::profile() {
                Some(id) => format!("{id}/{}", toast.chat),
                None => toast.chat.clone(),
            };
            notification.SetTag(&HSTRING::from(chat_tag(&tag_key)))?;
            notification.SetGroup(&HSTRING::from(GROUP))?;
            let app = self.app.clone();
            let chat = toast.chat.clone();
            notification.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
                move |_, _| {
                    crate::lifecycle::emit_open_chat(&app, chat.clone());
                    Ok(())
                },
            ))?;
            Ok(notification)
        }
    }

    fn create_notifier() -> anyhow::Result<ToastNotifier> {
        let aumid = emberzap_desktop::app_user_model_id(APP_NAME);
        let own = register_aumid(&aumid).and_then(|()| {
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(&aumid))
                .context("CreateToastNotifierWithId")
        });
        match own {
            Ok(notifier) => Ok(notifier),
            Err(err) => {
                log::warn!("usando o AUMID do PowerShell para notificações: {err:#}");
                ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(FALLBACK_AUMID))
                    .context("CreateToastNotifierWithId (reserva)")
            }
        }
    }

    /// `HKCU\Software\Classes\AppUserModelId\<aumid>` com `DisplayName` e `IconUri`: o toast
    /// de um app não empacotado sai com nome e ícone próprios, sem atalho no menu Iniciar.
    fn register_aumid(aumid: &str) -> anyhow::Result<()> {
        let icon = emberzap_desktop::data_dir()?.join("toast-icon.png");
        if std::fs::read(&icon).ok().as_deref() != Some(ICON_PNG) {
            std::fs::write(&icon, ICON_PNG)
                .with_context(|| format!("gravando {}", icon.display()))?;
        }
        let key = format!(r"Software\Classes\AppUserModelId\{aumid}");
        set_reg_string(&key, "DisplayName", crate::DISPLAY_NAME)?;
        set_reg_string(&key, "IconUri", &icon.to_string_lossy())?;
        for old in OLD_AUMIDS {
            let old = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{old}"));
            // SAFETY: string terminada em zero viva durante a chamada. Ausente não é erro.
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(old.as_ptr())) };
        }
        Ok(())
    }

    fn set_reg_string(key: &str, name: &str, value: &str) -> anyhow::Result<()> {
        let key_w = HSTRING::from(key);
        let name_w = HSTRING::from(name);
        let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
        let bytes = u32::try_from(data.len() * 2).context("valor grande demais")?;
        // SAFETY: strings terminadas em zero vivas durante a chamada; `bytes` é o tamanho de `data`.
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

#[cfg(not(windows))]
mod platform {
    use tauri::AppHandle;

    use super::Toast;

    pub struct Backend;

    impl Backend {
        pub fn new(_app: &AppHandle) -> Self {
            Self
        }

        pub fn show(&self, _toast: &Toast) {
            log::info!("notificação (sem toasts fora do Windows)");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toast(chat: &str, body: &str) -> Toast {
        Toast {
            chat: chat.into(),
            title: chat.into(),
            body: body.into(),
            image: None,
        }
    }

    #[test]
    fn coalesces_per_chat() {
        let mut c = Coalescer::default();
        let t0 = Instant::now();
        assert!(c.push(toast("a", "1"), t0).is_some());
        assert!(
            c.push(toast("a", "2"), t0 + Duration::from_secs(1))
                .is_none()
        );
        assert!(
            c.push(toast("a", "3"), t0 + Duration::from_secs(2))
                .is_none()
        );
        assert!(
            c.push(toast("b", "x"), t0 + Duration::from_secs(2))
                .is_some()
        );
        assert_eq!(c.next_deadline(), Some(t0 + PER_CHAT_WINDOW));
        assert!(c.take_due(t0 + Duration::from_millis(2999)).is_empty());
        let due = c.take_due(t0 + PER_CHAT_WINDOW);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].body, "3");
    }

    #[test]
    fn xml_is_escaped() {
        let xml = toast_xml("A & B", "<oi>\u{0}", None, None);
        assert!(!xml.contains("<image"));
        assert!(!xml.contains("attribution"));
        assert!(xml.contains(">A &amp; B<"));
        assert!(xml.contains(">&lt;oi&gt; <"));
        assert_eq!(chat_tag("x").len(), 16);
    }

    #[test]
    fn account_goes_in_the_attribution() {
        let xml = toast_xml("Grupo", "Ana: oi", None, Some("Trabalho & cia"));
        assert!(
            xml.contains(r#"<text placement="attribution">Trabalho &amp; cia</text></binding>"#)
        );
    }

    #[test]
    fn photo_goes_left_in_a_circle() {
        let xml = toast_xml(
            "Ana",
            "oi",
            Some(Path::new(r"C:\dados\avatars\a&b.jpg")),
            None,
        );
        assert!(xml.contains(
            r#"<image placement="appLogoOverride" hint-crop="circle" src="file:///C:/dados/avatars/a&amp;b.jpg"/>"#
        ));
        // A imagem vem antes dos textos, dentro do binding.
        assert!(xml.find("<image").unwrap() < xml.find("<text").unwrap());
    }
}
