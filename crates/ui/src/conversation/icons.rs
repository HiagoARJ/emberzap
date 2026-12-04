//! Ícones desenhados com o `Painter`, para não depender de glifos da fonte.

use egui::epaint::{PathShape, PathStroke};
use egui::{Color32, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};
use emberzap_core::MessageStatus;

/// Largura reservada para os tiques ao lado da hora.
pub const STATUS_WIDTH: f32 = 17.0;

pub fn status(
    painter: &Painter,
    rect: Rect,
    status: MessageStatus,
    muted: Color32,
    read: Color32,
    danger: Color32,
) {
    let c = rect.center();
    match status {
        MessageStatus::Pending => clock(painter, c, 5.0, muted),
        MessageStatus::Sent => check(painter, pos2(c.x - 3.0, c.y), muted),
        MessageStatus::Delivered => double_check(painter, c, muted),
        MessageStatus::Read | MessageStatus::Played => double_check(painter, c, read),
        MessageStatus::Failed => {
            painter.circle_filled(c, 5.5, danger);
            painter.line_segment(
                [pos2(c.x, c.y - 3.0), pos2(c.x, c.y + 0.6)],
                Stroke::new(1.4, Color32::WHITE),
            );
            painter.circle_filled(pos2(c.x, c.y + 2.6), 0.8, Color32::WHITE);
        }
    }
}

fn check(painter: &Painter, c: Pos2, color: Color32) {
    let points = vec![
        pos2(c.x - 4.6, c.y - 0.6),
        pos2(c.x - 1.5, c.y + 2.8),
        pos2(c.x + 4.5, c.y - 3.8),
    ];
    painter.add(PathShape::line(points, PathStroke::new(1.4, color)));
}

fn double_check(painter: &Painter, c: Pos2, color: Color32) {
    check(painter, pos2(c.x - 2.5, c.y), color);
    let points = vec![
        pos2(c.x + 0.1, c.y + 1.3),
        pos2(c.x + 1.5, c.y + 2.8),
        pos2(c.x + 7.5, c.y - 3.8),
    ];
    painter.add(PathShape::line(points, PathStroke::new(1.4, color)));
}

pub fn clock(painter: &Painter, c: Pos2, r: f32, color: Color32) {
    painter.circle_stroke(c, r, Stroke::new(1.1, color));
    painter.line_segment([c, pos2(c.x, c.y - r * 0.6)], Stroke::new(1.1, color));
    painter.line_segment([c, pos2(c.x + r * 0.45, c.y)], Stroke::new(1.1, color));
}

pub fn send(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.height().min(rect.width()) * 0.27;
    let points = vec![
        pos2(c.x - s, c.y - s),
        pos2(c.x + s * 1.1, c.y),
        pos2(c.x - s, c.y + s),
    ];
    painter.add(PathShape::convex_polygon(points, color, Stroke::NONE));
}

pub fn plus(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.height().min(rect.width()) * 0.3;
    let stroke = Stroke::new(2.0, color);
    painter.line_segment([pos2(c.x - s, c.y), pos2(c.x + s, c.y)], stroke);
    painter.line_segment([pos2(c.x, c.y - s), pos2(c.x, c.y + s)], stroke);
}

pub fn close(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.height().min(rect.width()) * 0.22;
    let stroke = Stroke::new(1.8, color);
    painter.line_segment([pos2(c.x - s, c.y - s), pos2(c.x + s, c.y + s)], stroke);
    painter.line_segment([pos2(c.x - s, c.y + s), pos2(c.x + s, c.y - s)], stroke);
}

pub fn chevron_down(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.height().min(rect.width()) * 0.18;
    let points = vec![
        pos2(c.x - s * 1.4, c.y - s * 0.6),
        pos2(c.x, c.y + s * 0.8),
        pos2(c.x + s * 1.4, c.y - s * 0.6),
    ];
    painter.add(PathShape::line(points, PathStroke::new(2.0, color)));
}

pub fn download(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.height().min(rect.width()) * 0.26;
    let stroke = Stroke::new(2.0, color);
    painter.line_segment([pos2(c.x, c.y - s), pos2(c.x, c.y + s * 0.7)], stroke);
    let head = vec![
        pos2(c.x - s * 0.7, c.y),
        pos2(c.x, c.y + s * 0.75),
        pos2(c.x + s * 0.7, c.y),
    ];
    painter.add(PathShape::line(head, PathStroke::new(2.0, color)));
    painter.line_segment(
        [pos2(c.x - s, c.y + s * 1.25), pos2(c.x + s, c.y + s * 1.25)],
        stroke,
    );
}

pub fn play(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.height().min(rect.width()) * 0.26;
    let points = vec![
        pos2(c.x - s * 0.7, c.y - s),
        pos2(c.x + s, c.y),
        pos2(c.x - s * 0.7, c.y + s),
    ];
    painter.add(PathShape::convex_polygon(points, color, Stroke::NONE));
}

pub fn microphone(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.height().min(rect.width()) * 0.2;
    let body = Rect::from_center_size(pos2(c.x, c.y - s * 0.5), vec2(s * 1.1, s * 2.2));
    painter.rect_filled(body, s * 0.55, color);
    let stroke = Stroke::new(1.6, color);
    let arc: Vec<Pos2> = (0..=12)
        .map(|i| {
            let t = std::f32::consts::PI * (i as f32 / 12.0);
            pos2(c.x - s * 1.1 * t.cos(), c.y + s * 0.2 + s * 1.0 * t.sin())
        })
        .collect();
    painter.add(PathShape::line(arc, PathStroke::new(1.6, color)));
    painter.line_segment([pos2(c.x, c.y + s * 1.2), pos2(c.x, c.y + s * 1.8)], stroke);
}

pub fn note(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.height().min(rect.width()) * 0.2;
    painter.circle_filled(pos2(c.x - s * 0.6, c.y + s * 1.0), s * 0.6, color);
    painter.line_segment(
        [pos2(c.x, c.y + s), pos2(c.x, c.y - s * 1.4)],
        Stroke::new(1.6, color),
    );
    painter.line_segment(
        [pos2(c.x, c.y - s * 1.4), pos2(c.x + s * 1.1, c.y - s * 0.8)],
        Stroke::new(1.6, color),
    );
}

/// Folha com a ponta dobrada e a extensão escrita por cima.
pub fn document(painter: &Painter, rect: Rect, fill: Color32, label: &str, label_color: Color32) {
    let w = rect.height() * 0.78;
    let r = Rect::from_center_size(rect.center(), vec2(w, rect.height()));
    let fold = w * 0.32;
    let points = vec![
        r.left_top(),
        pos2(r.right() - fold, r.top()),
        pos2(r.right(), r.top() + fold),
        r.right_bottom(),
        r.left_bottom(),
    ];
    painter.add(PathShape::convex_polygon(points, fill, Stroke::NONE));
    let corner = vec![
        pos2(r.right() - fold, r.top()),
        pos2(r.right() - fold, r.top() + fold),
        pos2(r.right(), r.top() + fold),
    ];
    painter.add(PathShape::convex_polygon(
        corner,
        Color32::from_black_alpha(60),
        Stroke::NONE,
    ));
    if !label.is_empty() {
        painter.text(
            pos2(r.center().x, r.bottom() - r.height() * 0.28),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional((w * 0.3).clamp(7.0, 11.0)),
            label_color,
        );
    }
}

/// Botão redondo sem moldura com um ícone desenhado por `paint`.
pub fn icon_button(
    ui: &mut Ui,
    size: f32,
    hover_fill: Color32,
    enabled: bool,
    paint: impl FnOnce(&Painter, Rect),
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), sense);
    if ui.is_rect_visible(rect) {
        if enabled && response.hovered() {
            ui.painter()
                .circle_filled(rect.center(), size / 2.0, hover_fill);
        }
        paint(ui.painter(), rect);
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}
