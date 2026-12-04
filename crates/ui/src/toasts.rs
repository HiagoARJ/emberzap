//! Avisos discretos no canto da janela que somem sozinhos.

use std::time::{Duration, Instant};

use egui::{Align2, Color32, CornerRadius, Frame, Id, Margin, Order, RichText, Stroke, vec2};

use crate::theme::Theme;

const LIFETIME: Duration = Duration::from_secs(6);
const FADE: Duration = Duration::from_millis(400);
const MAX_VISIBLE: usize = 4;

struct Toast {
    title: String,
    message: String,
    created: Instant,
}

#[derive(Default)]
pub struct Toasts {
    items: Vec<Toast>,
}

impl Toasts {
    pub fn error(&mut self, context: &str, message: &str) {
        // Erros repetidos (ex.: reconexão falhando) só renovam o aviso existente.
        if let Some(existing) = self
            .items
            .iter_mut()
            .find(|t| t.title == context && t.message == message)
        {
            existing.created = Instant::now();
            return;
        }
        self.items.push(Toast {
            title: context.to_owned(),
            message: message.to_owned(),
            created: Instant::now(),
        });
        if self.items.len() > MAX_VISIBLE {
            self.items.remove(0);
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, theme: &Theme) {
        let now = Instant::now();
        self.items
            .retain(|t| now.duration_since(t.created) < LIFETIME);
        if self.items.is_empty() {
            return;
        }

        egui::Area::new(Id::unique("emberzap-toasts"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -16.0))
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_max_width(360.0);
                let mut dismissed = None;
                for (index, toast) in self.items.iter().enumerate() {
                    let age = now.duration_since(toast.created);
                    let remaining = LIFETIME.saturating_sub(age);
                    let opacity = (remaining.as_secs_f32() / FADE.as_secs_f32()).min(1.0);
                    let response = Frame::new()
                        .fill(theme.surface)
                        .stroke(Stroke::new(1.0, theme.divider))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(14, 10))
                        .shadow(egui::Shadow {
                            offset: [0, 2],
                            blur: 8,
                            spread: 0,
                            color: Color32::from_black_alpha(80),
                        })
                        .multiply_with_opacity(opacity)
                        .show(ui, |ui| {
                            ui.multiply_opacity(opacity);
                            ui.horizontal(|ui| {
                                let (rect, _) =
                                    ui.allocate_exact_size(vec2(4.0, 32.0), egui::Sense::hover());
                                ui.painter().rect_filled(rect, 2.0, theme.danger);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(&toast.title).strong().color(theme.text),
                                    );
                                    ui.label(RichText::new(&toast.message).color(theme.text_muted));
                                });
                            });
                        })
                        .response
                        .interact(egui::Sense::click())
                        .on_hover_text("Clique para dispensar");
                    if response.clicked() {
                        dismissed = Some(index);
                    }
                    ui.add_space(6.0);
                }
                if let Some(index) = dismissed {
                    self.items.remove(index);
                }
            });

        let next = self
            .items
            .iter()
            .map(|t| LIFETIME.saturating_sub(now.duration_since(t.created)))
            .min()
            .unwrap_or(LIFETIME);
        // Durante o esmaecimento é preciso repintar continuamente.
        let wait = if next <= FADE {
            Duration::from_millis(16)
        } else {
            next - FADE
        };
        ctx.request_repaint_after(wait);
    }
}
