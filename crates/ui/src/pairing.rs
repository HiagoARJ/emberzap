//! Tela de pareamento: QR code ou código por número de telefone.

use std::time::{Duration, Instant};

use egui::{
    Align, Color32, ColorImage, CornerRadius, Frame, Layout, Margin, Rect, RichText, Stroke,
    TextureHandle, TextureOptions, Ui, UiBuilder, vec2,
};
use ferrozap_core::{Command, ConnectionState};

use crate::env::Env;
use crate::fonts;
use crate::theme::Theme;

const QR_SIDE: f32 = 264.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Qr,
    Phone,
}

pub struct PairingScreen {
    mode: Mode,
    phone: String,
    /// Número para o qual já pedimos código e ainda não chegou resposta.
    awaiting_code: bool,
    qr: Option<(String, TextureHandle)>,
}

impl PairingScreen {
    pub fn new() -> Self {
        Self {
            mode: Mode::Qr,
            phone: String::new(),
            awaiting_code: false,
            qr: None,
        }
    }

    /// `since` é quando o estado atual chegou, para a contagem regressiva.
    pub fn show(&mut self, ui: &mut Ui, env: &Env, state: &ConnectionState, since: Instant) {
        if matches!(state, ConnectionState::PairingCode { .. }) {
            self.mode = Mode::Phone;
            self.awaiting_code = false;
        }
        let theme = env.theme.clone();

        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme.chat_background))
            .show(ui, |ui| {
                let available = ui.max_rect();
                let size = vec2(
                    (available.width() - 48.0).clamp(320.0, 880.0),
                    (available.height() - 48.0).clamp(300.0, 470.0),
                );
                let card = Rect::from_center_size(available.center(), size);
                ui.scope_builder(UiBuilder::new().max_rect(card), |ui| {
                    Frame::new()
                        .fill(theme.panel)
                        .corner_radius(CornerRadius::same(12))
                        .stroke(Stroke::new(1.0, theme.divider))
                        .inner_margin(Margin::same(40))
                        .show(ui, |ui| {
                            ui.set_min_size(card.size() - vec2(80.0, 80.0));
                            self.card(ui, env, &theme, state, since);
                        });
                });
            });
    }

    fn card(
        &mut self,
        ui: &mut Ui,
        env: &Env,
        theme: &Theme,
        state: &ConnectionState,
        since: Instant,
    ) {
        let full = ui.available_width();
        let qr_column = QR_SIDE + 24.0;
        let text_width = (full - qr_column - 40.0).max(260.0);

        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(text_width);
                match state {
                    ConnectionState::Starting => {
                        heading(ui, theme, "Iniciando o ferrozap…");
                        muted(ui, theme, "Preparando a conexão com o WhatsApp.");
                    }
                    ConnectionState::LoggedOut => {
                        heading(ui, theme, "Você saiu da conta");
                        muted(
                            ui,
                            theme,
                            "A sessão foi encerrada. Conecte o ferrozap novamente pelo celular.",
                        );
                        ui.add_space(12.0);
                        self.instructions(ui, theme);
                    }
                    _ => match self.mode {
                        Mode::Qr => {
                            heading(ui, theme, "Use o WhatsApp no computador");
                            self.instructions(ui, theme);
                        }
                        Mode::Phone => self.phone_form(ui, env, theme, state),
                    },
                }
            });

            ui.add_space(40.0);
            ui.vertical(|ui| {
                ui.set_width(qr_column);
                ui.add_space(4.0);
                match (self.mode, state) {
                    (
                        Mode::Qr,
                        ConnectionState::WaitingForQr {
                            code,
                            expires_in_secs,
                        },
                    ) => {
                        self.qr_code(ui, theme, code);
                        ui.add_space(8.0);
                        countdown(ui, theme, since, *expires_in_secs, "O QR code");
                    }
                    (
                        _,
                        ConnectionState::PairingCode {
                            code,
                            expires_in_secs,
                        },
                    ) => {
                        pairing_code(ui, theme, code);
                        ui.add_space(8.0);
                        countdown(ui, theme, since, *expires_in_secs, "O código");
                    }
                    _ => waiting_box(ui, theme),
                }
            });
        });

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let can_switch = !matches!(state, ConnectionState::Starting);
            if can_switch {
                let label = match self.mode {
                    Mode::Qr => "Conectar com número de telefone",
                    Mode::Phone => "Conectar com QR code",
                };
                let link = ui.add(
                    egui::Label::new(RichText::new(label).color(theme.accent).size(15.0))
                        .sense(egui::Sense::click()),
                );
                if link.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if link.clicked() {
                    self.mode = match self.mode {
                        Mode::Qr => Mode::Phone,
                        Mode::Phone => Mode::Qr,
                    };
                    self.awaiting_code = false;
                }
            }
            ui.add_space(4.0);
            ui.separator();
        });
    }

    fn instructions(&self, ui: &mut Ui, theme: &Theme) {
        ui.add_space(8.0);
        let steps: [&str; 4] = [
            "Abra o WhatsApp no seu celular.",
            "Toque em Mais opções ⋮ ou em Configurações e selecione Dispositivos conectados.",
            "Toque em Conectar dispositivo.",
            "Aponte o celular para esta tela para escanear o QR code.",
        ];
        for (index, step) in steps.iter().enumerate() {
            step_row(ui, theme, index + 1, step);
        }
        ui.add_space(10.0);
        muted(
            ui,
            theme,
            "Abra o WhatsApp no celular › Dispositivos conectados › Conectar dispositivo",
        );
    }

    fn phone_form(&mut self, ui: &mut Ui, env: &Env, theme: &Theme, state: &ConnectionState) {
        if matches!(state, ConnectionState::PairingCode { .. }) {
            heading(ui, theme, "Digite o código no celular");
            ui.add_space(8.0);
            let steps: [&str; 4] = [
                "Abra o WhatsApp no seu celular.",
                "Toque em Mais opções ⋮ ou em Configurações e selecione Dispositivos conectados.",
                "Toque em Conectar dispositivo e depois em Conectar com número de telefone.",
                "Digite o código mostrado ao lado.",
            ];
            for (index, step) in steps.iter().enumerate() {
                step_row(ui, theme, index + 1, step);
            }
            return;
        }

        heading(ui, theme, "Conectar com número de telefone");
        muted(
            ui,
            theme,
            "Digite o número da conta do WhatsApp com o código do país (ex.: 55 11 91234-5678).",
        );
        ui.add_space(14.0);

        let edit = egui::TextEdit::singleline(&mut self.phone)
            .hint_text("+55 11 91234-5678")
            .desired_width(280.0)
            .margin(Margin::symmetric(12, 9))
            .font(egui::FontId::proportional(17.0));
        let response = ui.add(edit);
        let digits: String = self.phone.chars().filter(char::is_ascii_digit).collect();
        let valid = (10..=15).contains(&digits.len());

        ui.add_space(12.0);
        let button = egui::Button::new(
            RichText::new(if self.awaiting_code {
                "Gerando código…"
            } else {
                "Avançar"
            })
            .color(theme.on_accent)
            .font(fonts::semibold(15.0)),
        )
        .fill(theme.accent)
        .corner_radius(CornerRadius::same(18))
        .min_size(vec2(140.0, 36.0));
        let submit_key = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let clicked = ui
            .add_enabled(valid && !self.awaiting_code, button)
            .clicked();
        if (clicked || submit_key) && valid && !self.awaiting_code {
            env.send(Command::RequestPairingCode {
                phone: digits.clone(),
            });
            self.awaiting_code = true;
        }
        if !valid && !digits.is_empty() {
            ui.add_space(6.0);
            ui.label(
                RichText::new("O número precisa ter de 10 a 15 dígitos, com o código do país.")
                    .color(theme.danger)
                    .size(13.0),
            );
        }
    }

    fn qr_code(&mut self, ui: &mut Ui, theme: &Theme, code: &str) {
        let stale = self.qr.as_ref().is_none_or(|(current, _)| current != code);
        if stale {
            self.qr = render_qr(ui.ctx(), code).map(|texture| (code.to_owned(), texture));
        }
        match &self.qr {
            Some((_, texture)) => {
                Frame::new()
                    .fill(Color32::WHITE)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.add(egui::Image::new((texture.id(), vec2(QR_SIDE, QR_SIDE))));
                    });
            }
            None => {
                ui.label(RichText::new("Não foi possível gerar o QR code.").color(theme.danger));
            }
        }
    }
}

fn render_qr(ctx: &egui::Context, code: &str) -> Option<TextureHandle> {
    let qr = match qrcode::QrCode::new(code.as_bytes()) {
        Ok(qr) => qr,
        Err(err) => {
            log::warn!("QR code inválido: {err}");
            return None;
        }
    };
    let width = qr.width();
    let quiet = 2;
    let side = width + quiet * 2;
    let dark = Color32::from_rgb(0x11, 0x1b, 0x21);
    let mut pixels = vec![Color32::WHITE; side * side];
    for (index, module) in qr.to_colors().into_iter().enumerate() {
        if module == qrcode::Color::Dark {
            let (x, y) = (index % width + quiet, index / width + quiet);
            pixels[y * side + x] = dark;
        }
    }
    let image = ColorImage::new([side, side], pixels);
    Some(ctx.load_texture("pairing-qr", image, TextureOptions::NEAREST))
}

fn pairing_code(ui: &mut Ui, theme: &Theme, code: &str) {
    let clean: String = code.chars().filter(|c| c.is_alphanumeric()).collect();
    let (first, second) = clean.split_at(clean.len().min(4));
    Frame::new()
        .fill(theme.surface)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(18, 22))
        .show(ui, |ui| {
            ui.set_width(QR_SIDE);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(format!("{first}-{second}"))
                        .font(egui::FontId::monospace(34.0))
                        .color(theme.text),
                );
                ui.add_space(6.0);
                if ui
                    .small_button(RichText::new("Copiar código").color(theme.accent))
                    .clicked()
                {
                    ui.ctx().copy_text(clean.clone());
                }
            });
        });
}

fn waiting_box(ui: &mut Ui, theme: &Theme) {
    Frame::new()
        .fill(theme.surface)
        .corner_radius(CornerRadius::same(8))
        .show(ui, |ui| {
            ui.set_min_size(vec2(QR_SIDE + 24.0, QR_SIDE + 24.0));
            ui.centered_and_justified(|ui| {
                ui.add(egui::Spinner::new().size(36.0).color(theme.accent));
            });
        });
}

fn countdown(ui: &mut Ui, theme: &Theme, since: Instant, expires_in_secs: u64, what: &str) {
    if expires_in_secs == 0 {
        return;
    }
    let total = Duration::from_secs(expires_in_secs);
    let elapsed = since.elapsed();
    let text = if elapsed >= total {
        format!("{what} expirou; aguardando um novo…")
    } else {
        let left = (total - elapsed).as_secs() + 1;
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        format!("{what} expira em {left} s")
    };
    ui.vertical_centered(|ui| {
        ui.set_width(QR_SIDE + 24.0);
        ui.label(RichText::new(text).color(theme.text_muted).size(13.0));
    });
}

fn heading(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(
        RichText::new(text)
            .font(fonts::semibold(26.0))
            .color(theme.text),
    );
    ui.add_space(6.0);
}

fn muted(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(RichText::new(text).color(theme.text_muted).size(14.5));
}

fn step_row(ui: &mut Ui, theme: &Theme, number: usize, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
        ui.painter()
            .circle_stroke(rect.center(), 11.0, Stroke::new(1.0, theme.text_muted));
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            number.to_string(),
            egui::FontId::proportional(13.0),
            theme.text,
        );
        ui.add(egui::Label::new(RichText::new(text).color(theme.text).size(16.0)).wrap());
    });
    ui.add_space(8.0);
}

/// Tela simples de espera, para quando ainda não há conversas para mostrar.
pub fn status_screen(ui: &mut Ui, theme: &Theme, title: &str, detail: Option<&str>) {
    egui::CentralPanel::default()
        .frame(Frame::new().fill(theme.chat_background))
        .show(ui, |ui| {
            let available = ui.max_rect();
            let area = Rect::from_center_size(available.center(), vec2(420.0, 160.0));
            ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
                ui.vertical_centered(|ui| {
                    ui.add(egui::Spinner::new().size(32.0).color(theme.accent));
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(title)
                            .font(fonts::semibold(20.0))
                            .color(theme.text),
                    );
                    if let Some(detail) = detail {
                        ui.add_space(4.0);
                        ui.label(RichText::new(detail).color(theme.text_muted));
                    }
                });
            });
        });
}
