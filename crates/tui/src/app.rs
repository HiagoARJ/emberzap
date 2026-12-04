//! Estado da interface e reação a teclas e eventos do backend. Não desenha
//! nada; `ui` lê este estado.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ferrozap_core::{
    ChatActivity, ChatKind, ChatStore, Command, CommandSender, ConnectionState, Event, Jid,
    Message, MessageContent, MessageKey,
};
use ratatui::crossterm::event::{
    Event as TermEvent, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};

use crate::input::Input;
use crate::list::{ChatList, ChatRow};

/// Mensagens carregadas por vez.
pub const PAGE: usize = 60;
const FLASH_FOR: Duration = Duration::from_secs(6);
const ACTIVITY_FOR: Duration = Duration::from_secs(20);
/// Sem tecla por esse tempo, avisamos que parou de digitar.
const TYPING_IDLE: Duration = Duration::from_secs(4);
/// O WhatsApp esquece o "digitando…" depois de uns 25 s; reenviamos antes.
const TYPING_REFRESH: Duration = Duration::from_secs(10);

pub const REACTIONS: [&str; 6] = ["👍", "❤️", "😂", "😮", "😢", "🙏"];

pub struct Backend {
    pub store: Arc<dyn ChatStore>,
    pub commands: CommandSender,
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    List,
    Messages,
    Input,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Popup {
    Help,
    ConfirmRevoke(MessageKey),
    /// `choice == REACTIONS.len()` é "remover reação".
    React {
        key: MessageKey,
        choice: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Compose {
    Normal,
    Reply {
        key: MessageKey,
        who: String,
        preview: String,
    },
    Edit {
        key: MessageKey,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashKind {
    Info,
    Error,
}

pub struct Flash {
    pub text: String,
    pub kind: FlashKind,
    pub at: Instant,
}

pub struct Activity {
    pub participant: Jid,
    pub activity: ChatActivity,
    pub at: Instant,
}

pub struct OpenChat {
    pub jid: Jid,
    pub kind: ChatKind,
    pub messages: Vec<Message>,
    /// `None` acompanha o fim da conversa.
    pub selected: Option<usize>,
    pub has_more: bool,
    /// Primeira linha visível; ajustada pelo desenho.
    pub scroll: usize,
    names: HashMap<Jid, String>,
}

impl OpenChat {
    pub fn selected_message(&self) -> Option<&Message> {
        self.selected.and_then(|i| self.messages.get(i))
    }

    pub fn name_of(&self, jid: &str) -> Option<&str> {
        self.names.get(jid).map(String::as_str)
    }
}

struct TypingSent {
    chat: Jid,
    last_key: Instant,
    last_sent: Instant,
}

pub struct App {
    pub store: Arc<dyn ChatStore>,
    commands: CommandSender,
    pub title: String,
    pub connection: ConnectionState,
    pub connection_at: Instant,
    pub chats: ChatList,
    pub list_offset: usize,
    pub searching: bool,
    pub open: Option<OpenChat>,
    pub focus: Focus,
    pub input: Input,
    pub compose: Compose,
    pub popup: Option<Popup>,
    /// Número sendo digitado na tela de pareamento.
    pub phone_entry: Option<Input>,
    pub flash: Option<Flash>,
    pub activity: HashMap<Jid, Activity>,
    pub presence: HashMap<Jid, (bool, Option<i64>)>,
    drafts: HashMap<Jid, String>,
    typing: Option<TypingSent>,
    pending_open: HashSet<MessageKey>,
    last_second: u64,
    pub dirty: bool,
    pub quit: bool,
}

impl App {
    pub fn new(backend: Backend) -> Self {
        let mut app = Self {
            store: backend.store,
            commands: backend.commands,
            title: backend.title,
            connection: ConnectionState::Starting,
            connection_at: Instant::now(),
            chats: ChatList::default(),
            list_offset: 0,
            searching: false,
            open: None,
            focus: Focus::List,
            input: Input::default(),
            compose: Compose::Normal,
            popup: None,
            phone_entry: None,
            flash: None,
            activity: HashMap::new(),
            presence: HashMap::new(),
            drafts: HashMap::new(),
            typing: None,
            pending_open: HashSet::new(),
            last_second: 0,
            dirty: true,
            quit: false,
        };
        app.reload_chats();
        app
    }

    pub fn pairing_screen(&self) -> bool {
        matches!(
            self.connection,
            ConnectionState::WaitingForQr { .. } | ConnectionState::PairingCode { .. }
        )
    }

    /// Segundos restantes do QR ou do código de pareamento.
    pub fn pairing_remaining(&self) -> Option<u64> {
        match &self.connection {
            ConnectionState::WaitingForQr {
                expires_in_secs, ..
            }
            | ConnectionState::PairingCode {
                expires_in_secs, ..
            } => Some(expires_in_secs.saturating_sub(self.connection_at.elapsed().as_secs())),
            _ => None,
        }
    }

    fn send(&mut self, command: Command) {
        if !self.commands.send(command) {
            self.flash_error("o backend encerrou; reinicie o ferrozap-tui");
        }
    }

    pub fn flash_info(&mut self, text: impl Into<String>) {
        self.flash = Some(Flash {
            text: text.into(),
            kind: FlashKind::Info,
            at: Instant::now(),
        });
        self.dirty = true;
    }

    pub fn flash_error(&mut self, text: impl Into<String>) {
        self.flash = Some(Flash {
            text: text.into(),
            kind: FlashKind::Error,
            at: Instant::now(),
        });
        self.dirty = true;
    }

    // ----- dados -----

    pub fn reload_chats(&mut self) {
        let chats = match self.store.list_chats() {
            Ok(chats) => chats,
            Err(err) => {
                self.flash_error(format!("lendo conversas: {err:#}"));
                return;
            }
        };
        let now = chrono::Utc::now().timestamp();
        let rows = chats
            .iter()
            .filter(|chat| !chat.archived)
            .map(|chat| ChatRow::new(chat, self.store.display_name(&chat.jid), now))
            .collect();
        self.chats.set_rows(rows);
        if let Some(open) = &self.open
            && self.chats.get(&open.jid).is_some_and(|row| row.unread > 0)
        {
            let chat = open.jid.clone();
            self.send(Command::MarkRead { chat });
        }
        self.dirty = true;
    }

    fn resolve_names(&self, messages: &[Message], names: &mut HashMap<Jid, String>) {
        for message in messages {
            if message.key.from_me || names.contains_key(&message.sender) {
                continue;
            }
            let mut name = self.store.display_name(&message.sender);
            // Sem contato salvo, o nome de perfil da mensagem é melhor que o número.
            if name.starts_with('+')
                && let Some(push) = message.sender_name.as_deref().filter(|n| !n.is_empty())
            {
                name = format!("~{push}");
            }
            names.insert(message.sender.clone(), name);
        }
    }

    fn quoted_names(&self, messages: &[Message], names: &mut HashMap<Jid, String>) {
        for quoted in messages.iter().filter_map(|m| m.quoted.as_ref()) {
            if !names.contains_key(&quoted.sender) {
                names.insert(
                    quoted.sender.clone(),
                    self.store.display_name(&quoted.sender),
                );
            }
        }
    }

    pub fn open_chat(&mut self, jid: &str) {
        if self.open.as_ref().is_some_and(|open| open.jid == jid) {
            self.focus = Focus::Input;
            self.dirty = true;
            return;
        }
        self.stop_typing();
        if let Some(open) = &self.open {
            let draft = self.input.take();
            if draft.is_empty() {
                self.drafts.remove(&open.jid);
            } else {
                self.drafts.insert(open.jid.clone(), draft);
            }
        } else {
            self.input.take();
        }
        if let Some(draft) = self.drafts.remove(jid) {
            self.input.set(&draft);
        }
        self.compose = Compose::Normal;
        let messages = match self.store.list_messages(jid, None, PAGE) {
            Ok(messages) => messages,
            Err(err) => {
                self.flash_error(format!("lendo mensagens: {err:#}"));
                Vec::new()
            }
        };
        let mut names = HashMap::new();
        self.resolve_names(&messages, &mut names);
        self.quoted_names(&messages, &mut names);
        let kind = ChatKind::from_jid(jid);
        self.open = Some(OpenChat {
            jid: jid.to_owned(),
            kind,
            has_more: messages.len() >= PAGE,
            messages,
            selected: None,
            scroll: 0,
            names,
        });
        self.chats.select_jid(jid);
        self.send(Command::MarkRead {
            chat: jid.to_owned(),
        });
        if kind == ChatKind::Direct {
            self.send(Command::SubscribePresence {
                jid: jid.to_owned(),
            });
        }
        self.focus = Focus::Input;
        self.dirty = true;
    }

    fn reload_messages(&mut self) {
        let Some(open) = &self.open else { return };
        let count = open.messages.len().max(PAGE);
        let selected_key = open.selected_message().map(|m| m.key.clone());
        let jid = open.jid.clone();
        let messages = match self.store.list_messages(&jid, None, count) {
            Ok(messages) => messages,
            Err(err) => {
                self.flash_error(format!("lendo mensagens: {err:#}"));
                return;
            }
        };
        let mut names = self
            .open
            .as_mut()
            .map(|open| std::mem::take(&mut open.names))
            .unwrap_or_default();
        self.resolve_names(&messages, &mut names);
        self.quoted_names(&messages, &mut names);
        if let Some(open) = &mut self.open {
            open.selected = selected_key.and_then(|key| messages.iter().position(|m| m.key == key));
            open.messages = messages;
            open.names = names;
        }
        self.dirty = true;
    }

    fn load_older(&mut self) {
        let Some(open) = &self.open else { return };
        if !open.has_more {
            return;
        }
        let Some(first) = open.messages.first().map(|m| m.key.clone()) else {
            return;
        };
        let jid = open.jid.clone();
        let older = match self.store.list_messages(&jid, Some(&first), PAGE) {
            Ok(older) => older,
            Err(err) => {
                self.flash_error(format!("lendo mensagens: {err:#}"));
                return;
            }
        };
        let mut names = self
            .open
            .as_mut()
            .map(|open| std::mem::take(&mut open.names))
            .unwrap_or_default();
        self.resolve_names(&older, &mut names);
        self.quoted_names(&older, &mut names);
        if let Some(open) = &mut self.open {
            open.has_more = older.len() >= PAGE;
            let added = older.len();
            open.selected = open.selected.map(|i| i + added);
            let mut merged = older;
            merged.append(&mut open.messages);
            open.messages = merged;
            open.names = names;
        }
        self.dirty = true;
    }

    // ----- eventos do backend -----

    pub fn handle_event(&mut self, event: Event) {
        self.dirty = true;
        match event {
            Event::Connection(state) => {
                let was_pairing = self.pairing_screen();
                if state != self.connection {
                    self.connection_at = Instant::now();
                }
                self.connection = state;
                if was_pairing && !self.pairing_screen() {
                    self.phone_entry = None;
                }
                if matches!(
                    self.connection,
                    ConnectionState::Syncing | ConnectionState::Online
                ) {
                    self.reload_chats();
                }
            }
            Event::ChatsChanged | Event::ContactsChanged => {
                if matches!(event, Event::ContactsChanged)
                    && let Some(open) = &mut self.open
                {
                    open.names.clear();
                }
                self.reload_chats();
                if matches!(event, Event::ContactsChanged) {
                    self.reload_messages();
                }
            }
            Event::MessagesChanged { chat } => {
                if self.open.as_ref().is_some_and(|open| open.jid == chat) {
                    self.reload_messages();
                }
                self.reload_chats();
            }
            Event::Activity {
                chat,
                participant,
                activity,
            } => {
                if activity == ChatActivity::Idle {
                    self.activity.remove(&chat);
                } else {
                    self.activity.insert(
                        chat,
                        Activity {
                            participant,
                            activity,
                            at: Instant::now(),
                        },
                    );
                }
            }
            Event::Presence {
                jid,
                online,
                last_seen,
            } => {
                self.presence.insert(jid, (online, last_seen));
            }
            Event::MediaDownloaded { key, path } => {
                if self.pending_open.remove(&key) {
                    self.open_path(&path);
                }
                if self.open.as_ref().is_some_and(|open| open.jid == key.chat) {
                    self.reload_messages();
                }
            }
            Event::MediaFailed { key, message } => {
                self.pending_open.remove(&key);
                self.flash_error(format!("Download falhou: {message}"));
            }
            Event::Account { .. }
            | Event::IdentityChanged { .. }
            | Event::CallsChanged
            | Event::Call(_)
            | Event::StatusChanged
            | Event::ReactionReceived { .. } => {}
            Event::Error { context, message } => {
                self.flash_error(format!("{context}: {message}"));
            }
        }
    }

    /// Expira avisos e "digitando…" e manda o fim da digitação após a pausa.
    pub fn tick(&mut self, now: Instant) {
        if self
            .flash
            .as_ref()
            .is_some_and(|f| now.duration_since(f.at) > FLASH_FOR)
        {
            self.flash = None;
            self.dirty = true;
        }
        let before = self.activity.len();
        self.activity
            .retain(|_, a| now.duration_since(a.at) < ACTIVITY_FOR);
        if self.activity.len() != before {
            self.dirty = true;
        }
        if self
            .typing
            .as_ref()
            .is_some_and(|t| now.duration_since(t.last_key) > TYPING_IDLE)
        {
            self.stop_typing();
        }
        if self.pairing_screen() {
            let second = self.connection_at.elapsed().as_secs();
            if second != self.last_second {
                self.last_second = second;
                self.dirty = true;
            }
        }
    }

    fn note_typing(&mut self) {
        if matches!(self.compose, Compose::Edit { .. }) {
            return;
        }
        let Some(chat) = self.open.as_ref().map(|open| open.jid.clone()) else {
            return;
        };
        if self.input.is_blank() {
            self.stop_typing();
            return;
        }
        let now = Instant::now();
        match &mut self.typing {
            Some(t) if t.chat == chat => {
                t.last_key = now;
                if now.duration_since(t.last_sent) > TYPING_REFRESH {
                    t.last_sent = now;
                    self.send(Command::SetTyping { chat, typing: true });
                }
            }
            _ => {
                self.stop_typing();
                self.typing = Some(TypingSent {
                    chat: chat.clone(),
                    last_key: now,
                    last_sent: now,
                });
                self.send(Command::SetTyping { chat, typing: true });
            }
        }
    }

    fn stop_typing(&mut self) {
        if let Some(t) = self.typing.take() {
            self.send(Command::SetTyping {
                chat: t.chat,
                typing: false,
            });
        }
    }

    // ----- teclado -----

    /// `burst` indica que outra tecla de texto já chegou junto com esta, o que
    /// em terminais sem colagem entre colchetes significa texto colado: aí o
    /// Enter vira quebra de linha em vez de enviar pedaços da colagem.
    pub fn handle_terminal_event(&mut self, event: TermEvent, burst: bool) {
        match event {
            TermEvent::Key(key) if key.kind != KeyEventKind::Release => self.handle_key(key, burst),
            TermEvent::Paste(text) => self.paste(&text),
            TermEvent::Resize(..) => self.dirty = true,
            _ => {}
        }
    }

    fn paste(&mut self, text: &str) {
        self.dirty = true;
        if let Some(phone) = &mut self.phone_entry {
            phone.insert_str(text.trim());
        } else if self.searching {
            let filter = format!("{}{}", self.chats.filter(), text.replace(['\r', '\n'], " "));
            self.chats.set_filter(filter);
        } else if self.open.is_some() {
            self.focus = Focus::Input;
            self.input.insert_str(text);
            self.note_typing();
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent, burst: bool) {
        self.dirty = true;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && matches!(key.code, KeyCode::Char('c' | 'q')) {
            self.request_quit();
            return;
        }
        if key.code == KeyCode::F(1) {
            self.popup = match self.popup {
                Some(Popup::Help) => None,
                _ => Some(Popup::Help),
            };
            return;
        }
        if let Some(popup) = self.popup.clone() {
            self.popup_key(popup, key);
            return;
        }
        if self.pairing_screen() {
            self.pairing_key(key);
            return;
        }
        match self.focus {
            Focus::List => self.list_key(key),
            Focus::Messages => self.messages_key(key),
            Focus::Input => self.input_key(key, burst),
        }
    }

    pub fn request_quit(&mut self) {
        self.stop_typing();
        let _ = self.commands.send(Command::Shutdown);
        self.quit = true;
    }

    fn popup_key(&mut self, popup: Popup, key: KeyEvent) {
        match popup {
            Popup::Help => self.popup = None,
            Popup::ConfirmRevoke(target) => {
                self.popup = None;
                if matches!(
                    key.code,
                    KeyCode::Char('s' | 'S' | 'y' | 'Y') | KeyCode::Enter
                ) {
                    self.send(Command::Revoke { key: target });
                }
            }
            Popup::React {
                key: target,
                choice,
            } => {
                let last = REACTIONS.len();
                let pick = |app: &mut Self, choice: usize| {
                    app.popup = None;
                    let emoji = REACTIONS.get(choice).copied().unwrap_or_default();
                    app.send(Command::React {
                        key: target.clone(),
                        emoji: emoji.to_owned(),
                    });
                };
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => self.popup = None,
                    KeyCode::Left | KeyCode::Char('h') => {
                        self.popup = Some(Popup::React {
                            key: target.clone(),
                            choice: choice.checked_sub(1).unwrap_or(last),
                        });
                    }
                    KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
                        self.popup = Some(Popup::React {
                            key: target.clone(),
                            choice: if choice >= last { 0 } else { choice + 1 },
                        });
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => pick(self, choice),
                    KeyCode::Char(c @ '1'..='7') => pick(self, c as usize - '1' as usize),
                    KeyCode::Char('0' | 'x') | KeyCode::Delete | KeyCode::Backspace => {
                        pick(self, last);
                    }
                    _ => {}
                }
            }
        }
    }

    fn pairing_key(&mut self, key: KeyEvent) {
        if let Some(phone) = &mut self.phone_entry {
            match key.code {
                KeyCode::Esc => self.phone_entry = None,
                KeyCode::Enter => {
                    let digits: String =
                        phone.text().chars().filter(char::is_ascii_digit).collect();
                    if digits.len() < 10 {
                        self.flash_error("informe o número com DDI e DDD, ex.: 55 11 91234-5678");
                        return;
                    }
                    self.phone_entry = None;
                    self.flash_info("pedindo código de pareamento…");
                    self.send(Command::RequestPairingCode { phone: digits });
                }
                KeyCode::Backspace => phone.backspace(),
                KeyCode::Left => phone.left(),
                KeyCode::Right => phone.right(),
                KeyCode::Char(c)
                    if c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')') =>
                {
                    phone.insert(c);
                }
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Char('p' | 'P') => self.phone_entry = Some(Input::default()),
            KeyCode::Char('q') => self.request_quit(),
            KeyCode::Char('?') => self.popup = Some(Popup::Help),
            _ => {}
        }
    }

    fn list_key(&mut self, key: KeyEvent) {
        if self.searching {
            match key.code {
                KeyCode::Esc => {
                    self.searching = false;
                    self.chats.set_filter(String::new());
                }
                KeyCode::Enter => {
                    self.searching = false;
                    if let Some(jid) = self.chats.selected_jid().map(str::to_owned) {
                        self.open_chat(&jid);
                    }
                }
                KeyCode::Down => self.chats.move_by(1),
                KeyCode::Up => self.chats.move_by(-1),
                KeyCode::Tab => self.searching = false,
                KeyCode::Backspace => {
                    let mut filter = self.chats.filter().to_owned();
                    filter.pop();
                    self.chats.set_filter(filter);
                }
                KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    let filter = format!("{}{c}", self.chats.filter());
                    self.chats.set_filter(filter);
                }
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => self.chats.move_by(1),
            KeyCode::Up | KeyCode::Char('k') => self.chats.move_by(-1),
            KeyCode::PageDown => self.chats.move_by(10),
            KeyCode::PageUp => self.chats.move_by(-10),
            KeyCode::Home | KeyCode::Char('g') => self.chats.first(),
            KeyCode::End | KeyCode::Char('G') => self.chats.last(),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                if let Some(jid) = self.chats.selected_jid().map(str::to_owned) {
                    self.open_chat(&jid);
                }
            }
            KeyCode::Char('/') => self.searching = true,
            KeyCode::Esc => {
                if !self.chats.filter().is_empty() {
                    self.chats.set_filter(String::new());
                }
            }
            KeyCode::Tab => {
                if self.open.is_some() {
                    self.focus = Focus::Input;
                }
            }
            KeyCode::BackTab => {
                if self.open.is_some() {
                    self.enter_messages();
                }
            }
            KeyCode::Char('?') => self.popup = Some(Popup::Help),
            KeyCode::Char('q') => self.request_quit(),
            _ => {}
        }
    }

    fn enter_messages(&mut self) {
        if let Some(open) = &mut self.open {
            if open.selected.is_none() && !open.messages.is_empty() {
                open.selected = Some(open.messages.len() - 1);
            }
            self.focus = Focus::Messages;
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let Some(open) = &mut self.open else { return };
        if open.messages.is_empty() {
            return;
        }
        let last = open.messages.len() - 1;
        let current = open.selected.unwrap_or(last);
        let wanted = current as isize + delta;
        if wanted < 0 {
            let had_more = open.has_more;
            open.selected = Some(0);
            if had_more {
                self.load_older();
                if let Some(open) = &mut self.open {
                    let target = open.selected.unwrap_or(0) as isize + wanted;
                    open.selected = Some(target.max(0) as usize);
                }
            }
            return;
        }
        open.selected = Some((wanted as usize).min(last));
    }

    fn messages_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::PageUp => self.move_selection(-10),
            KeyCode::PageDown => self.move_selection(10),
            KeyCode::Home | KeyCode::Char('g') => {
                if let Some(open) = &mut self.open
                    && !open.messages.is_empty()
                {
                    open.selected = Some(0);
                }
            }
            KeyCode::End | KeyCode::Char('G') => {
                if let Some(open) = &mut self.open {
                    open.selected = open.messages.len().checked_sub(1);
                }
            }
            KeyCode::Char('r') => self.start_reply(),
            KeyCode::Char('e') => self.start_react(),
            KeyCode::Char('d') => self.start_revoke(),
            KeyCode::Char('E') => self.start_edit(),
            KeyCode::Char('o') | KeyCode::Enter => self.open_selected_media(),
            KeyCode::Tab => self.focus = Focus::List,
            KeyCode::BackTab | KeyCode::Esc | KeyCode::Char('i') => {
                if let Some(open) = &mut self.open {
                    open.selected = None;
                }
                self.focus = Focus::Input;
            }
            KeyCode::Char('?') => self.popup = Some(Popup::Help),
            KeyCode::Char('q') => self.request_quit(),
            _ => {}
        }
    }

    fn selected_message(&self) -> Option<Message> {
        self.open
            .as_ref()
            .and_then(OpenChat::selected_message)
            .cloned()
    }

    fn start_reply(&mut self) {
        let Some(message) = self.selected_message() else {
            return;
        };
        if matches!(
            message.content,
            MessageContent::Revoked | MessageContent::System(_)
        ) {
            return;
        }
        let who = if message.key.from_me {
            "você".to_owned()
        } else {
            self.open
                .as_ref()
                .and_then(|open| open.name_of(&message.sender))
                .map_or_else(|| self.store.display_name(&message.sender), str::to_owned)
        };
        self.compose = Compose::Reply {
            key: message.key,
            who,
            preview: message.content.preview(),
        };
        self.focus = Focus::Input;
        if let Some(open) = &mut self.open {
            open.selected = None;
        }
    }

    fn start_react(&mut self) {
        let Some(message) = self.selected_message() else {
            return;
        };
        if matches!(
            message.content,
            MessageContent::Revoked | MessageContent::System(_)
        ) {
            return;
        }
        self.popup = Some(Popup::React {
            key: message.key,
            choice: 0,
        });
    }

    fn start_revoke(&mut self) {
        let Some(message) = self.selected_message() else {
            return;
        };
        if !message.key.from_me || matches!(message.content, MessageContent::Revoked) {
            self.flash_info("só dá para apagar mensagens suas");
            return;
        }
        self.popup = Some(Popup::ConfirmRevoke(message.key));
    }

    fn start_edit(&mut self) {
        let Some(message) = self.selected_message() else {
            return;
        };
        let text = match &message.content {
            MessageContent::Text(text) if message.key.from_me => text.clone(),
            _ => {
                self.flash_info("só dá para editar textos enviados por você");
                return;
            }
        };
        self.stop_typing();
        self.input.set(&text);
        self.compose = Compose::Edit { key: message.key };
        self.focus = Focus::Input;
    }

    fn open_selected_media(&mut self) {
        let Some(message) = self.selected_message() else {
            return;
        };
        match &message.content {
            MessageContent::Media(media) => match &media.local_path {
                Some(path) if path.exists() => self.open_path(path),
                _ => {
                    self.pending_open.insert(message.key.clone());
                    self.flash_info("baixando mídia…");
                    self.send(Command::DownloadMedia { key: message.key });
                }
            },
            MessageContent::Location {
                latitude,
                longitude,
                ..
            } => {
                let url = format!("https://www.google.com/maps?q={latitude},{longitude}");
                if let Err(err) = open::that_detached(&url) {
                    self.flash_error(format!("abrindo mapa: {err}"));
                }
            }
            _ => {}
        }
    }

    fn open_path(&mut self, path: &Path) {
        if let Err(err) = open::that_detached(path) {
            self.flash_error(format!("abrindo {}: {err}", path.display()));
        }
    }

    fn input_key(&mut self, key: KeyEvent, burst: bool) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        if self.open.is_none() {
            self.focus = Focus::List;
            return;
        }
        match key.code {
            KeyCode::Enter if alt || shift || burst => {
                self.input.insert('\n');
                self.note_typing();
            }
            KeyCode::Char('j') if ctrl => {
                self.input.insert('\n');
                self.note_typing();
            }
            KeyCode::Enter => self.submit(),
            KeyCode::Esc => {
                if matches!(self.compose, Compose::Edit { .. }) {
                    self.input.take();
                }
                if self.compose == Compose::Normal {
                    self.focus = Focus::List;
                } else {
                    self.compose = Compose::Normal;
                }
            }
            KeyCode::Tab => self.enter_messages(),
            KeyCode::BackTab => self.focus = Focus::List,
            KeyCode::Up if self.input.text().is_empty() => self.enter_messages(),
            KeyCode::PageUp => {
                self.enter_messages();
                self.move_selection(-10);
            }
            KeyCode::Backspace if ctrl || alt => {
                self.input.delete_word();
                self.note_typing();
            }
            KeyCode::Char('w') if ctrl => {
                self.input.delete_word();
                self.note_typing();
            }
            KeyCode::Char('u') if ctrl => {
                self.input.take();
                self.note_typing();
            }
            KeyCode::Backspace => {
                self.input.backspace();
                self.note_typing();
            }
            KeyCode::Delete => {
                self.input.delete();
                self.note_typing();
            }
            KeyCode::Left => self.input.left(),
            KeyCode::Right => self.input.right(),
            KeyCode::Home => self.input.home(),
            KeyCode::End => self.input.end(),
            KeyCode::Char(c) if !ctrl => {
                self.input.insert(c);
                self.note_typing();
            }
            _ => {}
        }
    }

    fn submit(&mut self) {
        let Some(chat) = self.open.as_ref().map(|open| open.jid.clone()) else {
            return;
        };
        if self.input.is_blank() {
            return;
        }
        let text = self.input.take().trim_end().to_owned();
        self.stop_typing();
        let command = match std::mem::replace(&mut self.compose, Compose::Normal) {
            Compose::Edit { key } => Command::Edit { key, text },
            Compose::Reply { key, .. } => Command::SendText {
                chat,
                text,
                quoted: Some(key),
            },
            Compose::Normal => Command::SendText {
                chat,
                text,
                quoted: None,
            },
        };
        self.send(command);
        if let Some(open) = &mut self.open {
            open.selected = None;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::demo::{MemoryStore, seed};
    use ferrozap_core::CommandReceiver;
    use ratatui::crossterm::event::KeyEventState;

    pub fn key(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    pub fn test_app() -> (App, CommandReceiver) {
        let store = Arc::new(MemoryStore::default());
        let _ = seed(store.as_ref(), crate::ui::tests::now_ts());
        let (commands, rx) = CommandSender::channel();
        let mut app = App::new(Backend {
            store,
            commands,
            title: "ferrozap (teste)".into(),
        });
        app.handle_event(Event::Connection(ConnectionState::Online));
        (app, rx)
    }

    fn drain(rx: &mut CommandReceiver) -> Vec<Command> {
        let mut out = Vec::new();
        while let Ok(command) = rx.try_recv() {
            out.push(command);
        }
        out
    }

    fn type_text(app: &mut App, text: &str) {
        for c in text.chars() {
            app.handle_key(key(KeyCode::Char(c)), false);
        }
    }

    #[test]
    fn open_sends_mark_read_and_send_text() {
        let (mut app, mut rx) = test_app();
        drain(&mut rx);
        app.handle_key(key(KeyCode::Enter), false);
        let opened = app.open.as_ref().map(|o| o.jid.clone());
        assert!(opened.is_some());
        let commands = drain(&mut rx);
        assert!(
            commands
                .iter()
                .any(|c| matches!(c, Command::MarkRead { .. }))
        );
        assert_eq!(app.focus, Focus::Input);

        type_text(&mut app, "olá");
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [Command::SetTyping { typing: true, .. }]
        ));
        let mut alt_enter = key(KeyCode::Enter);
        alt_enter.modifiers = KeyModifiers::ALT;
        app.handle_key(alt_enter, false);
        type_text(&mut app, "mundo");
        app.handle_key(key(KeyCode::Enter), false);
        let commands = drain(&mut rx);
        assert!(matches!(
            commands[0],
            Command::SetTyping { typing: false, .. }
        ));
        match &commands[1] {
            Command::SendText { text, quoted, .. } => {
                assert_eq!(text, "olá\nmundo");
                assert!(quoted.is_none());
            }
            other => panic!("esperava SendText, veio {other:?}"),
        }
        assert!(app.input.text().is_empty());
    }

    #[test]
    fn burst_enter_becomes_newline() {
        let (mut app, mut rx) = test_app();
        app.handle_key(key(KeyCode::Enter), false);
        type_text(&mut app, "a");
        app.handle_key(key(KeyCode::Enter), true);
        type_text(&mut app, "b");
        assert_eq!(app.input.text(), "a\nb");
        assert!(
            !drain(&mut rx)
                .iter()
                .any(|c| matches!(c, Command::SendText { .. }))
        );
    }

    #[test]
    fn reply_and_react_on_selected_message() {
        let (mut app, mut rx) = test_app();
        app.handle_key(key(KeyCode::Enter), false);
        app.handle_key(key(KeyCode::Tab), false);
        assert_eq!(app.focus, Focus::Messages);
        // A última da família é aviso do sistema, que não aceita reação.
        app.handle_key(key(KeyCode::Char('k')), false);
        let selected = app
            .open
            .as_ref()
            .and_then(OpenChat::selected_message)
            .map(|m| m.key.clone());
        app.handle_key(key(KeyCode::Char('e')), false);
        app.handle_key(key(KeyCode::Right), false);
        app.handle_key(key(KeyCode::Enter), false);
        let commands = drain(&mut rx);
        match commands.last() {
            Some(Command::React { key, emoji }) => {
                assert_eq!(Some(key), selected.as_ref());
                assert_eq!(emoji, "❤️");
            }
            other => panic!("esperava React, veio {other:?}"),
        }
        app.handle_key(key(KeyCode::Char('r')), false);
        assert!(matches!(app.compose, Compose::Reply { .. }));
        type_text(&mut app, "ok");
        app.handle_key(key(KeyCode::Enter), false);
        let sent = drain(&mut rx).into_iter().find_map(|c| match c {
            Command::SendText { quoted, .. } => Some(quoted),
            _ => None,
        });
        assert_eq!(sent, Some(selected));
    }

    #[test]
    fn revoke_requires_own_message_and_confirmation() {
        let (mut app, mut rx) = test_app();
        app.handle_key(key(KeyCode::Enter), false); // família, fixada
        app.handle_key(key(KeyCode::Tab), false);
        // Última é aviso do sistema; a anterior é "Eu levo!" (nossa).
        app.handle_key(key(KeyCode::Char('k')), false);
        app.handle_key(key(KeyCode::Char('d')), false);
        assert!(matches!(app.popup, Some(Popup::ConfirmRevoke(_))));
        app.handle_key(key(KeyCode::Char('n')), false);
        assert!(app.popup.is_none());
        app.handle_key(key(KeyCode::Char('d')), false);
        app.handle_key(key(KeyCode::Char('s')), false);
        assert!(
            drain(&mut rx)
                .iter()
                .any(|c| matches!(c, Command::Revoke { .. }))
        );
        app.handle_key(key(KeyCode::Char('k')), false);
        app.handle_key(key(KeyCode::Char('d')), false);
        assert!(
            app.popup.is_none(),
            "mensagem de outra pessoa não abre confirmação"
        );
    }

    #[test]
    fn edit_prefills_and_sends_edit() {
        let (mut app, mut rx) = test_app();
        app.handle_key(key(KeyCode::Enter), false);
        app.handle_key(key(KeyCode::Tab), false);
        app.handle_key(key(KeyCode::Char('k')), false);
        app.handle_key(key(KeyCode::Char('E')), false);
        assert_eq!(app.input.text(), "Eu levo!");
        type_text(&mut app, " 🥤");
        app.handle_key(key(KeyCode::Enter), false);
        let edit = drain(&mut rx).into_iter().find_map(|c| match c {
            Command::Edit { text, .. } => Some(text),
            _ => None,
        });
        assert_eq!(edit.as_deref(), Some("Eu levo! 🥤"));
    }

    #[test]
    fn page_up_loads_older_messages() {
        let (mut app, _rx) = test_app();
        let bruno = app
            .chats
            .visible()
            .position(|r| r.name == "Bruno")
            .unwrap_or_default();
        app.chats.move_by(bruno as isize);
        app.handle_key(key(KeyCode::Enter), false);
        let before = app.open.as_ref().map_or(0, |o| o.messages.len());
        assert_eq!(before, PAGE);
        for _ in 0..15 {
            app.handle_key(key(KeyCode::PageUp), false);
        }
        let open = app.open.as_ref().expect("conversa aberta");
        assert_eq!(open.messages.len(), 121);
        assert!(!open.has_more);
    }

    #[test]
    fn search_filters_and_esc_clears() {
        let (mut app, _rx) = test_app();
        app.handle_key(key(KeyCode::Char('/')), false);
        type_text(&mut app, "familia");
        assert_eq!(app.chats.visible_len(), 1);
        app.handle_key(key(KeyCode::Esc), false);
        assert!(app.chats.visible_len() > 1);
        assert!(!app.searching);
    }

    #[test]
    fn quit_sends_shutdown() {
        let (mut app, mut rx) = test_app();
        app.handle_key(key(KeyCode::Char('q')), false);
        assert!(app.quit);
        assert!(
            drain(&mut rx)
                .iter()
                .any(|c| matches!(c, Command::Shutdown))
        );
    }

    #[test]
    fn errors_and_activity_expire() {
        let (mut app, _rx) = test_app();
        app.handle_event(Event::Error {
            context: "envio".into(),
            message: "falhou".into(),
        });
        assert!(app.flash.is_some());
        app.handle_event(Event::Activity {
            chat: "x@s.whatsapp.net".into(),
            participant: "x@s.whatsapp.net".into(),
            activity: ChatActivity::Typing,
        });
        assert_eq!(app.activity.len(), 1);
        app.tick(Instant::now() + Duration::from_secs(30));
        assert!(app.flash.is_none());
        assert!(app.activity.is_empty());
    }
}
