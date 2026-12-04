//! Download de mídia: regras de download automático e a fila que serve tanto o automático
//! quanto o `Command::DownloadMedia` da interface.
//!
//! As regras chegam pelo [`AutoDownload`] do `WaConfig`: um `Arc<RwLock<..>>` que quem montou
//! o backend (o app Tauri) atualiza com [`AutoDownload::set`] na inicialização e a cada mudança
//! de configuração. Foi escolhido no lugar de um `Command` porque a regra vale desde a primeira
//! mensagem da fila offline (não há corrida com o canal de comandos) e não muda o contrato do
//! `emberzap-core`, que os outros backends (demonstração, TUI, CLI) teriam de tratar.
//!
//! Só mensagens novas, ao vivo ou da fila offline, passam por aqui ([`on_new_message`]); o
//! histórico antigo nunca é baixado sozinho (a interface pede o que fica visível na tela).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::Duration;

use emberzap_core::{Jid, Media, MediaKind, Message, MessageContent, MessageKey};
use tokio::sync::Semaphore;
use whatsapp_rust::http::HttpStatusError;

use crate::ctx::Ctx;
use crate::{convert, outbound};

/// Teto aceito para `maxSizeMb` (validado também no app).
pub const MAX_SIZE_MB: u32 = 2048;
const BYTES_PER_MB: u64 = 1024 * 1024;
/// Downloads automáticos simultâneos.
const AUTO_CONCURRENCY: usize = 3;
/// Downloads pedidos pela interface: fila separada, para a tela não esperar a automática.
const MANUAL_CONCURRENCY: usize = 4;
/// Espera antes de cada nova tentativa em falha de rede ou do servidor.
const RETRY_DELAYS: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(8)];

/// Espelho de `AutoDownloadRules` do `types.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoDownloadRules {
    pub image: bool,
    pub audio: bool,
    /// Mensagens de voz.
    pub voice: bool,
    pub video: bool,
    pub gif: bool,
    pub document: bool,
    pub sticker: bool,
    /// Limite por arquivo; 0 = sem limite.
    pub max_size_mb: u32,
}

/// `DEFAULT_AUTO_DOWNLOAD` do `types.ts`.
impl Default for AutoDownloadRules {
    fn default() -> Self {
        Self {
            image: true,
            audio: true,
            voice: true,
            video: false,
            gif: true,
            document: false,
            sticker: true,
            max_size_mb: 16,
        }
    }
}

impl AutoDownloadRules {
    pub fn wants(&self, kind: MediaKind) -> bool {
        match kind {
            MediaKind::Image => self.image,
            MediaKind::Video => self.video,
            MediaKind::Gif => self.gif,
            MediaKind::Audio => self.audio,
            MediaKind::Voice => self.voice,
            MediaKind::Document => self.document,
            MediaKind::Sticker => self.sticker,
        }
    }

    /// Tipo ligado e tamanho dentro do limite.
    pub fn accepts(&self, kind: MediaKind, size: Option<u64>) -> bool {
        if !self.wants(kind) {
            return false;
        }
        // Figurinhas são pequenas e sem o arquivo a bolha fica vazia: o limite não vale.
        if kind == MediaKind::Sticker || self.max_size_mb == 0 {
            return true;
        }
        // Sem o tamanho não dá para garantir o limite; fica para a interface pedir.
        size.is_some_and(|bytes| bytes <= u64::from(self.max_size_mb) * BYTES_PER_MB)
    }
}

/// Regras completas. O `Default` (chave geral desligada, sem exceções) não baixa nada: é o
/// que a TUI e a CLI usam.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AutoDownloadPolicy {
    /// Chave geral; só vale para conversas sem regra própria.
    pub enabled: bool,
    pub default: AutoDownloadRules,
    /// Regra de uma conversa: vence o padrão, mesmo com a chave geral desligada.
    pub overrides: HashMap<Jid, AutoDownloadRules>,
    /// Quanto tempo a mídia de canais e comunidades fica no disco depois de baixada
    /// (`storage.rs`); 0 = sem prazo.
    pub community_ttl_minutes: u32,
}

impl AutoDownloadPolicy {
    pub fn community_ttl(&self) -> Option<std::time::Duration> {
        (self.community_ttl_minutes > 0)
            .then(|| std::time::Duration::from_secs(u64::from(self.community_ttl_minutes) * 60))
    }

    pub fn rules_for(&self, chat: &str) -> Option<&AutoDownloadRules> {
        self.overrides
            .get(chat)
            .or_else(|| self.enabled.then_some(&self.default))
    }

    pub fn should_download(&self, chat: &str, kind: MediaKind, size: Option<u64>) -> bool {
        self.rules_for(chat)
            .is_some_and(|rules| rules.accepts(kind, size))
    }
}

/// Regras compartilhadas entre quem configura (o app) e o backend.
#[derive(Clone, Debug, Default)]
pub struct AutoDownload(Arc<RwLock<AutoDownloadPolicy>>);

impl AutoDownload {
    pub fn new(policy: AutoDownloadPolicy) -> Self {
        Self(Arc::new(RwLock::new(policy)))
    }

    /// Troca as regras; vale para as próximas mensagens (downloads na fila continuam).
    pub fn set(&self, policy: AutoDownloadPolicy) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = policy;
    }

    pub fn get(&self) -> AutoDownloadPolicy {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn should_download(&self, chat: &str, media: &Media) -> bool {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .should_download(chat, media.kind, media.size)
    }
}

/// Quem pediu o download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    Auto,
    Manual,
}

#[derive(Debug)]
struct Entry {
    ticket: u64,
    origin: Origin,
    running: bool,
}

/// Downloads na fila ou em andamento, por mensagem. Um pedido repetido não abre um segundo
/// download: o que já existe emite `MediaDownloaded`/`MediaFailed` para todos.
#[derive(Debug, Default)]
struct Tracker {
    entries: HashMap<MessageKey, Entry>,
    next_ticket: u64,
}

impl Tracker {
    /// Reserva o download e devolve o bilhete da task que vai fazê-lo; `None` se já há um
    /// igual. Pedido da interface para uma mensagem ainda na fila automática fura a fila: o
    /// bilhete antigo deixa de valer e a task automática desiste ao chegar a vez dela.
    fn enqueue(&mut self, key: &MessageKey, origin: Origin) -> Option<u64> {
        self.next_ticket += 1;
        let ticket = self.next_ticket;
        match self.entries.get_mut(key) {
            None => {
                self.entries.insert(
                    key.clone(),
                    Entry {
                        ticket,
                        origin,
                        running: false,
                    },
                );
                Some(ticket)
            }
            Some(entry)
                if !entry.running && entry.origin == Origin::Auto && origin == Origin::Manual =>
            {
                entry.ticket = ticket;
                entry.origin = Origin::Manual;
                Some(ticket)
            }
            Some(_) => None,
        }
    }

    /// A task conseguiu vaga; `false` se o bilhete dela foi substituído.
    fn begin(&mut self, key: &MessageKey, ticket: u64) -> bool {
        match self.entries.get_mut(key) {
            Some(entry) if entry.ticket == ticket && !entry.running => {
                entry.running = true;
                true
            }
            _ => false,
        }
    }

    fn finish(&mut self, key: &MessageKey, ticket: u64) {
        if self.entries.get(key).is_some_and(|e| e.ticket == ticket) {
            self.entries.remove(key);
        }
    }
}

/// Fila de downloads de uma sessão (vive no `Ctx`).
#[derive(Debug)]
pub(crate) struct Downloads {
    pub policy: AutoDownload,
    /// Busca das miniaturas que faltam (`thumbnails.rs`).
    pub thumbs: crate::thumbnails::ThumbState,
    tracker: Mutex<Tracker>,
    auto: Arc<Semaphore>,
    manual: Arc<Semaphore>,
}

impl Downloads {
    pub fn new(policy: AutoDownload) -> Self {
        Self {
            policy,
            thumbs: crate::thumbnails::ThumbState::default(),
            tracker: Mutex::new(Tracker::default()),
            auto: Arc::new(Semaphore::new(AUTO_CONCURRENCY)),
            manual: Arc::new(Semaphore::new(MANUAL_CONCURRENCY)),
        }
    }

    fn tracker(&self) -> MutexGuard<'_, Tracker> {
        self.tracker.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Tira a reserva quando a task termina, inclusive se ela for abortada.
struct Reservation {
    ctx: Ctx,
    key: MessageKey,
    ticket: u64,
}

impl Drop for Reservation {
    fn drop(&mut self) {
        self.ctx.downloads.tracker().finish(&self.key, self.ticket);
    }
}

/// Mensagem nova (ao vivo ou da fila offline) acabou de ser gravada: baixa a mídia se as
/// regras mandarem. Também serve para status, se quem os trata chamar com a chave deles.
pub(crate) fn on_new_message(ctx: &Ctx, message: &Message) {
    let MessageContent::Media(media) = &message.content else {
        return;
    };
    if media.local_path.is_some() || media.opaque.is_empty() {
        return;
    }
    if ctx
        .downloads
        .policy
        .should_download(&message.key.chat, media)
    {
        log::debug!(
            "download automático de {:?} ({} bytes)",
            media.kind,
            media.size.unwrap_or(0)
        );
        request(ctx, message.key.clone(), Origin::Auto);
    }
}

/// Status novo (de `status@broadcast`) gravado: as regras valem com a chave
/// `status@broadcast` (exceção própria ou o padrão). Status ficam em tabela própria e têm o
/// download deles (`status::request_download`, que também não repete pedidos).
pub(crate) fn on_new_status(ctx: &Ctx, item: &emberzap_core::StatusItem) {
    let emberzap_core::StatusContent::Media(media) = &item.content else {
        return;
    };
    if item.key.from_me || media.local_path.is_some() || media.opaque.is_empty() {
        return;
    }
    if ctx
        .downloads
        .policy
        .should_download(emberzap_core::STATUS_BROADCAST, media)
    {
        crate::status::request_download(ctx, item.key.clone());
    }
}

/// Enfileira o download; pedidos repetidos da mesma mensagem são ignorados enquanto o
/// primeiro não termina.
pub(crate) fn request(ctx: &Ctx, key: MessageKey, origin: Origin) {
    let Some(ticket) = ctx.downloads.tracker().enqueue(&key, origin) else {
        log::debug!("download de {} já na fila ({origin:?})", key.id);
        return;
    };
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let reservation = Reservation {
            ctx: ctx.clone(),
            key: key.clone(),
            ticket,
        };
        let semaphore = match origin {
            Origin::Auto => ctx.downloads.auto.clone(),
            Origin::Manual => ctx.downloads.manual.clone(),
        };
        let Ok(_permit) = semaphore.acquire_owned().await else {
            return;
        };
        if !ctx.downloads.tracker().begin(&key, ticket) {
            // Um pedido da interface assumiu esta mensagem (o `finish` deste bilhete não
            // mexe na reserva dela).
            return;
        }
        if !ctx.is_alive() {
            return;
        }
        let result = download_with_retry(&ctx, &key, origin).await;
        drop(reservation);
        match result {
            Ok(()) => crate::thumbnails::after_download(&ctx, &key).await,
            Err(failure) => ctx.emit(emberzap_core::Event::MediaFailed {
                key,
                message: failure.message(),
            }),
        }
    });
}

async fn download_with_retry(ctx: &Ctx, key: &MessageKey, origin: Origin) -> Result<(), Failure> {
    let mut attempt = 0;
    loop {
        match download_once(ctx, key).await {
            Ok(()) => return Ok(()),
            Err((failure, detail)) => {
                log::warn!(
                    "download de mídia {} falhou ({origin:?}, tentativa {}): {failure:?}: {detail}",
                    key.id,
                    attempt + 1
                );
                match RETRY_DELAYS.get(attempt) {
                    Some(delay) if failure.retryable() && ctx.is_alive() => {
                        tokio::time::sleep(*delay).await;
                        attempt += 1;
                    }
                    _ => return Err(failure),
                }
            }
        }
    }
}

/// Uma tentativa; o erro vem com o detalhe técnico, que só vai para o log.
async fn download_once(ctx: &Ctx, key: &MessageKey) -> Result<(), (Failure, String)> {
    let store = ctx.store.clone();
    let lookup = key.clone();
    let message = match tokio::task::spawn_blocking(move || store.get_message(&lookup)).await {
        Ok(Ok(Some(message))) => message,
        Ok(Ok(None)) => return Err((Failure::NotFound, String::new())),
        Ok(Err(e)) => return Err((Failure::Store, format!("{e:#}"))),
        Err(e) => return Err((Failure::Store, e.to_string())),
    };
    let MessageContent::Media(media) = &message.content else {
        return Err((Failure::NoMedia, String::new()));
    };
    if let Err(e) = convert::decode_media_opaque(&media.opaque) {
        return Err((Failure::NoMediaData, format!("{e:#}")));
    }
    outbound::download_media(ctx, key.clone())
        .await
        .map_err(|e| (classify(&e), format!("{e:#}")))
}

/// Marca, no erro de `download_media`, a parte que veio da rede/biblioteca (o resto é disco
/// ou armazenamento local).
#[derive(Debug)]
pub(crate) struct RemoteFailure;

impl std::fmt::Display for RemoteFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("download ou descriptografia falhou")
    }
}

/// Por que um download não terminou; [`Failure::message`] é o texto do `mediaFailed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    NotFound,
    NoMedia,
    NoMediaData,
    /// 404/410: o arquivo saiu do servidor.
    Expired,
    /// 401/403 mesmo depois de a biblioteca renovar a autorização.
    Refused(u16),
    /// Outros códigos HTTP (429, 5xx).
    Server(u16),
    Network,
    Corrupt,
    Disk,
    Store,
}

impl Failure {
    fn retryable(&self) -> bool {
        matches!(self, Self::Network | Self::Server(_) | Self::Corrupt)
    }

    pub fn message(&self) -> String {
        match self {
            Self::NotFound => "A mensagem não está mais no histórico deste computador.".into(),
            Self::NoMedia => "Esta mensagem não tem mídia para baixar.".into(),
            Self::NoMediaData => {
                "Os dados para baixar esta mídia não vieram com a mensagem. Veja no celular.".into()
            }
            Self::Expired => "A mídia não está mais disponível no WhatsApp (expirou ou foi \
                              apagada). Peça para reenviarem."
                .into(),
            Self::Refused(code) => {
                format!("O WhatsApp recusou o download (HTTP {code}). Tente de novo mais tarde.")
            }
            Self::Server(code) => format!(
                "O servidor de mídia do WhatsApp não respondeu (HTTP {code}). Tente de novo \
                 mais tarde."
            ),
            Self::Network => {
                "Sem conexão para baixar a mídia. Confira a internet e tente de novo.".into()
            }
            Self::Corrupt => {
                "O arquivo baixado veio corrompido (falhou a verificação). Tente de novo.".into()
            }
            Self::Disk => "Não foi possível gravar o arquivo na pasta de mídia do EmberZap \
                           (disco cheio ou sem permissão?)."
                .into(),
            Self::Store => "Não foi possível ler ou atualizar o histórico local.".into(),
        }
    }
}

/// Erros da biblioteca sem código HTTP que indicam arquivo adulterado ou truncado.
const CORRUPT_MARKERS: &[&str] = &[
    "MAC mismatch",
    "SHA-256 mismatch",
    "PKCS7",
    "Invalid final media size",
    "Empty plaintext",
];

fn classify(error: &anyhow::Error) -> Failure {
    if error.downcast_ref::<RemoteFailure>().is_none() {
        return Failure::Disk;
    }
    if let Some(status) = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<HttpStatusError>())
        .map(|e| e.status)
    {
        return match status {
            404 | 410 => Failure::Expired,
            401 | 403 => Failure::Refused(status),
            _ => Failure::Server(status),
        };
    }
    let text = format!("{error:#}");
    if CORRUPT_MARKERS.iter().any(|marker| text.contains(marker)) {
        Failure::Corrupt
    } else if text.contains("Missing ") {
        Failure::NoMediaData
    } else {
        Failure::Network
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context as _;

    const MB: u64 = BYTES_PER_MB;

    fn key(id: &str) -> MessageKey {
        MessageKey {
            chat: "5511988887777@s.whatsapp.net".into(),
            id: id.into(),
            from_me: false,
        }
    }

    #[test]
    fn default_rules_match_types_ts() {
        let rules = AutoDownloadRules::default();
        for kind in [
            MediaKind::Image,
            MediaKind::Audio,
            MediaKind::Voice,
            MediaKind::Gif,
            MediaKind::Sticker,
        ] {
            assert!(rules.wants(kind), "{kind:?}");
        }
        assert!(!rules.wants(MediaKind::Video));
        assert!(!rules.wants(MediaKind::Document));
        assert_eq!(rules.max_size_mb, 16);
    }

    #[test]
    fn size_limit() {
        let rules = AutoDownloadRules::default();
        assert!(rules.accepts(MediaKind::Image, Some(16 * MB)));
        assert!(!rules.accepts(MediaKind::Image, Some(16 * MB + 1)));
        assert!(
            !rules.accepts(MediaKind::Image, None),
            "tamanho desconhecido"
        );
        // Figurinha ignora o limite (mas não a chave do tipo).
        assert!(rules.accepts(MediaKind::Sticker, Some(100 * MB)));
        assert!(rules.accepts(MediaKind::Sticker, None));
        let no_sticker = AutoDownloadRules {
            sticker: false,
            ..rules
        };
        assert!(!no_sticker.accepts(MediaKind::Sticker, Some(1)));
        let unlimited = AutoDownloadRules {
            max_size_mb: 0,
            ..rules
        };
        assert!(unlimited.accepts(MediaKind::Image, Some(2048 * MB)));
        assert!(unlimited.accepts(MediaKind::Voice, None));
        assert!(!unlimited.accepts(MediaKind::Video, Some(1)));
    }

    #[test]
    fn override_beats_default_and_master_switch() {
        let chat = "120363000000000000@g.us";
        let other = "5511900001111@s.whatsapp.net";
        let mut policy = AutoDownloadPolicy {
            enabled: true,
            ..AutoDownloadPolicy::default()
        };
        assert!(policy.should_download(other, MediaKind::Image, Some(MB)));
        assert!(!policy.should_download(other, MediaKind::Video, Some(MB)));

        // Exceção da conversa: só vídeo, sem limite.
        let only_video = AutoDownloadRules {
            image: false,
            audio: false,
            voice: false,
            video: true,
            gif: false,
            document: false,
            sticker: false,
            max_size_mb: 0,
        };
        policy.overrides.insert(chat.into(), only_video);
        assert!(policy.should_download(chat, MediaKind::Video, Some(500 * MB)));
        assert!(!policy.should_download(chat, MediaKind::Image, Some(1)));
        assert!(!policy.should_download(chat, MediaKind::Sticker, Some(1)));
        assert!(policy.should_download(other, MediaKind::Image, Some(MB)));

        // Chave geral desligada: só a conversa com exceção baixa.
        policy.enabled = false;
        assert!(policy.should_download(chat, MediaKind::Video, Some(MB)));
        assert!(!policy.should_download(other, MediaKind::Image, Some(MB)));
        assert!(!policy.should_download(other, MediaKind::Sticker, Some(1)));

        // Padrão do `Default`: nada.
        let none = AutoDownloadPolicy::default();
        assert!(!none.should_download(other, MediaKind::Image, Some(1)));
    }

    #[test]
    fn shared_handle_updates_live() {
        let handle = AutoDownload::default();
        let clone = handle.clone();
        let media = Media {
            kind: MediaKind::Image,
            mime: "image/jpeg".into(),
            file_name: None,
            size: Some(10),
            caption: None,
            duration_secs: None,
            width: None,
            height: None,
            thumbnail: None,
            local_path: None,
            opaque: vec![1],
        };
        assert!(!clone.should_download("a@s.whatsapp.net", &media));
        handle.set(AutoDownloadPolicy {
            enabled: true,
            ..AutoDownloadPolicy::default()
        });
        assert!(clone.should_download("a@s.whatsapp.net", &media));
        assert!(clone.get().enabled);
    }

    #[test]
    fn queue_does_not_duplicate_keys() {
        let mut tracker = Tracker::default();
        let a = key("A");
        let first = tracker.enqueue(&a, Origin::Manual).expect("primeiro");
        assert_eq!(tracker.enqueue(&a, Origin::Manual), None);
        assert_eq!(tracker.enqueue(&a, Origin::Auto), None);
        assert!(tracker.begin(&a, first));
        assert!(!tracker.begin(&a, first), "não começa duas vezes");
        assert_eq!(tracker.enqueue(&a, Origin::Manual), None, "em andamento");
        tracker.finish(&a, first);
        assert!(tracker.entries.is_empty());
        // Terminado, pode pedir de novo (ex.: tentar outra vez depois de falhar).
        assert!(tracker.enqueue(&a, Origin::Manual).is_some());

        // Outra mensagem é independente.
        let b = key("B");
        assert!(tracker.enqueue(&b, Origin::Auto).is_some());
        assert_eq!(tracker.entries.len(), 2);
    }

    #[test]
    fn manual_request_jumps_the_auto_queue() {
        let mut tracker = Tracker::default();
        let a = key("A");
        let auto = tracker.enqueue(&a, Origin::Auto).expect("automático");
        let manual = tracker.enqueue(&a, Origin::Manual).expect("fura a fila");
        assert_ne!(auto, manual);
        assert_eq!(tracker.enqueue(&a, Origin::Manual), None);
        assert_eq!(tracker.enqueue(&a, Origin::Auto), None);
        // A task automática desiste; o fim dela não apaga a reserva da manual.
        assert!(!tracker.begin(&a, auto));
        tracker.finish(&a, auto);
        assert!(tracker.begin(&a, manual));
        tracker.finish(&a, manual);
        assert!(tracker.entries.is_empty());

        // Automático já rodando: o pedido manual só espera o resultado.
        let running = tracker.enqueue(&a, Origin::Auto).expect("automático");
        assert!(tracker.begin(&a, running));
        assert_eq!(tracker.enqueue(&a, Origin::Manual), None);
    }

    fn remote(inner: anyhow::Error) -> anyhow::Error {
        Err::<(), _>(inner)
            .context(RemoteFailure)
            .expect_err("erro")
    }

    #[test]
    fn errors_become_useful_messages() {
        let status =
            |code| remote(anyhow::Error::new(HttpStatusError { status: code }).context("x"));
        assert_eq!(classify(&status(404)), Failure::Expired);
        assert_eq!(classify(&status(410)), Failure::Expired);
        assert_eq!(classify(&status(403)), Failure::Refused(403));
        assert_eq!(classify(&status(503)), Failure::Server(503));
        assert_eq!(
            classify(&remote(anyhow::anyhow!("MAC mismatch"))),
            Failure::Corrupt
        );
        assert_eq!(
            classify(&remote(anyhow::anyhow!("Missing direct_path"))),
            Failure::NoMediaData
        );
        assert_eq!(
            classify(&remote(anyhow::anyhow!("connection reset"))),
            Failure::Network
        );
        assert_eq!(
            classify(&anyhow::anyhow!("não foi possível gravar x")),
            Failure::Disk
        );
        assert!(Failure::Network.retryable());
        assert!(Failure::Server(500).retryable());
        assert!(!Failure::Expired.retryable());
        assert!(!Failure::Disk.retryable());
        assert!(Failure::Expired.message().contains("expirou"));
        assert!(Failure::Refused(403).message().contains("403"));
    }
}
