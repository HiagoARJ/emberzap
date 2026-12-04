//! Compositor: campo de texto, resposta/edição, anexos e "digitando…".

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use egui::text::LayoutJob;
use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Id, Key, KeyboardShortcut, Layout, Margin, Modal,
    Modifiers, RichText, ScrollArea, Sense, TextEdit, Ui, Vec2, vec2,
};
use emberzap_core::{Command, CommandSender, Jid, MediaKind, MessageKey};

use super::bubble::sender_color;
use super::icons;
use super::labels;
use super::media::{self, Source, Texture, TextureCache};
use crate::env::Env;
use crate::theme::Theme;

/// Parado por esse tempo, o "digitando…" é desligado.
const TYPING_IDLE: Duration = Duration::from_secs(5);
/// O WhatsApp expira o "digitando…" sozinho; reenviamos enquanto a pessoa
/// continua escrevendo.
const TYPING_REFRESH: Duration = Duration::from_secs(10);
const MAX_LINES: f32 = 6.0;
const FIELD_FONT: f32 = 15.0;

#[derive(Clone, Debug)]
pub struct ReplyTo {
    pub key: MessageKey,
    pub sender: Jid,
    pub name: String,
    pub own: bool,
    pub preview: String,
}

#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub text: String,
    pub reply: Option<ReplyTo>,
}

#[derive(Clone, Debug)]
enum Mode {
    Normal,
    Reply(ReplyTo),
    Edit {
        key: MessageKey,
        original: String,
        /// Rascunho que estava no campo antes de começar a editar.
        stashed: String,
    },
}

#[derive(Clone, Debug)]
struct Attachment {
    path: PathBuf,
    name: String,
    size: Option<u64>,
    kind: MediaKind,
}

pub struct Composer {
    text: String,
    mode: Mode,
    typing_since: Option<Instant>,
    last_input: Instant,
    focus_requested: bool,
    attachments: Vec<Attachment>,
    caption: String,
    as_document: bool,
    picker: Option<Receiver<Vec<PathBuf>>>,
}

impl Default for Composer {
    fn default() -> Self {
        Self::new()
    }
}

impl Composer {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            mode: Mode::Normal,
            typing_since: None,
            last_input: Instant::now(),
            focus_requested: false,
            attachments: Vec::new(),
            caption: String::new(),
            as_document: false,
            picker: None,
        }
    }

    pub fn request_focus(&mut self) {
        self.focus_requested = true;
    }

    /// Esvazia o compositor e devolve o que deve ficar guardado para o chat.
    pub fn take_draft(&mut self) -> Draft {
        let mode = std::mem::replace(&mut self.mode, Mode::Normal);
        let (text, reply) = match mode {
            Mode::Normal => (std::mem::take(&mut self.text), None),
            Mode::Reply(reply) => (std::mem::take(&mut self.text), Some(reply)),
            Mode::Edit { stashed, .. } => {
                self.text.clear();
                (stashed, None)
            }
        };
        self.attachments.clear();
        self.caption.clear();
        Draft { text, reply }
    }

    pub fn restore(&mut self, draft: Draft) {
        self.text = draft.text;
        self.mode = draft.reply.map_or(Mode::Normal, Mode::Reply);
    }

    pub fn start_reply(&mut self, reply: ReplyTo) {
        if let Mode::Edit { stashed, .. } = std::mem::replace(&mut self.mode, Mode::Normal) {
            self.text = stashed;
        }
        self.mode = Mode::Reply(reply);
        self.focus_requested = true;
    }

    pub fn start_edit(&mut self, key: MessageKey, text: String) {
        let stashed = match std::mem::replace(&mut self.mode, Mode::Normal) {
            Mode::Edit { stashed, .. } => stashed,
            _ => std::mem::take(&mut self.text),
        };
        self.text = text.clone();
        self.mode = Mode::Edit {
            key,
            original: text,
            stashed,
        };
        self.focus_requested = true;
    }

    pub fn attach(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            if !path.is_file() || self.attachments.iter().any(|a| a.path == path) {
                continue;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            let size = std::fs::metadata(&path).ok().map(|m| m.len());
            let kind = media::kind_for_path(&path);
            self.attachments.push(Attachment {
                path,
                name,
                size,
                kind,
            });
        }
    }

    /// Desliga o "digitando…" se estiver ligado.
    pub fn stop_typing(&mut self, commands: &CommandSender, chat: &str) {
        if self.typing_since.take().is_some() {
            commands.send(Command::SetTyping {
                chat: chat.to_owned(),
                typing: false,
            });
        }
    }

    fn on_user_input(&mut self, env: &Env, chat: &str) {
        self.last_input = Instant::now();
        if matches!(self.mode, Mode::Edit { .. }) {
            return;
        }
        if self.text.trim().is_empty() {
            self.stop_typing(&env.commands, chat);
            return;
        }
        let stale = self
            .typing_since
            .is_none_or(|since| since.elapsed() >= TYPING_REFRESH);
        if stale {
            env.send(Command::SetTyping {
                chat: chat.to_owned(),
                typing: true,
            });
            self.typing_since = Some(Instant::now());
        }
    }

    /// Desenha a barra inferior. Retorna `true` quando algo foi enviado.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        env: &Env,
        chat: &str,
        chat_title: &str,
        textures: &mut TextureCache,
    ) -> bool {
        let theme = &env.theme;
        let mut sent = false;

        if self.typing_since.is_some() {
            if self.last_input.elapsed() >= TYPING_IDLE {
                self.stop_typing(&env.commands, chat);
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        }
        self.poll_picker(ui.ctx());

        match self.mode.clone() {
            Mode::Reply(reply) => {
                if self.context_bar(
                    ui,
                    theme,
                    &reply.name,
                    &reply.preview,
                    reply_color(&reply, theme),
                ) {
                    self.mode = Mode::Normal;
                }
            }
            Mode::Edit { original, .. } => {
                if self.context_bar(ui, theme, "Editando mensagem", &original, theme.accent) {
                    self.cancel_edit();
                }
            }
            Mode::Normal => {}
        }

        let field_id = Id::unique(("emberzap-composer", chat));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let attach = icons::icon_button(
                ui,
                40.0,
                theme.surface_hover,
                self.picker.is_none(),
                |p, r| icons::plus(p, r, theme.text_muted),
            )
            .on_hover_text("Anexar");
            if attach.clicked() {
                self.open_picker(ui.ctx());
            }

            let send_w = 40.0;
            let field_w = (ui.available_width() - send_w - 6.0).max(80.0);
            let has_focus = ui.ctx().memory(|m| m.has_focus(field_id));
            let enter = has_focus && take_plain_enter(ui);

            let row_h = ui.fonts_mut(|f| f.row_height(&FontId::proportional(FIELD_FONT)));
            // O painel só cresce no quadro seguinte; sem uma altura mínima explícita
            // a ScrollArea ficaria presa à altura de uma linha.
            let rows = ui
                .fonts_mut(|f| {
                    f.layout(
                        self.text.clone(),
                        FontId::proportional(FIELD_FONT),
                        theme.text,
                        field_w - 20.0,
                    )
                })
                .rows
                .len()
                .max(1);
            let wanted = (rows as f32).min(MAX_LINES) * row_h + 12.0;
            let mut changed = false;
            Frame::new()
                .fill(theme.surface_hover)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.set_width(field_w - 20.0);
                    ScrollArea::vertical()
                        .id_salt(("composer-scroll", chat))
                        .max_height(wanted)
                        .min_scrolled_height(wanted)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let edit = TextEdit::multiline(&mut self.text)
                                .id(field_id)
                                .font(FontId::proportional(FIELD_FONT))
                                .text_color(theme.text)
                                .hint_text(
                                    RichText::new("Digite uma mensagem").color(theme.text_muted),
                                )
                                .desired_rows(1)
                                .desired_width(f32::INFINITY)
                                .frame(Frame::NONE)
                                .margin(Margin::symmetric(0, 6))
                                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter));
                            let output = edit.show(ui);
                            changed = output.response.response.changed();
                        });
                });
            if self.focus_requested {
                ui.ctx().memory_mut(|m| m.request_focus(field_id));
                self.focus_requested = false;
            }
            if changed {
                self.on_user_input(env, chat);
            }

            let can_send = !self.text.trim().is_empty();
            let send = icons::icon_button(ui, send_w, theme.surface_hover, can_send, |p, r| {
                if can_send {
                    p.circle_filled(r.center(), r.width() / 2.0, theme.accent);
                    icons::send(p, r, theme.on_accent);
                } else {
                    icons::send(p, r, theme.text_muted);
                }
            })
            .on_hover_text("Enviar");
            if (enter || send.clicked()) && can_send {
                sent = self.submit(env, chat);
                ui.ctx().memory_mut(|m| m.request_focus(field_id));
            }
        });

        if !self.attachments.is_empty()
            && self.attachment_modal(ui, env, chat, chat_title, textures)
        {
            sent = true;
        }
        sent
    }

    fn submit(&mut self, env: &Env, chat: &str) -> bool {
        let text = self.text.trim().to_owned();
        if text.is_empty() {
            return false;
        }
        match std::mem::replace(&mut self.mode, Mode::Normal) {
            Mode::Edit {
                key,
                original,
                stashed,
            } => {
                if text != original {
                    env.send(Command::Edit { key, text });
                }
                self.text = stashed;
                false
            }
            mode => {
                let quoted = match mode {
                    Mode::Reply(reply) => Some(reply.key),
                    _ => None,
                };
                self.stop_typing(&env.commands, chat);
                env.send(Command::SendText {
                    chat: chat.to_owned(),
                    text,
                    quoted,
                });
                self.text.clear();
                true
            }
        }
    }

    fn cancel_edit(&mut self) {
        if let Mode::Edit { stashed, .. } = std::mem::replace(&mut self.mode, Mode::Normal) {
            self.text = stashed;
        }
    }

    /// Faixa "respondendo a…"/"editando…". Retorna `true` se cancelou.
    fn context_bar(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        title: &str,
        preview: &str,
        color: Color32,
    ) -> bool {
        let mut cancel = false;
        ui.horizontal(|ui| {
            let close_w = 36.0;
            let w = ui.available_width() - close_w - 8.0;
            let (rect, _) = ui.allocate_exact_size(vec2(w, 52.0), Sense::hover());
            let shade = if theme.dark {
                Color32::from_black_alpha(60)
            } else {
                Color32::from_black_alpha(14)
            };
            ui.painter().rect_filled(rect, CornerRadius::same(7), shade);
            ui.painter().rect_filled(
                egui::Rect::from_min_size(rect.min, vec2(4.0, rect.height())),
                CornerRadius {
                    nw: 7,
                    sw: 7,
                    ne: 0,
                    se: 0,
                },
                color,
            );
            let inner_w = rect.width() - 24.0;
            let mut title_job =
                LayoutJob::simple_singleline(title.to_owned(), FontId::proportional(13.5), color);
            title_job.wrap = egui::text::TextWrapping::truncate_at_width(inner_w);
            let mut preview_job = LayoutJob::simple_singleline(
                preview.replace('\n', " "),
                FontId::proportional(13.0),
                theme.text_muted,
            );
            preview_job.wrap = egui::text::TextWrapping::truncate_at_width(inner_w);
            let title = ui.fonts_mut(|f| f.layout_job(title_job));
            let preview = ui.fonts_mut(|f| f.layout_job(preview_job));
            ui.painter()
                .galley(rect.min + vec2(14.0, 8.0), title, color);
            ui.painter()
                .galley(rect.min + vec2(14.0, 28.0), preview, theme.text_muted);
            let close = icons::icon_button(ui, close_w, theme.surface_hover, true, |p, r| {
                icons::close(p, r, theme.text_muted)
            })
            .on_hover_text("Cancelar");
            cancel = close.clicked();
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) && !egui::Popup::is_any_open(ui.ctx()) {
            cancel = true;
        }
        ui.add_space(4.0);
        cancel
    }

    fn open_picker(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        // O diálogo nativo é bloqueante; numa thread própria a janela continua
        // sendo redesenhada enquanto ele está aberto.
        let spawned = std::thread::Builder::new()
            .name("emberzap-file-dialog".into())
            .spawn(move || {
                let files = rfd::FileDialog::new()
                    .set_title("Anexar arquivos")
                    .pick_files()
                    .unwrap_or_default();
                let _ = tx.send(files);
                ctx.request_repaint();
            });
        match spawned {
            Ok(_) => self.picker = Some(rx),
            Err(err) => log::warn!("não foi possível abrir o seletor de arquivos: {err}"),
        }
    }

    fn poll_picker(&mut self, _ctx: &egui::Context) {
        let Some(rx) = &self.picker else { return };
        match rx.try_recv() {
            Ok(files) => {
                self.picker = None;
                self.attach(files);
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => self.picker = None,
        }
    }

    /// Pré-visualização dos anexos com legenda. Retorna `true` se enviou.
    fn attachment_modal(
        &mut self,
        ui: &mut Ui,
        env: &Env,
        chat: &str,
        chat_title: &str,
        textures: &mut TextureCache,
    ) -> bool {
        let theme = &env.theme;
        let ctx = ui.ctx().clone();
        let mut send = false;
        let mut cancel = false;
        let mut remove: Option<usize> = None;
        let caption_id = Id::unique(("emberzap-caption", chat));

        let response = Modal::new(Id::unique("emberzap-attachments"))
            .frame(
                Frame::popup(ui.style())
                    .fill(theme.surface)
                    .inner_margin(Margin::same(16))
                    .corner_radius(CornerRadius::same(10)),
            )
            .show(&ctx, |ui| {
                ui.set_width(420.0_f32.min(ctx.content_rect().width() - 64.0));
                ui.label(
                    RichText::new(format!("Enviar para {chat_title}"))
                        .size(16.0)
                        .color(theme.text),
                );
                ui.add_space(8.0);
                ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 260.0).max(160.0))
                    .show(ui, |ui| {
                        for (i, attachment) in self.attachments.iter().enumerate() {
                            if attachment_row(ui, theme, attachment, textures) {
                                remove = Some(i);
                            }
                            ui.add_space(6.0);
                        }
                    });
                ui.add_space(6.0);
                let visual = self
                    .attachments
                    .iter()
                    .any(|a| matches!(a.kind, MediaKind::Image | MediaKind::Video));
                if visual {
                    ui.checkbox(
                        &mut self.as_document,
                        "Enviar como documento (sem compressão)",
                    );
                }
                let caption = TextEdit::singleline(&mut self.caption)
                    .id(caption_id)
                    .hint_text("Adicione uma legenda…")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(8, 6))
                    .show(ui);
                if caption.response.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                {
                    send = true;
                }
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = if self.attachments.len() > 1 {
                        format!("Enviar {}", self.attachments.len())
                    } else {
                        "Enviar".to_owned()
                    };
                    let button = egui::Button::new(RichText::new(label).color(theme.on_accent))
                        .fill(theme.accent)
                        .min_size(vec2(96.0, 32.0));
                    if ui.add(button).clicked() {
                        send = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        if response.should_close() {
            cancel = true;
        }
        if !ctx.memory(|m| m.focused().is_some()) {
            ctx.memory_mut(|m| m.request_focus(caption_id));
        }
        if let Some(i) = remove {
            self.attachments.remove(i);
        }

        if send && !self.attachments.is_empty() {
            let caption = self.caption.trim().to_owned();
            for (i, attachment) in self.attachments.drain(..).enumerate() {
                let kind = if self.as_document {
                    MediaKind::Document
                } else {
                    attachment.kind
                };
                env.send(Command::SendMedia {
                    chat: chat.to_owned(),
                    path: attachment.path,
                    kind,
                    caption: (i == 0 && !caption.is_empty()).then(|| caption.clone()),
                });
            }
            self.caption.clear();
            self.as_document = false;
            self.stop_typing(&env.commands, chat);
            return true;
        }
        if cancel {
            self.attachments.clear();
            self.caption.clear();
            self.as_document = false;
        }
        false
    }
}

/// Uma linha da pré-visualização. Retorna `true` se pediu para remover.
fn attachment_row(
    ui: &mut Ui,
    theme: &Theme,
    attachment: &Attachment,
    textures: &mut TextureCache,
) -> bool {
    let mut remove = false;
    let ctx = ui.ctx().clone();
    if attachment.kind == MediaKind::Image && media::can_preview(&attachment.path) {
        let key = format!("file:{}", attachment.path.display());
        let path = attachment.path.clone();
        if let Texture::Ready(tex) = textures.get(&ctx, &key, 1280, || Some(Source::File(path))) {
            let size = tex.size_vec2();
            let max = vec2(ui.available_width(), 240.0);
            let scale = (max.x / size.x).min(max.y / size.y).min(1.0);
            let shown = size * scale;
            ui.vertical_centered(|ui| {
                ui.add(
                    egui::Image::from_texture((tex.id(), shown))
                        .corner_radius(CornerRadius::same(6)),
                );
            });
        }
    }
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        let ext = attachment
            .path
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_default();
        icons::document(ui.painter(), rect, theme.accent, &ext, theme.on_accent);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add(egui::Label::new(RichText::new(&attachment.name).color(theme.text)).truncate());
            let kind = match attachment.kind {
                MediaKind::Image => "Foto",
                MediaKind::Video => "Vídeo",
                MediaKind::Audio => "Áudio",
                _ => "Documento",
            };
            let size = attachment.size.map(labels::file_size).unwrap_or_default();
            ui.label(
                RichText::new(format!("{kind}  {size}"))
                    .size(12.0)
                    .color(theme.text_muted),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let close = icons::icon_button(ui, 30.0, theme.surface_hover, true, |p, r| {
                icons::close(p, r, theme.text_muted)
            })
            .on_hover_text("Remover");
            remove = close.clicked();
        });
    });
    remove
}

fn reply_color(reply: &ReplyTo, theme: &Theme) -> Color32 {
    if reply.own {
        theme.accent
    } else {
        sender_color(&reply.sender, theme.dark)
    }
}

/// Consome Enter sem Shift; com Shift o `TextEdit` quebra a linha.
fn take_plain_enter(ui: &Ui) -> bool {
    ui.input_mut(|input| {
        let before = input.events.len();
        input.events.retain(|event| {
            !matches!(
                event,
                egui::Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.shift
            )
        });
        before != input.events.len()
    })
}
