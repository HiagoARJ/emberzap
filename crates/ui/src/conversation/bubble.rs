//! Desenho de uma linha da conversa: bolha, separador de dia ou aviso do
//! sistema. O layout é calculado à mão para que hora e tiques possam ficar na
//! última linha do texto quando cabem, como no WhatsApp.

use std::sync::Arc;

use egui::epaint::{PathShape, RectShape};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::text_selection::LabelSelectionState;
use egui::{
    Color32, CornerRadius, CursorIcon, FontFamily, FontId, Galley, Id, Popup, Pos2, Rect, Response,
    Sense, Stroke, Ui, Vec2, pos2, vec2,
};
use emberzap_core::{ChatKind, Media, MediaKind, MessageContent, MessageStatus};

use super::format::Span;
use super::icons;
use super::labels;
use super::media::{Source, Texture, can_preview};
use super::{Action, Cx, Item};

const TEXT_SIZE: f32 = 14.5;
const BIG_EMOJI_SIZE: f32 = 34.0;
const META_SIZE: f32 = 11.0;
const NAME_SIZE: f32 = 13.0;
const PAD_X: f32 = 9.0;
const PAD_TOP: f32 = 6.0;
const PAD_BOTTOM: f32 = 7.0;
const MEDIA_PAD: f32 = 3.0;
const TAIL: f32 = 8.0;
const META_GAP: f32 = 8.0;
const META_H: f32 = 15.0;
const CARD_H: f32 = 58.0;
const REACTION_H: f32 = 24.0;
const STICKER: f32 = 150.0;

pub const QUICK_REACTIONS: [&str; 6] = ["👍", "❤️", "😂", "😮", "😢", "🙏"];

pub fn day_row(ui: &mut Ui, cx: &Cx, label: &str) {
    centered_pill(ui, cx, label, 12.0, 8.0);
}

fn system_row(ui: &mut Ui, cx: &Cx, text: &str) {
    centered_pill(ui, cx, text, 6.0, 6.0);
}

fn centered_pill(ui: &mut Ui, cx: &Cx, text: &str, top: f32, bottom: f32) {
    let theme = cx.theme;
    let full = ui.available_width();
    let wrap = (full - 2.0 * cx.side_pad).max(80.0) * 0.8;
    let galley = layout_plain(ui, text, FontId::proportional(12.5), theme.text_muted, wrap);
    let pill = galley.size() + vec2(24.0, 12.0);
    let (row, _) = ui.allocate_exact_size(vec2(full, top + pill.y + bottom), Sense::hover());
    let rect = Rect::from_center_size(pos2(row.center().x, row.top() + top + pill.y / 2.0), pill);
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), theme.surface);
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, theme.text_muted);
    }
}

/// O que vai dentro da bolha além do texto.
enum Visual<'a> {
    None,
    /// Imagem, vídeo, gif ou figurinha: ocupa a largura da bolha.
    Media(&'a Media, Vec2),
    /// Documento ou áudio: cartão com ícone e botão.
    Card(&'a Media),
}

struct Measured {
    name: Option<Arc<Galley>>,
    quote: Option<(Arc<Galley>, Arc<Galley>)>,
    text: Option<Arc<Galley>>,
    meta: Arc<Galley>,
    meta_w: f32,
}

pub fn message_row(ui: &mut Ui, cx: &mut Cx, item: &Item, first_of_run: bool) {
    let msg = &item.msg;
    if let MessageContent::System(text) = &msg.content {
        system_row(ui, cx, text);
        return;
    }
    let theme = cx.theme;
    let out = msg.key.from_me;
    let full = ui.available_width();
    let usable = (full - 2.0 * cx.side_pad).max(120.0);
    let max_outer = theme.bubble_max_width.min(usable * 0.85).max(120.0);

    let visual = match &msg.content {
        MessageContent::Media(media) => match media.kind {
            MediaKind::Image | MediaKind::Video | MediaKind::Gif | MediaKind::Sticker => {
                let tex = texture_size(ui, cx, item, media);
                Visual::Media(media, media_size(media, tex, max_outer - 2.0 * MEDIA_PAD))
            }
            MediaKind::Document | MediaKind::Audio | MediaKind::Voice => Visual::Card(media),
        },
        _ => Visual::None,
    };
    let sticker = matches!(visual, Visual::Media(m, _) if m.kind == MediaKind::Sticker);
    let is_media = matches!(visual, Visual::Media(..));

    let show_name = cx.kind == ChatKind::Group && !out && first_of_run;
    let name_color = sender_color(&msg.sender, theme.dark);
    let bubble_w_media = match &visual {
        Visual::Media(_, size) => Some(size.x + 2.0 * MEDIA_PAD),
        _ => None,
    };
    let text_wrap = bubble_w_media.unwrap_or(max_outer) - 2.0 * PAD_X;

    let measured = measure(ui, cx, item, show_name, name_color, text_wrap, max_outer);

    // Largura da bolha.
    let text_natural = measured.text.as_ref().map(|galley| {
        let last = last_row_width(galley);
        if last + META_GAP + measured.meta_w <= text_wrap {
            galley.size().x.max(last + META_GAP + measured.meta_w)
        } else {
            galley.size().x.max(measured.meta_w)
        }
    });
    let bubble_w = match bubble_w_media {
        Some(w) => w,
        None => {
            let mut w = text_natural.unwrap_or(measured.meta_w) + 2.0 * PAD_X;
            if let Some(name) = &measured.name {
                w = w.max(name.size().x + 2.0 * PAD_X);
            }
            if let Some((qn, qp)) = &measured.quote {
                w = w.max(qn.size().x.max(qp.size().x) + 20.0 + 2.0 * PAD_X);
            }
            if matches!(visual, Visual::Card(_)) {
                w = w.max(320.0_f32.min(max_outer));
            }
            w.clamp(64.0, max_outer)
        }
    };
    let text_w = bubble_w - 2.0 * PAD_X;
    let inline_meta = measured
        .text
        .as_ref()
        .is_some_and(|g| last_row_width(g) + META_GAP + measured.meta_w <= text_w);

    // Alturas das seções, de cima para baixo.
    let mut y = if is_media && measured.name.is_none() && measured.quote.is_none() {
        MEDIA_PAD
    } else {
        PAD_TOP
    };
    let name_y = y;
    if let Some(name) = &measured.name {
        y += name.size().y + 3.0;
    }
    let quote_inset = if is_media { MEDIA_PAD } else { 4.0 };
    let quote_rect_rel = measured.quote.as_ref().map(|(qn, qp)| {
        let h = qn.size().y + qp.size().y + 12.0;
        let r = Rect::from_min_size(pos2(quote_inset, y), vec2(bubble_w - 2.0 * quote_inset, h));
        y += h + 4.0;
        r
    });
    let visual_rect_rel = match &visual {
        Visual::Media(_, size) => {
            if measured.name.is_some() || measured.quote.is_some() {
                y = y.max(MEDIA_PAD);
            }
            let r = Rect::from_min_size(pos2(MEDIA_PAD, y), *size);
            y += size.y;
            y += if measured.text.is_some() {
                4.0
            } else {
                MEDIA_PAD
            };
            Some(r)
        }
        Visual::Card(_) => {
            let r = Rect::from_min_size(pos2(4.0, y.max(4.0)), vec2(bubble_w - 8.0, CARD_H));
            y = r.bottom() + 4.0;
            Some(r)
        }
        Visual::None => None,
    };
    let text_rect_rel = measured.text.as_ref().map(|galley| {
        let h = galley.size().y + if inline_meta { 0.0 } else { META_H };
        let r = Rect::from_min_size(pos2(PAD_X, y), vec2(text_w, h));
        y += h + PAD_BOTTOM;
        r
    });
    // Sem texto e sem mídia por baixo: a hora ganha a própria linha.
    let meta_line_rel = (measured.text.is_none() && !is_media).then(|| {
        let r = Rect::from_min_size(pos2(PAD_X, y), vec2(text_w, META_H));
        y += META_H + 4.0;
        r
    });
    let bubble_h = y;

    let reactions_h = if item.reactions.is_empty() {
        0.0
    } else {
        REACTION_H - 6.0
    };
    let top_gap = if first_of_run { 8.0 } else { 2.0 };
    let (row, _) = ui.allocate_exact_size(
        vec2(full, top_gap + bubble_h + reactions_h + 2.0),
        Sense::hover(),
    );
    let x = if out {
        row.right() - cx.side_pad - bubble_w
    } else {
        row.left() + cx.side_pad
    };
    let bubble = Rect::from_min_size(pos2(x, row.top() + top_gap), vec2(bubble_w, bubble_h));
    let at = |r: Rect| r.translate(bubble.min.to_vec2());

    if !ui.is_rect_visible(row) {
        return;
    }

    let row_id = ui.scope_id().with(("bubble", &msg.key.id));
    let bubble_response = ui.interact(bubble, row_id, Sense::click());

    // Fundo e rabinho.
    let fill = if out {
        theme.bubble_out
    } else {
        theme.bubble_in
    };
    let radius = theme.bubble_rounding;
    if !sticker {
        let mut corners = CornerRadius::same(radius);
        if first_of_run {
            if out {
                corners.ne = 0;
            } else {
                corners.nw = 0;
            }
        }
        ui.painter()
            .add(egui::Shape::Rect(RectShape::filled(bubble, corners, fill)));
        if first_of_run {
            paint_tail(ui, bubble, out, fill);
        }
    }

    if let Some(name) = measured.name.clone() {
        ui.painter()
            .galley(bubble.min + vec2(PAD_X, name_y), name, name_color);
    }

    if let (Some((qn, qp)), Some(r)) = (measured.quote.clone(), quote_rect_rel) {
        quote_block(ui, cx, item, at(r), qn, qp, row_id);
    }

    match (&visual, visual_rect_rel) {
        (Visual::Media(media, _), Some(r)) => {
            media_block(ui, cx, item, media, at(r), row_id, radius);
            if measured.text.is_none() {
                paint_meta_overlay(ui, cx, item, &measured, at(r));
            }
        }
        (Visual::Card(media), Some(r)) => card_block(ui, cx, item, media, at(r), row_id),
        _ => {}
    }

    if let (Some(galley), Some(r)) = (measured.text.clone(), text_rect_rel) {
        let r = at(r);
        text_block(ui, cx, item, galley, r.min, row_id);
        let meta_rect = Rect::from_min_max(
            pos2(r.right() - measured.meta_w, r.bottom() - META_H),
            r.max,
        );
        paint_meta(ui, cx, item, &measured, meta_rect, false);
    }
    if let Some(r) = meta_line_rel {
        let r = at(r);
        let meta_rect = Rect::from_min_max(pos2(r.right() - measured.meta_w, r.top()), r.max);
        paint_meta(ui, cx, item, &measured, meta_rect, false);
    }

    if let Some((id, strength)) = cx.highlight
        && id == msg.key.id
    {
        ui.painter().rect_filled(
            bubble,
            CornerRadius::same(radius),
            theme.accent.gamma_multiply(0.35 * strength),
        );
    }

    if !item.reactions.is_empty() {
        reactions_pill(ui, cx, item, bubble);
    }

    let menu_allowed = !matches!(msg.content, MessageContent::Revoked);
    if menu_allowed {
        bubble_response.container_context_menu(|ui| menu(ui, cx, item));
        hover_menu_button(ui, cx, item, bubble, &bubble_response, row_id, fill);
    }
}

fn measure(
    ui: &Ui,
    cx: &Cx,
    item: &Item,
    show_name: bool,
    name_color: Color32,
    text_wrap: f32,
    max_outer: f32,
) -> Measured {
    let theme = cx.theme;
    let msg = &item.msg;
    let name = show_name.then(|| {
        let mut job = LayoutJob::simple_singleline(
            item.sender_name.clone(),
            FontId::new(NAME_SIZE, cx.bold.clone()),
            name_color,
        );
        job.wrap = TextWrapping::truncate_at_width(max_outer - 2.0 * PAD_X);
        ui.fonts_mut(|f| f.layout_job(job))
    });

    let quote = item.quote.as_ref().map(|quote| {
        let color = if quote.own {
            theme.accent
        } else {
            sender_color(&quote.sender, theme.dark)
        };
        let width = max_outer - 2.0 * PAD_X - 20.0;
        let mut name_job = LayoutJob::simple_singleline(
            quote.name.clone(),
            FontId::new(12.5, cx.bold.clone()),
            color,
        );
        name_job.wrap = TextWrapping::truncate_at_width(width);
        let mut preview_job = LayoutJob::simple(
            quote.preview.clone(),
            FontId::proportional(13.0),
            theme.text_muted,
            width,
        );
        preview_job.wrap.max_rows = 2;
        preview_job.wrap.overflow_character = Some('…');
        (
            ui.fonts_mut(|f| f.layout_job(name_job)),
            ui.fonts_mut(|f| f.layout_job(preview_job)),
        )
    });

    let text = (!item.spans.is_empty()).then(|| {
        let size = if item.big_emoji {
            BIG_EMOJI_SIZE
        } else {
            TEXT_SIZE
        };
        let color = if item.muted {
            theme.text_muted
        } else {
            theme.text
        };
        let job = build_job(
            &item.spans,
            size,
            color,
            theme.link,
            &cx.bold,
            text_wrap,
            item.muted,
        );
        ui.fonts_mut(|f| f.layout_job(job))
    });

    let mut meta_text = String::new();
    if msg.edited && !matches!(msg.content, MessageContent::Revoked) {
        meta_text.push_str("editada  ");
    }
    meta_text.push_str(&labels::time_hm(msg.timestamp));
    let meta = layout_plain(
        ui,
        &meta_text,
        FontId::proportional(META_SIZE),
        theme.text_muted,
        f32::INFINITY,
    );
    let meta_w = meta.size().x
        + if msg.key.from_me {
            icons::STATUS_WIDTH + 2.0
        } else {
            0.0
        };

    Measured {
        name,
        quote,
        text,
        meta,
        meta_w,
    }
}

pub fn build_job(
    spans: &[Span],
    size: f32,
    color: Color32,
    link: Color32,
    bold: &FontFamily,
    wrap: f32,
    italic_all: bool,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    for span in spans {
        let family = if span.style.mono {
            FontFamily::Monospace
        } else if span.style.bold {
            bold.clone()
        } else {
            FontFamily::Proportional
        };
        let font_size = if span.style.mono { size - 1.0 } else { size };
        let span_color = if span.link.is_some() { link } else { color };
        let mut format = TextFormat {
            font_id: FontId::new(font_size, family),
            color: span_color,
            italics: span.style.italic || italic_all,
            ..Default::default()
        };
        if span.style.strike {
            format.strikethrough = Stroke::new(1.0, span_color);
        }
        if span.link.is_some() {
            format.underline = Stroke::new(1.0, span_color.gamma_multiply(0.5));
        }
        job.append(&span.text, 0.0, format);
    }
    job
}

fn layout_plain(ui: &Ui, text: &str, font: FontId, color: Color32, wrap: f32) -> Arc<Galley> {
    ui.fonts_mut(|f| f.layout_job(LayoutJob::simple(text.to_owned(), font, color, wrap)))
}

fn last_row_width(galley: &Galley) -> f32 {
    galley.rows.last().map_or(0.0, |row| row.rect().right())
}

fn paint_tail(ui: &Ui, bubble: Rect, out: bool, fill: Color32) {
    let points = if out {
        vec![
            bubble.right_top(),
            pos2(bubble.right() + TAIL, bubble.top()),
            pos2(bubble.right(), bubble.top() + TAIL * 1.3),
        ]
    } else {
        vec![
            bubble.left_top(),
            pos2(bubble.left(), bubble.top() + TAIL * 1.3),
            pos2(bubble.left() - TAIL, bubble.top()),
        ]
    };
    ui.painter()
        .add(PathShape::convex_polygon(points, fill, Stroke::NONE));
}

fn text_block(ui: &mut Ui, cx: &mut Cx, item: &Item, galley: Arc<Galley>, pos: Pos2, row_id: Id) {
    let rect = Rect::from_min_size(pos, galley.size());
    let mut sense = Sense::click_and_drag();
    sense -= Sense::FOCUSABLE;
    let response = ui.interact(rect, row_id.with("text"), sense);
    let link_at = |p: Pos2| {
        let index = char_at(&galley, p - pos)?;
        item.links
            .iter()
            .find(|(range, _)| range.contains(&index))
            .map(|(_, url)| url.clone())
    };
    if let Some(p) = response.hover_pos()
        && let Some(url) = link_at(p)
        && !response.dragged()
    {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        response.clone().on_hover_text_at_pointer(url);
    }
    if response.clicked()
        && let Some(p) = response.interact_pointer_pos()
        && let Some(url) = link_at(p)
    {
        cx.actions.push(Action::OpenUrl(url));
    }
    LabelSelectionState::label_text_selection(
        ui,
        &response,
        pos,
        galley,
        cx.theme.text,
        Stroke::NONE,
    );
}

/// Índice do caractere sob `local` (relativo ao galley), se houver um glifo ali.
fn char_at(galley: &Galley, local: Vec2) -> Option<usize> {
    let mut index = 0;
    for placed in &galley.rows {
        let rect = placed.rect();
        if local.y >= rect.top() && local.y <= rect.bottom() {
            for (i, glyph) in placed.row.glyphs.iter().enumerate() {
                let x0 = placed.pos.x + glyph.pos.x;
                if local.x >= x0 && local.x < x0 + glyph.advance_width {
                    return Some(index + i);
                }
            }
            return None;
        }
        index += placed.char_count_including_newline().0;
    }
    None
}

fn paint_meta(ui: &Ui, cx: &Cx, item: &Item, measured: &Measured, rect: Rect, on_media: bool) {
    let theme = cx.theme;
    let muted = if on_media {
        Color32::from_white_alpha(235)
    } else {
        theme.text_muted
    };
    let text_pos = pos2(rect.left(), rect.bottom() - measured.meta.size().y);
    ui.painter()
        .galley_with_override_text_color(text_pos, measured.meta.clone(), muted);
    if item.msg.key.from_me {
        let tick = Rect::from_min_size(
            pos2(rect.right() - icons::STATUS_WIDTH, rect.bottom() - 13.0),
            vec2(icons::STATUS_WIDTH, 12.0),
        );
        icons::status(
            ui.painter(),
            tick,
            item.msg.status,
            muted,
            theme.read_tick,
            theme.danger,
        );
    }
}

fn paint_meta_overlay(ui: &Ui, cx: &Cx, item: &Item, measured: &Measured, media: Rect) {
    let size = vec2(measured.meta_w + 12.0, META_H + 4.0);
    let rect = Rect::from_min_size(media.right_bottom() - size - vec2(6.0, 5.0), size);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), Color32::from_black_alpha(110));
    paint_meta(ui, cx, item, measured, rect.shrink2(vec2(6.0, 2.0)), true);
}

fn quote_block(
    ui: &mut Ui,
    cx: &mut Cx,
    item: &Item,
    rect: Rect,
    name: Arc<Galley>,
    preview: Arc<Galley>,
    row_id: Id,
) {
    let Some(quote) = &item.quote else { return };
    let theme = cx.theme;
    let response = ui
        .interact(rect, row_id.with("quote"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let overlay = if response.hovered() { 70 } else { 45 };
    let shade = if theme.dark {
        Color32::from_black_alpha(overlay)
    } else {
        Color32::from_black_alpha(overlay / 3)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), shade);
    let bar_color = if quote.own {
        theme.accent
    } else {
        sender_color(&quote.sender, theme.dark)
    };
    let bar = Rect::from_min_size(rect.min, vec2(4.0, rect.height()));
    ui.painter().rect_filled(
        bar,
        CornerRadius {
            nw: 6,
            sw: 6,
            ne: 0,
            se: 0,
        },
        bar_color,
    );
    let name_h = name.size().y;
    ui.painter()
        .galley(rect.min + vec2(12.0, 6.0), name, bar_color);
    ui.painter().galley(
        rect.min + vec2(12.0, 8.0 + name_h),
        preview,
        theme.text_muted,
    );
    if response.clicked() {
        cx.actions.push(Action::JumpTo(quote.id.clone()));
    }
}

fn texture_size(ui: &Ui, cx: &mut Cx, item: &Item, media: &Media) -> Option<Vec2> {
    match visual_texture(ui, cx, item, media) {
        Some(Texture::Ready(tex)) => Some(tex.size_vec2()),
        _ => None,
    }
}

/// Imagem cheia se o arquivo já foi baixado e dá para decodificar; senão a
/// miniatura embutida.
fn visual_texture<'c>(ui: &Ui, cx: &'c mut Cx, item: &Item, media: &Media) -> Option<&'c Texture> {
    let ctx = ui.ctx();
    let full_key = media.local_path.as_ref().and_then(|path| {
        let decodable =
            matches!(media.kind, MediaKind::Image | MediaKind::Sticker) && can_preview(path);
        decodable.then(|| (format!("file:{}", path.display()), path.clone()))
    });
    if let Some((key, path)) = &full_key {
        let ready = matches!(
            cx.textures
                .get(ctx, key, 1280, || Some(Source::File(path.clone()))),
            Texture::Ready(_)
        );
        if ready {
            return Some(cx.textures.get(ctx, key, 1280, || None));
        }
    }
    let thumb = media.thumbnail.as_ref()?;
    let key = format!("thumb:{}:{}", item.msg.key.chat, item.msg.key.id);
    Some(cx.textures.get(ctx, &key, 512, || {
        Some(Source::Bytes(Arc::new(thumb.clone())))
    }))
}

pub fn media_size(media: &Media, texture: Option<Vec2>, max_w: f32) -> Vec2 {
    let from_media = match (media.width, media.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some(vec2(w as f32, h as f32)),
        _ => None,
    };
    let source = from_media.or(texture).unwrap_or(vec2(4.0, 3.0));
    let aspect = (source.x / source.y.max(1.0)).clamp(0.45, 2.4);
    if media.kind == MediaKind::Sticker {
        let side = STICKER.min(max_w);
        return if aspect >= 1.0 {
            vec2(side, side / aspect)
        } else {
            vec2(side * aspect, side)
        };
    }
    let mut w = max_w.min(330.0);
    let mut h = w / aspect;
    if h > 340.0 {
        h = 340.0;
        w = (h * aspect).max(160.0_f32.min(max_w));
    }
    vec2(w, h)
}

fn media_block(
    ui: &mut Ui,
    cx: &mut Cx,
    item: &Item,
    media: &Media,
    rect: Rect,
    row_id: Id,
    radius: u8,
) {
    let theme = cx.theme;
    let key = &item.msg.key;
    let corner = CornerRadius::same(radius.saturating_sub(2));
    let sticker = media.kind == MediaKind::Sticker;
    let downloaded = media.local_path.is_some();
    let downloading = cx.downloading.contains_key(&key.id);

    let texture = visual_texture(ui, cx, item, media).and_then(|t| match t {
        Texture::Ready(tex) => Some((tex.id(), tex.size_vec2())),
        _ => None,
    });
    match texture {
        Some((id, size)) if sticker => {
            let fit = fit_inside(size, rect.size());
            let r = Rect::from_center_size(rect.center(), fit);
            ui.painter().image(
                id,
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        Some((id, size)) => {
            let uv = cover_uv(size, rect.size());
            ui.painter().add(egui::Shape::Rect(
                RectShape::filled(rect, corner, Color32::WHITE).with_texture(id, uv),
            ));
        }
        None => {
            if !sticker {
                ui.painter().rect_filled(rect, corner, theme.surface_hover);
            }
            let icon = Rect::from_center_size(rect.center(), Vec2::splat(40.0));
            match media.kind {
                MediaKind::Video | MediaKind::Gif => {
                    icons::play(ui.painter(), icon, theme.text_muted)
                }
                _ => {}
            }
        }
    }

    let response = ui
        .interact(rect, row_id.with("media"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);

    let center = rect.center();
    if downloading {
        ui.painter()
            .circle_filled(center, 24.0, Color32::from_black_alpha(140));
        egui::Spinner::new()
            .size(28.0)
            .color(Color32::WHITE)
            .paint_at(ui, Rect::from_center_size(center, Vec2::splat(28.0)));
    } else if !downloaded {
        let label = media.size.map(labels::file_size).unwrap_or_default();
        let galley = layout_plain(
            ui,
            &label,
            FontId::proportional(12.5),
            Color32::WHITE,
            f32::INFINITY,
        );
        let w = 40.0
            + if label.is_empty() {
                0.0
            } else {
                galley.size().x + 10.0
            };
        let pill = Rect::from_center_size(center, vec2(w, 40.0));
        let shade = if response.hovered() { 170 } else { 130 };
        ui.painter().rect_filled(
            pill,
            CornerRadius::same(20),
            Color32::from_black_alpha(shade),
        );
        icons::download(
            ui.painter(),
            Rect::from_min_size(pill.min, Vec2::splat(40.0)),
            Color32::WHITE,
        );
        if !label.is_empty() {
            ui.painter().galley(
                pos2(pill.left() + 36.0, center.y - galley.size().y / 2.0),
                galley,
                Color32::WHITE,
            );
        }
    } else if matches!(media.kind, MediaKind::Video | MediaKind::Gif) {
        ui.painter()
            .circle_filled(center, 26.0, Color32::from_black_alpha(130));
        icons::play(
            ui.painter(),
            Rect::from_center_size(center, Vec2::splat(44.0)),
            Color32::WHITE,
        );
    }

    let badge = match media.kind {
        MediaKind::Gif => Some("GIF".to_owned()),
        MediaKind::Video => media.duration_secs.map(labels::duration),
        _ => None,
    };
    if let Some(badge) = badge {
        let galley = layout_plain(
            ui,
            &badge,
            FontId::proportional(11.5),
            Color32::WHITE,
            f32::INFINITY,
        );
        let r = Rect::from_min_size(
            pos2(rect.left() + 6.0, rect.bottom() - galley.size().y - 9.0),
            galley.size() + vec2(10.0, 4.0),
        );
        ui.painter()
            .rect_filled(r, CornerRadius::same(8), Color32::from_black_alpha(110));
        ui.painter()
            .galley(r.min + vec2(5.0, 2.0), galley, Color32::WHITE);
    }

    if response.clicked() {
        match (&media.local_path, media.kind) {
            (Some(path), MediaKind::Image | MediaKind::Sticker) => {
                cx.actions.push(Action::View(path.clone()));
            }
            (Some(path), _) => cx.actions.push(Action::OpenFile(path.clone())),
            (None, _) if !downloading => cx.actions.push(Action::Download(key.clone())),
            _ => {}
        }
    }
}

fn card_block(ui: &mut Ui, cx: &mut Cx, item: &Item, media: &Media, rect: Rect, row_id: Id) {
    let theme = cx.theme;
    let key = &item.msg.key;
    let downloaded = media.local_path.is_some();
    let downloading = cx.downloading.contains_key(&key.id);
    let response = ui
        .interact(rect, row_id.with("card"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let shade = match (theme.dark, response.hovered()) {
        (true, false) => Color32::from_black_alpha(45),
        (true, true) => Color32::from_black_alpha(70),
        (false, false) => Color32::from_black_alpha(12),
        (false, true) => Color32::from_black_alpha(24),
    };
    ui.painter().rect_filled(rect, CornerRadius::same(6), shade);

    let icon_rect = Rect::from_min_size(rect.min + vec2(10.0, 11.0), Vec2::splat(36.0));
    let (title, subtitle) = match media.kind {
        MediaKind::Voice | MediaKind::Audio => {
            ui.painter()
                .circle_filled(icon_rect.center(), 18.0, theme.accent);
            if media.kind == MediaKind::Voice {
                icons::microphone(ui.painter(), icon_rect, theme.on_accent);
            } else {
                icons::note(ui.painter(), icon_rect, theme.on_accent);
            }
            let title = match (&media.file_name, media.kind) {
                (_, MediaKind::Voice) => "Mensagem de voz".to_owned(),
                (Some(name), _) => name.clone(),
                (None, _) => "Áudio".to_owned(),
            };
            let mut parts = Vec::new();
            if let Some(secs) = media.duration_secs {
                parts.push(labels::duration(secs));
            }
            if let Some(size) = media.size {
                parts.push(labels::file_size(size));
            }
            (title, parts.join(" • "))
        }
        _ => {
            let ext = file_extension(media);
            icons::document(ui.painter(), icon_rect, theme.accent, &ext, theme.on_accent);
            let title = media
                .file_name
                .clone()
                .unwrap_or_else(|| "Documento".to_owned());
            let mut parts = Vec::new();
            if !ext.is_empty() {
                parts.push(ext);
            }
            if let Some(size) = media.size {
                parts.push(labels::file_size(size));
            }
            (title, parts.join(" • "))
        }
    };

    let text_left = icon_rect.right() + 10.0;
    let button = Rect::from_center_size(
        pos2(rect.right() - 26.0, rect.center().y),
        Vec2::splat(34.0),
    );
    let text_w = (button.left() - 6.0 - text_left).max(40.0);
    let mut title_job = LayoutJob::simple_singleline(title, FontId::proportional(14.0), theme.text);
    title_job.wrap = TextWrapping::truncate_at_width(text_w);
    let title = ui.fonts_mut(|f| f.layout_job(title_job));
    let sub = layout_plain(
        ui,
        &subtitle,
        FontId::proportional(12.0),
        theme.text_muted,
        text_w,
    );
    let total = title.size().y + 2.0 + sub.size().y;
    let top = rect.center().y - total / 2.0;
    let title_h = title.size().y;
    ui.painter().galley(pos2(text_left, top), title, theme.text);
    ui.painter()
        .galley(pos2(text_left, top + title_h + 2.0), sub, theme.text_muted);

    if downloading {
        egui::Spinner::new()
            .size(22.0)
            .color(theme.accent)
            .paint_at(
                ui,
                Rect::from_center_size(button.center(), Vec2::splat(22.0)),
            );
    } else if !downloaded {
        ui.painter()
            .circle_stroke(button.center(), 15.0, Stroke::new(1.5, theme.text_muted));
        icons::download(ui.painter(), button, theme.text_muted);
    } else if matches!(media.kind, MediaKind::Voice | MediaKind::Audio) {
        icons::play(ui.painter(), button, theme.text_muted);
    }

    let hint = if downloaded { "Abrir" } else { "Baixar" };
    let response = response.on_hover_text(hint);
    if response.clicked() {
        match &media.local_path {
            Some(path) => cx.actions.push(Action::OpenFile(path.clone())),
            None if !downloading => cx.actions.push(Action::Download(key.clone())),
            None => {}
        }
    }
}

fn file_extension(media: &Media) -> String {
    let from_name = media
        .file_name
        .as_deref()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, ext)| ext)
        .filter(|ext| !ext.is_empty() && ext.len() <= 5);
    let from_mime = media
        .mime
        .rsplit_once('/')
        .map(|(_, sub)| sub)
        .filter(|sub| sub.len() <= 4);
    from_name
        .or(from_mime)
        .map(str::to_ascii_uppercase)
        .unwrap_or_default()
}

fn fit_inside(source: Vec2, bounds: Vec2) -> Vec2 {
    let scale = (bounds.x / source.x.max(1.0)).min(bounds.y / source.y.max(1.0));
    source * scale
}

fn cover_uv(texture: Vec2, rect: Vec2) -> Rect {
    let ta = texture.x / texture.y.max(1.0);
    let ra = rect.x / rect.y.max(1.0);
    if ta > ra {
        let w = ra / ta;
        Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
    } else {
        let h = ta / ra;
        Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
    }
}

fn reactions_pill(ui: &mut Ui, cx: &mut Cx, item: &Item, bubble: Rect) {
    let theme = cx.theme;
    let total: usize = item.reactions.iter().map(|g| g.senders.len()).sum();
    let mut text: String = item
        .reactions
        .iter()
        .take(3)
        .map(|g| g.emoji.as_str())
        .collect();
    if total > 1 {
        text.push_str(&format!(" {total}"));
    }
    let galley = layout_plain(
        ui,
        &text,
        FontId::proportional(13.0),
        theme.text_muted,
        f32::INFINITY,
    );
    let size = vec2(galley.size().x + 14.0, REACTION_H - 2.0);
    let left = if item.msg.key.from_me {
        (bubble.right() - size.x - 10.0).max(bubble.left())
    } else {
        bubble.left() + 10.0
    };
    let rect = Rect::from_min_size(pos2(left, bubble.bottom() - 4.0), size);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(11), theme.surface);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(2.0, theme.chat_background),
        egui::StrokeKind::Outside,
    );
    ui.painter().galley(
        rect.center() - galley.size() / 2.0,
        galley,
        theme.text_muted,
    );
    let response = ui.interact(
        rect,
        ui.scope_id().with(("reactions", &item.msg.key.id)),
        Sense::hover(),
    );
    response.on_hover_ui(|ui| {
        for group in &item.reactions {
            let names: Vec<String> = group
                .senders
                .iter()
                .map(|jid| {
                    if cx.own_jid == Some(jid.as_str()) {
                        "Você".to_owned()
                    } else {
                        cx.names
                            .get(jid)
                            .cloned()
                            .unwrap_or_else(|| format!("+{}", emberzap_core::jid_user(jid)))
                    }
                })
                .collect();
            ui.label(format!("{}  {}", group.emoji, names.join(", ")));
        }
    });
}

fn hover_menu_button(
    ui: &mut Ui,
    cx: &mut Cx,
    item: &Item,
    bubble: Rect,
    bubble_response: &Response,
    row_id: Id,
    fill: Color32,
) {
    let rect = Rect::from_min_size(
        pos2(bubble.right() - 26.0, bubble.top() + 3.0),
        vec2(22.0, 20.0),
    );
    let response = ui.interact(rect, row_id.with("menu"), Sense::click());
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    if bubble_response.container_contains_pointer() || open {
        ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
        icons::chevron_down(ui.painter(), rect, cx.theme.text_muted);
    }
    Popup::menu(&response).show(|ui| menu(ui, cx, item));
}

fn menu(ui: &mut Ui, cx: &mut Cx, item: &Item) {
    let msg = &item.msg;
    let theme = cx.theme;
    let own_reaction = cx.own_jid.and_then(|own| {
        msg.reactions
            .iter()
            .find(|r| r.sender == own)
            .map(|r| r.emoji.clone())
    });
    ui.set_min_width(220.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for emoji in QUICK_REACTIONS {
            let selected = own_reaction.as_deref() == Some(emoji);
            let mut button = egui::Button::new(egui::RichText::new(emoji).size(20.0))
                .frame_when_inactive(selected)
                .min_size(vec2(32.0, 32.0));
            if selected {
                button = button.fill(theme.accent.gamma_multiply(0.35));
            }
            if ui.add(button).clicked() {
                let emoji = if selected {
                    String::new()
                } else {
                    emoji.to_owned()
                };
                cx.actions.push(Action::React {
                    key: msg.key.clone(),
                    emoji,
                });
                ui.close();
            }
        }
    });
    ui.separator();
    if ui.button("Responder").clicked() {
        cx.actions.push(Action::Reply(msg.key.id.clone()));
        ui.close();
    }
    let copy = super::copy_text(item);
    if !copy.is_empty() && ui.button("Copiar texto").clicked() {
        cx.actions.push(Action::Copy(copy));
        ui.close();
    }
    if let MessageContent::Media(media) = &msg.content
        && let Some(path) = &media.local_path
        && ui.button("Abrir no app padrão").clicked()
    {
        cx.actions.push(Action::OpenFile(path.clone()));
        ui.close();
    }
    if msg.key.from_me {
        if matches!(msg.content, MessageContent::Text(_)) && ui.button("Editar").clicked() {
            cx.actions.push(Action::Edit(msg.key.id.clone()));
            ui.close();
        }
        let label = egui::RichText::new("Apagar para todos").color(theme.danger);
        if msg.status != MessageStatus::Failed && ui.button(label).clicked() {
            cx.actions.push(Action::AskRevoke(msg.key.clone()));
            ui.close();
        }
    }
}

/// Cor estável por JID para o nome do remetente em grupos.
pub fn sender_color(jid: &str, dark: bool) -> Color32 {
    // As paletas da marca não cobrem isso; são os tons que o WhatsApp usa
    // para nomes em grupos, em versões para fundo escuro e claro.
    const DARK: [Color32; 10] = [
        Color32::from_rgb(0x53, 0xbd, 0xeb),
        Color32::from_rgb(0xfc, 0x97, 0x75),
        Color32::from_rgb(0xa5, 0xb3, 0x37),
        Color32::from_rgb(0xff, 0xd2, 0x79),
        Color32::from_rgb(0xff, 0x72, 0xa1),
        Color32::from_rgb(0x35, 0xcd, 0x96),
        Color32::from_rgb(0xe5, 0x42, 0xa3),
        Color32::from_rgb(0xa2, 0x81, 0xf0),
        Color32::from_rgb(0x7f, 0x66, 0xff),
        Color32::from_rgb(0x02, 0xa6, 0x98),
    ];
    const LIGHT: [Color32; 10] = [
        Color32::from_rgb(0x02, 0x7e, 0xb5),
        Color32::from_rgb(0xc4, 0x53, 0x2d),
        Color32::from_rgb(0x6b, 0x7b, 0x08),
        Color32::from_rgb(0xa6, 0x79, 0x1c),
        Color32::from_rgb(0xc3, 0x23, 0x5f),
        Color32::from_rgb(0x1f, 0x8a, 0x5e),
        Color32::from_rgb(0xb0, 0x1e, 0x7c),
        Color32::from_rgb(0x6e, 0x4b, 0xc4),
        Color32::from_rgb(0x50, 0x3c, 0xcf),
        Color32::from_rgb(0x00, 0x7d, 0x72),
    ];
    let hash = jid.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    let palette = if dark { &DARK } else { &LIGHT };
    palette[(hash % palette.len() as u64) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sender_colors_are_stable() {
        let a = sender_color("5511999999999@s.whatsapp.net", true);
        assert_eq!(a, sender_color("5511999999999@s.whatsapp.net", true));
        let distinct: std::collections::HashSet<_> = (0..40)
            .map(|i| sender_color(&format!("55119{i:08}@s.whatsapp.net"), true))
            .collect();
        assert!(distinct.len() > 4);
    }

    #[test]
    fn cover_crops_center() {
        let uv = cover_uv(vec2(200.0, 100.0), vec2(100.0, 100.0));
        assert!((uv.min.x - 0.25).abs() < 1e-4 && (uv.max.x - 0.75).abs() < 1e-4);
        assert_eq!(uv.min.y, 0.0);
    }
}
