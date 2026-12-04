//! Janela principal: recebe eventos do backend, escolhe a tela e mantém o
//! estado que atravessa telas (conversa aberta, avisos, notificações).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use egui::{CornerRadius, Frame, Id, Margin, RichText, Sense, Ui, vec2};
use emberzap_core::{
    ChatStore, Command, CommandSender, ConnectionState, Event, EventSink, Jid, MessageContent,
    Notification, NotifySink,
};

use crate::chat_list::ChatList;
use crate::conversation::ConversationView;
use crate::env::Env;
use crate::pairing::{self, PairingScreen};
use crate::theme::Theme;
use crate::toasts::Toasts;
use crate::{UiOptions, avatar, fonts, format, visuals};

/// Mensagens com horário anterior a este atraso, em relação à abertura,
/// vêm do histórico e não geram notificação.
const NOTIFY_GRACE_SECS: i64 = 10;

pub struct EmberZapApp {
    env: Env,
    events: Receiver<Event>,
    notify: Option<NotifySink>,
    title: String,
    shown_title: String,

    connection: ConnectionState,
    connection_since: Instant,

    chat_list: ChatList,
    conversation: ConversationView,
    open_chat: Option<Jid>,
    pairing: PairingScreen,
    toasts: Toasts,
    confirm_logout: bool,

    started_at: i64,
    last_notified: HashMap<Jid, String>,
    was_focused: bool,
}

impl EmberZapApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        options: UiOptions,
        store: Arc<dyn ChatStore>,
        make_backend: Box<dyn FnOnce(EventSink) -> anyhow::Result<CommandSender>>,
    ) -> anyhow::Result<Self> {
        let ctx = cc.egui_ctx.clone();
        fonts::install(&ctx);
        visuals::install(&ctx, options.dark);

        let (tx, events) = mpsc::channel();
        let repaint = ctx.clone();
        let sink: EventSink = Arc::new(move |event| {
            if tx.send(event).is_ok() {
                repaint.request_repaint();
            }
        });
        let commands = make_backend(sink)?;

        let env = Env {
            store,
            commands,
            theme: if options.dark {
                Theme::dark()
            } else {
                Theme::light()
            },
        };
        let mut chat_list = ChatList::new();
        chat_list.reload(&env);

        Ok(Self {
            env,
            events,
            notify: options.notify,
            shown_title: options.title.clone(),
            title: options.title,
            connection: ConnectionState::Starting,
            connection_since: Instant::now(),
            chat_list,
            conversation: ConversationView::new(),
            open_chat: None,
            pairing: PairingScreen::new(),
            toasts: Toasts::default(),
            confirm_logout: false,
            started_at: format::now_unix(),
            last_notified: HashMap::new(),
            was_focused: true,
        })
    }

    pub fn command_sender(&self) -> CommandSender {
        self.env.commands.clone()
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        let mut chats_changed = false;
        let mut contacts_changed = false;
        while let Ok(event) = self.events.try_recv() {
            match &event {
                Event::Connection(state) => {
                    if matches!(state, ConnectionState::LoggedOut) {
                        self.conversation.close();
                        self.open_chat = None;
                        self.chat_list.set_selected(None);
                        chats_changed = true;
                    }
                    if matches!(state, ConnectionState::Syncing | ConnectionState::Online) {
                        chats_changed |= self.chat_list.is_empty();
                    }
                    self.connection = state.clone();
                    self.connection_since = Instant::now();
                }
                Event::ChatsChanged => chats_changed = true,
                Event::ContactsChanged => contacts_changed = true,
                Event::MessagesChanged { chat } => self.maybe_notify(ctx, chat),
                Event::Activity {
                    chat,
                    participant,
                    activity,
                } => self.chat_list.on_activity(chat, participant, *activity),
                Event::Error { context, message } => {
                    log::warn!("{context}: {message}");
                    self.toasts.error(context, message);
                }
                Event::Presence { .. }
                | Event::MediaDownloaded { .. }
                | Event::MediaFailed { .. }
                | Event::Account { .. }
                | Event::IdentityChanged { .. }
                | Event::CallsChanged
                | Event::Call(_)
                | Event::StatusChanged
                | Event::ReactionReceived { .. } => {}
            }
            self.conversation.on_event(&self.env, &event);
        }

        let focused = ctx.input(|i| i.focused);
        let regained_focus = focused && !self.was_focused;
        self.was_focused = focused;

        if chats_changed {
            self.chat_list.reload(&self.env);
            self.update_window_title(ctx);
        }
        // A conversa aberta numa janela em foco está sendo lida: não deve
        // acumular não lidas.
        if (chats_changed || regained_focus)
            && focused
            && let Some(open) = &self.open_chat
            && self.chat_list.chat(open).is_some_and(|c| c.unread > 0)
        {
            self.env.send(Command::MarkRead { chat: open.clone() });
        }
        if contacts_changed {
            self.chat_list.invalidate_names();
        }
        if chats_changed || contacts_changed {
            avatar::invalidate(ctx);
        }
    }

    fn maybe_notify(&mut self, ctx: &egui::Context, chat: &str) {
        let Some(notify) = &self.notify else {
            return;
        };
        let latest = match self.env.store.list_messages(chat, None, 1) {
            Ok(mut messages) => messages.pop(),
            Err(err) => {
                log::warn!("falha ao ler mensagens de {chat}: {err:#}");
                return;
            }
        };
        let Some(message) = latest else {
            return;
        };
        if message.key.from_me || message.timestamp < self.started_at - NOTIFY_GRACE_SECS {
            return;
        }
        if matches!(
            message.content,
            MessageContent::System(_) | MessageContent::Revoked
        ) {
            return;
        }
        if self.last_notified.get(chat) == Some(&message.key.id) {
            return;
        }
        self.last_notified
            .insert(chat.to_owned(), message.key.id.clone());

        let focused = ctx.input(|i| i.focused);
        if focused && self.open_chat.as_deref() == Some(chat) {
            return;
        }
        let muted = self
            .chat_list
            .chat(chat)
            .and_then(|c| c.muted_until)
            .is_some_and(|until| until > format::now_unix());
        if muted {
            return;
        }

        let chat_name = self.env.store.display_name(chat);
        let preview = message.content.preview();
        let body = if message.sender != chat && !message.sender.is_empty() {
            let sender = message
                .sender_name
                .clone()
                .unwrap_or_else(|| self.env.store.display_name(&message.sender));
            format!("{sender}: {preview}")
        } else {
            preview
        };
        notify(Notification {
            chat: chat.to_owned(),
            title: chat_name,
            body,
        });
    }

    fn update_window_title(&mut self, ctx: &egui::Context) {
        let unread = self.chat_list.unread_chats();
        let title = if unread > 0 {
            format!("({unread}) {}", self.title)
        } else {
            self.title.clone()
        };
        if title != self.shown_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.shown_title = title;
        }
    }

    fn screen(&self) -> Screen {
        let has_chats = !self.chat_list.is_empty();
        match &self.connection {
            ConnectionState::Starting if has_chats => Screen::Main,
            ConnectionState::Starting
            | ConnectionState::WaitingForQr { .. }
            | ConnectionState::PairingCode { .. }
            | ConnectionState::LoggedOut => Screen::Pairing,
            ConnectionState::Connecting if !has_chats => Screen::Waiting("Conectando…", None),
            ConnectionState::Offline { reason } if !has_chats => {
                Screen::Waiting("Sem conexão", Some(reason.clone()))
            }
            _ => Screen::Main,
        }
    }

    fn main_screen(&mut self, ui: &mut Ui) {
        let theme = self.env.theme.clone();
        let mut clicked = None;
        egui::Panel::left("chat-list-panel")
            .resizable(true)
            .default_size(410.0)
            .size_range(300.0..=640.0)
            .frame(Frame::new().fill(theme.panel))
            .show(ui, |ui| {
                self.header(ui);
                clicked = self.chat_list.show(ui, &self.env, &self.connection);
            });

        if let Some(chat) = clicked {
            if self.open_chat.as_deref() != Some(chat.jid.as_str()) {
                self.conversation.open(&self.env, &chat);
                self.open_chat = Some(chat.jid.clone());
                self.chat_list.set_selected(Some(chat.jid.clone()));
            }
            self.env.send(Command::MarkRead {
                chat: chat.jid.clone(),
            });
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme.chat_background))
            .show(ui, |ui| self.conversation.show(ui, &self.env));
    }

    fn header(&mut self, ui: &mut Ui) {
        let theme = self.env.theme.clone();
        Frame::new()
            .fill(theme.panel)
            .inner_margin(Margin {
                left: 16,
                right: 10,
                top: 12,
                bottom: 4,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Conversas")
                            .font(fonts::semibold(22.0))
                            .color(theme.text),
                    );
                    ui.add_space(4.0);
                    connection_dot(ui, &theme, &self.connection);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Ícone sem fundo, como no WhatsApp; o realce só aparece no hover.
                        ui.visuals_mut().widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
                        let menu = ui.menu_button(
                            RichText::new("⋮").size(22.0).color(theme.text_muted),
                            |ui| {
                                ui.set_min_width(190.0);
                                let label = if theme.dark {
                                    "Tema claro"
                                } else {
                                    "Tema escuro"
                                };
                                if ui.button(label).clicked() {
                                    self.set_dark(ui.ctx(), !theme.dark);
                                    ui.close();
                                }
                                ui.separator();
                                if ui
                                    .button(RichText::new("Sair").color(theme.danger))
                                    .clicked()
                                {
                                    self.confirm_logout = true;
                                    ui.close();
                                }
                            },
                        );
                        menu.response.on_hover_text("Menu");
                    });
                });
            });
    }

    fn set_dark(&mut self, ctx: &egui::Context, dark: bool) {
        self.env.theme = if dark { Theme::dark() } else { Theme::light() };
        visuals::set_dark(ctx, dark);
        avatar::invalidate(ctx);
    }

    fn logout_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_logout {
            return;
        }
        let theme = self.env.theme.clone();
        let modal = egui::Modal::new(Id::unique("confirm-logout"))
            .frame(
                Frame::new()
                    .fill(theme.surface)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(24)),
            )
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(
                    RichText::new("Sair da conta?")
                        .font(fonts::semibold(19.0))
                        .color(theme.text),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Este computador será desconectado do WhatsApp. Para usar o EmberZap \
                         de novo será preciso escanear o QR code.",
                    )
                    .color(theme.text_muted),
                );
                ui.add_space(20.0);
                let mut decision = None;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let confirm = egui::Button::new(
                        RichText::new("Sair")
                            .color(theme.on_accent)
                            .font(fonts::semibold(14.5)),
                    )
                    .fill(theme.danger)
                    .corner_radius(CornerRadius::same(18))
                    .min_size(vec2(90.0, 34.0));
                    if ui.add(confirm).clicked() {
                        decision = Some(true);
                    }
                    let cancel = egui::Button::new(RichText::new("Cancelar").color(theme.accent))
                        .fill(theme.surface)
                        .stroke(egui::Stroke::new(1.0, theme.divider))
                        .corner_radius(CornerRadius::same(18))
                        .min_size(vec2(100.0, 34.0));
                    if ui.add(cancel).clicked() {
                        decision = Some(false);
                    }
                });
                decision
            });

        match modal.inner {
            Some(true) => {
                self.env.send(Command::Logout);
                self.conversation.close();
                self.open_chat = None;
                self.chat_list.set_selected(None);
                self.confirm_logout = false;
            }
            Some(false) => self.confirm_logout = false,
            None if modal.should_close() => self.confirm_logout = false,
            None => {}
        }
    }
}

enum Screen {
    Pairing,
    Waiting(&'static str, Option<String>),
    Main,
}

impl eframe::App for EmberZapApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_events(&ctx);

        match self.screen() {
            Screen::Pairing => {
                let state = self.connection.clone();
                self.pairing
                    .show(ui, &self.env, &state, self.connection_since);
            }
            Screen::Waiting(title, detail) => {
                pairing::status_screen(ui, &self.env.theme, title, detail.as_deref());
            }
            Screen::Main => self.main_screen(ui),
        }

        self.logout_dialog(&ctx);
        self.toasts.show(&ctx, &self.env.theme);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.env.theme.panel.to_normalized_gamma_f32()
    }
}

fn connection_dot(ui: &mut Ui, theme: &Theme, state: &ConnectionState) {
    let (color, text) = match state {
        ConnectionState::Online => (theme.accent, "Conectado".to_owned()),
        ConnectionState::Syncing => (
            egui::Color32::from_rgb(0xff, 0xb9, 0x2e),
            "Sincronizando".to_owned(),
        ),
        ConnectionState::Offline { reason } => (theme.danger, format!("Sem conexão: {reason}")),
        ConnectionState::LoggedOut => (theme.danger, "Desconectado".to_owned()),
        _ => (
            egui::Color32::from_rgb(0xff, 0xb9, 0x2e),
            "Conectando".to_owned(),
        ),
    };
    let (rect, response) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.5, color);
    response.on_hover_text(text);
}
