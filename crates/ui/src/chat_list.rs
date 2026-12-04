//! Coluna esquerda: busca, faixa de status e lista virtualizada de conversas.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, Sense, Shape,
    Stroke, Ui, pos2, vec2,
};
use emberzap_core::{Chat, ChatActivity, ChatKind, ConnectionState, Jid};

use crate::avatar;
use crate::env::Env;
use crate::fonts;
use crate::format;
use crate::theme::Theme;

const ROW_HEIGHT: f32 = 72.0;
const AVATAR: f32 = 49.0;
const PAD_X: f32 = 13.0;
/// "digitando…" some sozinho se o backend não mandar `Idle`.
const TYPING_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Clone, Copy)]
enum Row {
    Archived { count: usize, unread: usize },
    Chat(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Main,
    Archived,
}

struct Typing {
    activity: ChatActivity,
    participant: Jid,
    since: Instant,
}

pub struct ChatList {
    chats: Vec<Chat>,
    /// Nomes resolvidos sob demanda; limpos quando chats ou contatos mudam.
    names: HashMap<Jid, String>,
    rows: Vec<Row>,
    rows_dirty: bool,
    query: String,
    view: View,
    selected: Option<Jid>,
    typing: HashMap<Jid, Typing>,
    loaded: bool,
}

impl ChatList {
    pub fn new() -> Self {
        Self {
            chats: Vec::new(),
            names: HashMap::new(),
            rows: Vec::new(),
            rows_dirty: true,
            query: String::new(),
            view: View::Main,
            selected: None,
            typing: HashMap::new(),
            loaded: false,
        }
    }

    pub fn reload(&mut self, env: &Env) {
        match env.store.list_chats() {
            Ok(chats) => self.chats = chats,
            Err(err) => log::error!("falha ao ler conversas: {err:#}"),
        }
        self.names.clear();
        self.rows_dirty = true;
        self.loaded = true;
    }

    pub fn is_empty(&self) -> bool {
        self.chats.is_empty()
    }

    /// Conversas não arquivadas e não silenciadas com mensagens não lidas.
    pub fn unread_chats(&self) -> usize {
        let now = format::now_unix();
        self.chats
            .iter()
            .filter(|c| c.unread > 0 && !c.archived)
            .filter(|c| c.muted_until.is_none_or(|until| until <= now))
            .count()
    }

    pub fn chat(&self, jid: &str) -> Option<&Chat> {
        self.chats.iter().find(|c| c.jid == jid)
    }

    pub fn invalidate_names(&mut self) {
        self.names.clear();
        if !self.query.is_empty() {
            self.rows_dirty = true;
        }
    }

    pub fn set_selected(&mut self, jid: Option<Jid>) {
        self.selected = jid;
    }

    pub fn on_activity(&mut self, chat: &str, participant: &str, activity: ChatActivity) {
        if activity == ChatActivity::Idle {
            self.typing.remove(chat);
        } else {
            self.typing.insert(
                chat.to_owned(),
                Typing {
                    activity,
                    participant: participant.to_owned(),
                    since: Instant::now(),
                },
            );
        }
    }

    /// Devolve a conversa clicada.
    pub fn show(&mut self, ui: &mut Ui, env: &Env, connection: &ConnectionState) -> Option<Chat> {
        let theme = env.theme.clone();
        self.search_box(ui, &theme);
        status_banner(ui, &theme, connection);

        if self.view == View::Archived && self.query.is_empty() {
            self.archived_header(ui, &theme);
        }

        if self.rows_dirty {
            self.rebuild_rows(env);
        }
        self.typing
            .retain(|_, t| t.since.elapsed() < TYPING_TIMEOUT);
        if !self.typing.is_empty() {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }

        if self.rows.is_empty() {
            let text = if !self.query.is_empty() {
                "Nenhuma conversa encontrada"
            } else if !self.loaded {
                "Carregando conversas…"
            } else {
                "Nenhuma conversa ainda"
            };
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(text).color(theme.text_muted));
            });
            return None;
        }

        let mut clicked = None;
        let mut open_archived = false;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .id_salt((
                    "chat-list",
                    self.view == View::Archived,
                    self.query.is_empty(),
                ))
                .show_rows(ui, ROW_HEIGHT, self.rows.len(), |ui, range| {
                    for row in &self.rows[range] {
                        match *row {
                            Row::Archived { count, unread } => {
                                if archived_row(ui, &theme, count, unread).clicked() {
                                    open_archived = true;
                                }
                            }
                            Row::Chat(index) => {
                                let Some(chat) = self.chats.get(index) else {
                                    continue;
                                };
                                let name = cached_name(&mut self.names, env, &chat.jid);
                                let selected = self.selected.as_deref() == Some(chat.jid.as_str());
                                let typing = self
                                    .typing
                                    .get(&chat.jid)
                                    .map(|t| typing_text(&mut self.names, env, chat, t));
                                let response =
                                    chat_row(ui, env, &theme, chat, &name, typing, selected);
                                if response.clicked() {
                                    clicked = Some(chat.clone());
                                }
                            }
                        }
                    }
                });
        });

        if open_archived {
            self.view = View::Archived;
            self.rows_dirty = true;
        }
        clicked
    }

    fn rebuild_rows(&mut self, env: &Env) {
        self.rows.clear();
        self.rows_dirty = false;
        if !self.query.trim().is_empty() {
            let needle = format::fold(self.query.trim());
            let digits: String = needle.chars().filter(char::is_ascii_digit).collect();
            for (index, chat) in self.chats.iter().enumerate() {
                let name = cached_name(&mut self.names, env, &chat.jid);
                let by_name = format::fold(&name).contains(&needle);
                let by_number = digits.len() >= 3
                    && chat.kind == ChatKind::Direct
                    && emberzap_core::jid_user(&chat.jid).contains(&digits);
                if by_name || by_number {
                    self.rows.push(Row::Chat(index));
                }
            }
            return;
        }

        match self.view {
            View::Main => {
                let archived: Vec<&Chat> = self.chats.iter().filter(|c| c.archived).collect();
                if !archived.is_empty() {
                    self.rows.push(Row::Archived {
                        count: archived.len(),
                        unread: archived.iter().filter(|c| c.unread > 0).count(),
                    });
                }
                self.rows.extend(
                    self.chats
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| !c.archived)
                        .map(|(i, _)| Row::Chat(i)),
                );
            }
            View::Archived => {
                self.rows.extend(
                    self.chats
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| c.archived)
                        .map(|(i, _)| Row::Chat(i)),
                );
                if self.rows.is_empty() {
                    self.view = View::Main;
                    self.rebuild_rows(env);
                }
            }
        }
    }

    fn search_box(&mut self, ui: &mut Ui, theme: &Theme) {
        Frame::new()
            .inner_margin(Margin {
                left: 12,
                right: 12,
                top: 8,
                bottom: 8,
            })
            .show(ui, |ui| {
                Frame::new()
                    .fill(theme.surface)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (icon, _) =
                                ui.allocate_exact_size(vec2(18.0, 28.0), Sense::hover());
                            magnifier(ui.painter(), icon.center(), theme.text_muted);
                            ui.add_space(10.0);
                            // Botão de limpar primeiro, da direita para a esquerda, para o
                            // campo ocupar só o que sobra e não alargar o painel.
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if !self.query.is_empty()
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("✕").color(theme.text_muted),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text("Limpar busca")
                                            .clicked()
                                    {
                                        self.query.clear();
                                        self.rows_dirty = true;
                                    }
                                    let edit = egui::TextEdit::singleline(&mut self.query)
                                        .hint_text(
                                            RichText::new("Pesquisar conversa")
                                                .color(theme.text_muted),
                                        )
                                        .frame(Frame::NONE)
                                        .desired_width(ui.available_width())
                                        .margin(Margin::symmetric(0, 4))
                                        .id_salt("chat-search");
                                    let response = ui.add(edit);
                                    if response.changed() {
                                        self.rows_dirty = true;
                                    }
                                    if response.has_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Escape))
                                    {
                                        self.query.clear();
                                        self.rows_dirty = true;
                                    }
                                },
                            );
                        });
                    });
            });
    }

    fn archived_header(&mut self, ui: &mut Ui, theme: &Theme) {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            let back = ui
                .add(
                    egui::Button::new(RichText::new("←").size(20.0).color(theme.text)).frame(false),
                )
                .on_hover_text("Voltar");
            ui.label(
                RichText::new("Arquivadas")
                    .font(fonts::semibold(17.0))
                    .color(theme.text),
            );
            if back.clicked() {
                self.view = View::Main;
                self.rows_dirty = true;
            }
        });
        ui.add_space(4.0);
    }
}

fn cached_name(names: &mut HashMap<Jid, String>, env: &Env, jid: &str) -> String {
    if let Some(name) = names.get(jid) {
        return name.clone();
    }
    let name = env.store.display_name(jid);
    names.insert(jid.to_owned(), name.clone());
    name
}

fn typing_text(
    names: &mut HashMap<Jid, String>,
    env: &Env,
    chat: &Chat,
    typing: &Typing,
) -> String {
    let verb = match typing.activity {
        ChatActivity::Recording => "gravando áudio…",
        _ => "digitando…",
    };
    if chat.kind == ChatKind::Group && !typing.participant.is_empty() {
        let who = cached_name(names, env, &typing.participant);
        let first = who.split_whitespace().next().unwrap_or(&who).to_owned();
        format!("{first} está {verb}")
    } else {
        verb.to_owned()
    }
}

fn status_banner(ui: &mut Ui, theme: &Theme, connection: &ConnectionState) {
    let (text, color) = match connection {
        ConnectionState::Syncing => ("Sincronizando mensagens…".to_owned(), theme.accent),
        ConnectionState::Connecting | ConnectionState::Starting => {
            ("Conectando…".to_owned(), theme.text_muted)
        }
        ConnectionState::Offline { reason } => {
            let reason = reason.trim();
            let text = if reason.is_empty() {
                "Sem conexão. Tentando reconectar…".to_owned()
            } else {
                format!("Sem conexão: {reason}")
            };
            (text, theme.danger)
        }
        _ => return,
    };
    Frame::new()
        .fill(color.gamma_multiply(0.16))
        .inner_margin(Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if !matches!(connection, ConnectionState::Offline { .. }) {
                    ui.add(egui::Spinner::new().size(14.0).color(color));
                }
                ui.label(RichText::new(text).color(theme.text).size(13.5));
            });
        });
}

fn single_line(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let clean: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    let mut job = LayoutJob::single_section(clean, TextFormat::simple(font, color));
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    ui.painter().layout_job(job)
}

fn chat_row(
    ui: &mut Ui,
    env: &Env,
    theme: &Theme,
    chat: &Chat,
    name: &str,
    typing: Option<String>,
    selected: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect, 0.0, theme.surface_selected);
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, theme.surface_hover);
    }

    let avatar_rect = Rect::from_center_size(
        pos2(rect.left() + PAD_X + AVATAR / 2.0, rect.center().y),
        vec2(AVATAR, AVATAR),
    );
    avatar::paint(ui, env, &chat.jid, avatar_rect);

    let painter = ui.painter();
    let text_left = avatar_rect.right() + 15.0;
    let right = rect.right() - 15.0;
    painter.hline(
        text_left..=rect.right(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme.divider),
    );

    let unread = chat.unread > 0;
    let muted = chat
        .muted_until
        .is_some_and(|until| until > format::now_unix());

    // Linha de cima: hora à direita, nome no espaço que sobrar.
    let line1_y = rect.top() + 14.0;
    let time = format::chat_time(chat.last_ts);
    let time_color = if unread {
        theme.accent
    } else {
        theme.text_muted
    };
    let time_galley = single_line(ui, &time, FontId::proportional(12.5), time_color, 120.0);
    let time_pos = pos2(right - time_galley.size().x, line1_y + 3.0);
    let name_width = time_pos.x - text_left - 8.0;
    let name_galley = single_line(ui, name, FontId::proportional(16.5), theme.text, name_width);
    painter.galley(pos2(text_left, line1_y), name_galley, theme.text);
    painter.galley(time_pos, time_galley, time_color);

    // Linha de baixo: selos à direita, prévia no resto.
    let line2_center = rect.top() + 50.0;
    let mut cursor = right;
    if unread {
        let label = if chat.unread > 999 {
            "999+".to_owned()
        } else {
            chat.unread.to_string()
        };
        let galley = single_line(ui, &label, fonts::semibold(12.0), theme.on_accent, 60.0);
        let badge_w = (galley.size().x + 12.0).max(20.0);
        let badge = Rect::from_min_size(
            pos2(cursor - badge_w, line2_center - 10.0),
            vec2(badge_w, 20.0),
        );
        let color = if muted {
            theme.text_muted
        } else {
            theme.accent
        };
        painter.rect_filled(badge, CornerRadius::same(10), color);
        painter.galley(
            badge.center() - galley.size() / 2.0,
            galley,
            theme.on_accent,
        );
        cursor = badge.left() - 6.0;
    }
    if chat.pinned {
        pin_icon(painter, pos2(cursor - 8.0, line2_center), theme.text_muted);
        cursor -= 22.0;
    }
    if muted {
        muted_icon(painter, pos2(cursor - 9.0, line2_center), theme.text_muted);
        cursor -= 24.0;
    }

    let preview_width = cursor - text_left - 4.0;
    let (preview, color) = match typing {
        Some(text) => (text, theme.accent),
        None => (
            chat.last_preview.clone().unwrap_or_default(),
            theme.text_muted,
        ),
    };
    let preview_galley = single_line(
        ui,
        &preview,
        FontId::proportional(14.0),
        color,
        preview_width,
    );
    let preview_pos = pos2(text_left, line2_center - preview_galley.size().y / 2.0);
    painter.galley(preview_pos, preview_galley, color);

    response
}

fn archived_row(ui: &mut Ui, theme: &Theme, count: usize, unread: usize) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 52.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, theme.surface_hover);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    let icon_center = pos2(rect.left() + PAD_X + AVATAR / 2.0, rect.center().y);
    archive_icon(painter, icon_center, theme.accent);
    painter.text(
        pos2(icon_center.x + AVATAR / 2.0 + 15.0, rect.center().y),
        Align2::LEFT_CENTER,
        "Arquivadas",
        FontId::proportional(16.0),
        theme.text,
    );
    let detail = if unread > 0 {
        unread.to_string()
    } else {
        count.to_string()
    };
    painter.text(
        pos2(rect.right() - 15.0, rect.center().y),
        Align2::RIGHT_CENTER,
        detail,
        FontId::proportional(12.5),
        if unread > 0 {
            theme.accent
        } else {
            theme.text_muted
        },
    );
    response
}

// Ícones vetoriais simples: os do Segoe UI Emoji são coloridos e destoariam
// do visual monocromático da lista.

fn magnifier(painter: &egui::Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let lens = center + vec2(-1.5, -1.5);
    painter.circle_stroke(lens, 5.5, stroke);
    painter.line_segment([lens + vec2(4.0, 4.0), lens + vec2(8.0, 8.0)], stroke);
}

fn pin_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let head = center + vec2(2.0, -2.5);
    painter.add(Shape::convex_polygon(
        vec![
            head + vec2(-1.0, -5.0),
            head + vec2(5.0, 1.0),
            head + vec2(1.5, 2.5),
            head + vec2(-2.5, -1.5),
        ],
        color,
        Stroke::NONE,
    ));
    painter.line_segment([head + vec2(-4.5, -1.0), head + vec2(2.0, 5.5)], stroke);
    painter.line_segment([head + vec2(-0.5, 2.5), head + vec2(-6.5, 8.5)], stroke);
}

fn muted_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let base = center + vec2(-6.0, 0.0);
    painter.add(Shape::convex_polygon(
        vec![
            base + vec2(0.0, -2.5),
            base + vec2(3.0, -2.5),
            base + vec2(7.0, -6.0),
            base + vec2(7.0, 6.0),
            base + vec2(3.0, 2.5),
            base + vec2(0.0, 2.5),
        ],
        color,
        Stroke::NONE,
    ));
    let stroke = Stroke::new(1.5, color);
    painter.line_segment([base + vec2(-1.0, -7.0), base + vec2(12.0, 7.0)], stroke);
}

fn archive_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let lid = Rect::from_center_size(center + vec2(0.0, -5.0), vec2(18.0, 4.5));
    painter.rect_stroke(lid, CornerRadius::same(1), stroke, egui::StrokeKind::Middle);
    let body = Rect::from_min_max(lid.left_bottom() + vec2(1.5, 0.0), center + vec2(7.5, 8.0));
    painter.rect_stroke(
        body,
        CornerRadius::same(1),
        stroke,
        egui::StrokeKind::Middle,
    );
    painter.line_segment([center + vec2(-3.0, 0.5), center + vec2(3.0, 0.5)], stroke);
}
