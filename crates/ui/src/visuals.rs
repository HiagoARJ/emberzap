//! Tradução da paleta `Theme` para o estilo do egui.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Visuals, vec2};

use crate::theme::Theme;

pub fn install(ctx: &egui::Context, dark: bool) {
    ctx.set_visuals_of(egui::Theme::Dark, visuals(&Theme::dark()));
    ctx.set_visuals_of(egui::Theme::Light, visuals(&Theme::light()));
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(14.5, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Heading,
                FontId::new(20.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(13.5, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.menu_margin = egui::Margin::same(6);
    });
    set_dark(ctx, dark);
}

pub fn set_dark(ctx: &egui::Context, dark: bool) {
    ctx.set_theme(if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
}

fn visuals(theme: &Theme) -> Visuals {
    let mut v = if theme.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let radius = CornerRadius::same(8);

    v.panel_fill = theme.panel;
    v.window_fill = theme.surface;
    v.window_stroke = Stroke::new(1.0, theme.divider);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = radius;
    v.extreme_bg_color = theme.surface;
    v.text_edit_bg_color = Some(theme.surface);
    v.faint_bg_color = theme.surface_hover;
    v.code_bg_color = theme.surface;
    v.hyperlink_color = theme.link;
    v.error_fg_color = theme.danger;
    v.weak_text_color = Some(theme.text_muted);
    v.selection.bg_fill = theme.accent.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, theme.accent);
    v.text_cursor.stroke = Stroke::new(2.0, theme.accent);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = theme.panel;
    w.noninteractive.weak_bg_fill = theme.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, theme.divider);
    w.noninteractive.fg_stroke = Stroke::new(1.0, theme.text);
    w.noninteractive.corner_radius = radius;

    w.inactive.bg_fill = theme.surface;
    w.inactive.weak_bg_fill = theme.surface;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, theme.text);
    w.inactive.corner_radius = radius;

    w.hovered.bg_fill = theme.surface_hover;
    w.hovered.weak_bg_fill = theme.surface_hover;
    w.hovered.bg_stroke = Stroke::NONE;
    w.hovered.fg_stroke = Stroke::new(1.5, theme.text);
    w.hovered.corner_radius = radius;

    w.active.bg_fill = theme.surface_selected;
    w.active.weak_bg_fill = theme.surface_selected;
    w.active.bg_stroke = Stroke::new(1.0, theme.accent);
    w.active.fg_stroke = Stroke::new(1.5, theme.text);
    w.active.corner_radius = radius;

    w.open.bg_fill = theme.surface_selected;
    w.open.weak_bg_fill = theme.surface_selected;
    w.open.bg_stroke = Stroke::NONE;
    w.open.fg_stroke = Stroke::new(1.0, theme.text);
    w.open.corner_radius = radius;

    v.window_shadow.color = Color32::from_black_alpha(if theme.dark { 120 } else { 40 });
    v.popup_shadow.color = Color32::from_black_alpha(if theme.dark { 120 } else { 40 });
    v
}
