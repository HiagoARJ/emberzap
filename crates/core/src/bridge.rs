//! Canal entre a interface e o backend de protocolo.
//!
//! O backend grava tudo no [`ChatStore`](crate::store::ChatStore) e só avisa a
//! interface do que mudou; a interface relê do armazenamento.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{mpsc, oneshot};

use crate::call::{ActiveCall, CallCommand};
use crate::model::{
    Jid, MediaKind, MessageKey, PrivacySetting, PrivacySettings, PrivacyValue, Profile,
};
use crate::status::{ChannelCommand, StatusCommand};

#[derive(Clone, Debug, PartialEq)]
pub enum ConnectionState {
    Starting,
    /// Conteúdo do QR code a ser exibido para o telefone escanear.
    WaitingForQr {
        code: String,
        expires_in_secs: u64,
    },
    /// Código de 8 caracteres para "Conectar com número de telefone".
    PairingCode {
        code: String,
        expires_in_secs: u64,
    },
    Connecting,
    /// Conectado, recebendo o histórico inicial.
    Syncing,
    Online,
    Offline {
        reason: String,
    },
    LoggedOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatActivity {
    Idle,
    Typing,
    Recording,
}

#[derive(Clone, Debug)]
pub enum Event {
    Connection(ConnectionState),
    /// A lista de conversas mudou (nova conversa, não lidas, ordem, nome).
    ChatsChanged,
    /// Mensagens de uma conversa foram criadas ou alteradas.
    MessagesChanged {
        chat: Jid,
    },
    ContactsChanged,
    Activity {
        chat: Jid,
        participant: Jid,
        activity: ChatActivity,
    },
    Presence {
        jid: Jid,
        online: bool,
        last_seen: Option<i64>,
    },
    MediaDownloaded {
        key: MessageKey,
        path: PathBuf,
    },
    /// O download pedido por `Command::DownloadMedia` não terminou. O backend
    /// real emite só este evento nesse caso (não um `Error` junto): a falha
    /// pertence à mensagem e a interface a mostra nela.
    MediaFailed {
        key: MessageKey,
        message: String,
    },
    /// Conta pareada, emitido ao conectar; `jid` é o de telefone, sem dispositivo.
    Account {
        jid: Jid,
        push_name: Option<String>,
    },
    Error {
        context: String,
        message: String,
    },
    /// O código de segurança de um contato mudou (reinstalou o WhatsApp ou trocou de
    /// aparelho). A interface decide se grava o aviso na conversa.
    IdentityChanged {
        jid: Jid,
    },
    /// Alguém reagiu, ao vivo, a uma mensagem da própria conta (`emoji` nunca vazio).
    ReactionReceived {
        key: MessageKey,
        sender: Jid,
        emoji: String,
    },
    /// O histórico de ligações mudou (`ChatStore::list_calls`).
    CallsChanged,
    /// A ligação em andamento mudou de estado; `Ended` é o último evento dela.
    Call(ActiveCall),
    /// Status novos, vistos, apagados ou expirados (`ChatStore::list_statuses`).
    StatusChanged,
}

/// Resposta de um comando que é uma consulta (ou uma ação cujo erro a interface mostra no
/// lugar): o backend responde uma vez pelo canal, e quem pediu espera o
/// [`ReplyReceiver`]. Comandos precisam ser `Clone`, então o `oneshot` fica num
/// `Arc<Mutex<Option<_>>>`; a primeira resposta vale e as demais são ignoradas. Se o backend
/// soltar o comando sem responder, o receptor recebe `RecvError` — trate como "sem resposta".
pub struct Reply<T>(ReplySlot<T>);

type ReplySlot<T> = Arc<Mutex<Option<oneshot::Sender<Result<T, String>>>>>;

pub type ReplyReceiver<T> = oneshot::Receiver<Result<T, String>>;

impl<T> Reply<T> {
    pub fn channel() -> (Self, ReplyReceiver<T>) {
        let (tx, rx) = oneshot::channel();
        (Self(Arc::new(Mutex::new(Some(tx)))), rx)
    }

    /// Entrega o resultado; `false` se já respondido ou se ninguém espera mais.
    pub fn send(&self, result: Result<T, String>) -> bool {
        let sender = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        sender.is_some_and(|tx| tx.send(result).is_ok())
    }
}

impl<T> Clone for Reply<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> std::fmt::Debug for Reply<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reply")
    }
}

#[derive(Clone, Debug)]
pub enum Command {
    SendText {
        chat: Jid,
        text: String,
        quoted: Option<MessageKey>,
    },
    SendMedia {
        chat: Jid,
        path: PathBuf,
        kind: MediaKind,
        caption: Option<String>,
    },
    /// Figurinha com som: `sticker` (imagem/webp) e `sound` (Ogg/Opus mono 48 kHz, até ~10 s,
    /// como `emberzap_media::sticker_sound` gera).
    SendSoundSticker {
        chat: Jid,
        sticker: PathBuf,
        sound: PathBuf,
    },
    MarkRead {
        chat: Jid,
    },
    /// Mensagem de voz recebida foi ouvida: grava "reproduzida" (o microfone fica azul) e manda
    /// o recibo a quem enviou, como o WhatsApp.
    MarkPlayed {
        key: MessageKey,
    },
    DownloadMedia {
        key: MessageKey,
    },
    /// `emoji` vazio remove a reação.
    React {
        key: MessageKey,
        emoji: String,
    },
    Revoke {
        key: MessageKey,
    },
    /// Fixa no topo da conversa por `duration_secs` (24 h, 7 ou 30 dias) ou desafixa.
    Pin {
        key: MessageKey,
        pinned: bool,
        duration_secs: u32,
    },
    Edit {
        key: MessageKey,
        text: String,
    },
    SetTyping {
        chat: Jid,
        typing: bool,
    },
    SubscribePresence {
        jid: Jid,
    },
    FetchAvatar {
        jid: Jid,
        /// Um grupo em comum: o WhatsApp mostra a foto de quem não está na agenda quando o
        /// pedido diz de onde a pessoa é conhecida.
        group: Option<Jid>,
    },
    /// A foto em tamanho cheio (a do `FetchAvatar` é a miniatura), para ver ampliada. `None` =
    /// sem foto, ou escondida pela privacidade.
    FetchFullAvatar {
        jid: Jid,
        group: Option<Jid>,
        reply: Reply<Option<PathBuf>>,
    },
    RequestPairingCode {
        phone: String,
    },
    /// Tenta conectar de novo depois de um `Offline` que não reconecta sozinho
    /// (ex.: sessão aberta em outro lugar).
    Reconnect,
    Logout,
    Shutdown,

    // Ações de conversa sincronizadas com o celular (app state). Aplicadas no store antes
    // de enviar; se o envio falhar o backend desfaz e emite `Event::Error`.
    /// Marca como "não lida" (a bolinha sem número do WhatsApp): `unread = max(unread, 1)`.
    MarkUnread {
        chat: Jid,
    },
    /// O WhatsApp aceita no máximo [`MAX_PINNED`](crate::MAX_PINNED) fixadas.
    SetPinned {
        chat: Jid,
        pinned: bool,
    },
    SetArchived {
        chat: Jid,
        archived: bool,
    },
    /// `until` em Unix segundos; `Some(i64::MAX)` = para sempre; `None` tira o silêncio.
    SetMuted {
        chat: Jid,
        until: Option<i64>,
    },
    /// Apaga a conversa neste aparelho e nos vinculados (não apaga para os outros).
    DeleteChat {
        chat: Jid,
    },
    /// Apaga as mensagens mantendo a conversa.
    ClearChat {
        chat: Jid,
    },
    /// "Apagar para mim" de várias mensagens (podem ser de conversas diferentes).
    DeleteForMe {
        keys: Vec<MessageKey>,
    },
    /// Mensagens temporárias de uma conversa; `None` desliga. Envia o aviso (conversa
    /// direta) ou muda o grupo, e grava `set_chat_ephemeral`.
    SetChatDisappearing {
        chat: Jid,
        secs: Option<u32>,
        reply: Reply<()>,
    },

    // Perfil, privacidade e bloqueios: consultas com resposta.
    GetProfile {
        reply: Reply<Profile>,
    },
    SetPushName {
        name: String,
        reply: Reply<()>,
    },
    SetAbout {
        text: String,
        reply: Reply<()>,
    },
    /// JPEG já recortado (quadrado, 640 px).
    SetProfilePicture {
        jpeg: Vec<u8>,
        reply: Reply<()>,
    },
    RemoveProfilePicture {
        reply: Reply<()>,
    },
    GetPrivacy {
        reply: Reply<PrivacySettings>,
    },
    SetPrivacy {
        setting: PrivacySetting,
        value: PrivacyValue,
        reply: Reply<()>,
    },
    /// Prazo padrão das mensagens temporárias em conversas novas; `None` desliga.
    SetDefaultDisappearing {
        secs: Option<u32>,
        reply: Reply<()>,
    },
    GetBlocklist {
        reply: Reply<Vec<Jid>>,
    },
    Block {
        jid: Jid,
        reply: Reply<()>,
    },
    Unblock {
        jid: Jid,
        reply: Reply<()>,
    },
    /// Ligações (veja [`crate::call`]).
    Call(CallCommand),
    /// Status (veja [`crate::status`]).
    Status(StatusCommand),
    /// Canais (veja [`crate::status`]).
    Channel(ChannelCommand),
    /// Denunciar, encaminhar, estrela e listas (veja [`crate::chat_menu`]).
    ChatMenu(crate::chat_menu::ChatMenuCommand),
    /// Miniaturas e painel de figurinhas/GIFs (veja [`crate::media_ops`]).
    Media(crate::media_ops::MediaCommand),
}

impl Command {
    /// Responde com erro um comando que tem [`Reply`]; `false` se ele não tem (aí quem chama
    /// avisa de outro jeito, ex. `Event::Error`).
    pub fn reject(&self, message: &str) -> bool {
        match self {
            Self::SetChatDisappearing { reply, .. }
            | Self::SetPushName { reply, .. }
            | Self::SetAbout { reply, .. }
            | Self::SetProfilePicture { reply, .. }
            | Self::RemoveProfilePicture { reply }
            | Self::SetPrivacy { reply, .. }
            | Self::SetDefaultDisappearing { reply, .. }
            | Self::Block { reply, .. }
            | Self::Unblock { reply, .. } => {
                reply.send(Err(message.to_owned()));
                true
            }
            Self::GetProfile { reply } => {
                reply.send(Err(message.to_owned()));
                true
            }
            Self::FetchFullAvatar { reply, .. } => {
                reply.send(Err(message.to_owned()));
                true
            }
            Self::GetPrivacy { reply } => {
                reply.send(Err(message.to_owned()));
                true
            }
            Self::GetBlocklist { reply } => {
                reply.send(Err(message.to_owned()));
                true
            }
            Self::Call(call) => {
                call.reply().send(Err(message.to_owned()));
                true
            }
            Self::Status(command) => {
                command.reject(message);
                true
            }
            Self::Channel(command) => {
                command.reject(message);
                true
            }
            Self::ChatMenu(command) => {
                command.reject(message);
                true
            }
            Self::Media(command) => command.reject(message),
            _ => false,
        }
    }
}

/// Destino dos eventos do backend; pode ser chamado de qualquer thread.
pub type EventSink = Arc<dyn Fn(Event) + Send + Sync>;

/// Aviso de mensagem recebida para o sistema operacional.
#[derive(Clone, Debug)]
pub struct Notification {
    pub chat: Jid,
    pub title: String,
    pub body: String,
}

pub type NotifySink = Arc<dyn Fn(Notification) + Send + Sync>;

#[derive(Clone, Debug)]
pub struct CommandSender(mpsc::UnboundedSender<Command>);

pub type CommandReceiver = mpsc::UnboundedReceiver<Command>;

impl CommandSender {
    pub fn channel() -> (Self, CommandReceiver) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self(tx), rx)
    }

    /// Retorna `false` se o backend já encerrou.
    pub fn send(&self, command: Command) -> bool {
        self.0.send(command).is_ok()
    }
}
