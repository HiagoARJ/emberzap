//! Avatares redondos: foto do contato quando existe, senão iniciais sobre
//! uma cor estável derivada do JID.
//!
//! O cache fica na memória do `egui::Context`, então qualquer tela pode chamar
//! [`avatar`] ou [`paint`] sem guardar estado próprio.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use egui::{
    Align2, Color32, ColorImage, FontId, Id, Pos2, Rect, Response, Sense, Shape, TextureHandle,
    TextureOptions, Ui, pos2, vec2,
};
use ferrozap_core::{ChatKind, Command};

use crate::env::Env;

/// Lado, em pixels, da textura guardada para cada foto.
const PHOTO_SIDE: u32 = 160;
/// Quantas fotos podem ser decodificadas por quadro, para não travar a rolagem.
const DECODES_PER_PASS: usize = 2;

const PALETTE: [Color32; 12] = [
    Color32::from_rgb(0x00, 0x8f, 0x72),
    Color32::from_rgb(0x02, 0x7e, 0xb5),
    Color32::from_rgb(0x7e, 0x57, 0xc2),
    Color32::from_rgb(0xc2, 0x18, 0x5b),
    Color32::from_rgb(0xd8, 0x43, 0x15),
    Color32::from_rgb(0xef, 0x6c, 0x00),
    Color32::from_rgb(0x55, 0x8b, 0x2f),
    Color32::from_rgb(0x00, 0x83, 0x8f),
    Color32::from_rgb(0x5c, 0x6b, 0xc0),
    Color32::from_rgb(0xad, 0x14, 0x57),
    Color32::from_rgb(0x8d, 0x6e, 0x63),
    Color32::from_rgb(0x6d, 0x4c, 0x41),
];

type PhotoKey = (PathBuf, Option<SystemTime>);

#[derive(Clone)]
enum Glyph {
    Initials(String),
    Person,
    Group,
}

#[derive(Clone)]
struct Entry {
    glyph: Glyph,
    color: Color32,
    photo: Option<PhotoKey>,
}

#[derive(Default)]
struct Cache {
    entries: HashMap<String, Entry>,
    /// `None` quando a decodificação falhou; evita tentar de novo a cada quadro.
    textures: HashMap<PhotoKey, Option<TextureHandle>>,
    requested: HashSet<String>,
    pass: u64,
    decodes_in_pass: usize,
}

type SharedCache = Arc<Mutex<Cache>>;

fn cache(ctx: &egui::Context) -> SharedCache {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<SharedCache>(Id::unique("ferrozap-avatar-cache"))
            .clone()
    })
}

/// Desenha o avatar de `jid` num quadrado de lado `size` e devolve a resposta
/// clicável.
pub fn avatar(ui: &mut Ui, env: &Env, jid: &str, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if ui.is_rect_visible(rect) {
        paint(ui, env, jid, rect);
    }
    response
}

/// Desenha o avatar dentro de `rect` (que deve ser quadrado).
pub fn paint(ui: &Ui, env: &Env, jid: &str, rect: Rect) {
    let ctx = ui.ctx().clone();
    let shared = cache(&ctx);
    let Ok(mut cache) = shared.lock() else {
        return;
    };

    if cache.requested.insert(jid.to_owned()) {
        env.send(Command::FetchAvatar {
            jid: jid.to_owned(),
        });
    }

    let entry = match cache.entries.get(jid) {
        Some(entry) => entry.clone(),
        None => {
            let entry = resolve(env, jid);
            cache.entries.insert(jid.to_owned(), entry.clone());
            entry
        }
    };

    let texture = entry
        .photo
        .as_ref()
        .and_then(|key| texture_for(&ctx, &mut cache, key));
    drop(cache);

    let painter = ui.painter();
    let center = rect.center();
    let radius = rect.width().min(rect.height()) / 2.0;

    if let Some(texture) = texture {
        painter.image(
            texture.id(),
            Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0)),
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }

    match &entry.glyph {
        Glyph::Initials(initials) => {
            painter.circle_filled(center, radius, entry.color);
            painter.text(
                center,
                Align2::CENTER_CENTER,
                initials,
                FontId::proportional((radius * 0.8).max(8.0)),
                Color32::WHITE,
            );
        }
        Glyph::Person | Glyph::Group => {
            let (background, figure) = if env.theme.dark {
                (
                    Color32::from_rgb(0x6a, 0x71, 0x75),
                    Color32::from_rgb(0xcf, 0xd4, 0xd6),
                )
            } else {
                (Color32::from_rgb(0xdf, 0xe5, 0xe7), Color32::WHITE)
            };
            painter.circle_filled(center, radius, background);
            if matches!(entry.glyph, Glyph::Group) {
                let behind = figure.gamma_multiply(0.55);
                silhouette(
                    painter,
                    center + vec2(radius * 0.28, -radius * 0.04),
                    radius * 0.8,
                    behind,
                );
                silhouette(
                    painter,
                    center + vec2(-radius * 0.14, radius * 0.04),
                    radius * 0.85,
                    figure,
                );
            } else {
                silhouette(painter, center, radius, figure);
            }
        }
    }
}

/// Esquece nomes e fotos resolvidos; chamar quando contatos ou chats mudarem.
pub fn invalidate(ctx: &egui::Context) {
    if let Ok(mut cache) = cache(ctx).lock() {
        cache.entries.clear();
    }
}

fn resolve(env: &Env, jid: &str) -> Entry {
    let name = env.store.display_name(jid);
    let kind = ChatKind::from_jid(jid);
    let phone_only = name.starts_with('+')
        && name[1..]
            .chars()
            .all(|c| c.is_ascii_digit() || c == ' ' || c == '-');
    let glyph = match initials(&name) {
        Some(initials) if !phone_only => Glyph::Initials(initials),
        _ if kind == ChatKind::Group => Glyph::Group,
        _ => Glyph::Person,
    };
    let photo = match env.store.get_contact(jid) {
        Ok(Some(contact)) => contact.avatar_path.map(|path| {
            let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            (path, modified)
        }),
        _ => None,
    };
    Entry {
        glyph,
        color: color_for(jid),
        photo,
    }
}

fn initials(name: &str) -> Option<String> {
    let first_letter = |word: &str| word.chars().find(|c| c.is_alphanumeric());
    let words: Vec<&str> = name
        .split_whitespace()
        .filter(|w| first_letter(w).is_some())
        .collect();
    let first = first_letter(words.first()?)?;
    let mut out: String = first.to_uppercase().collect();
    if words.len() > 1
        && let Some(last) = words.last().and_then(|w| first_letter(w))
    {
        out.extend(last.to_uppercase());
    }
    Some(out)
}

/// Cor estável: o mesmo JID sempre cai na mesma posição da paleta (FNV-1a,
/// que não depende de semente aleatória como o `DefaultHasher`).
pub fn color_for(jid: &str) -> Color32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in jid.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    PALETTE[(hash as usize) % PALETTE.len()]
}

fn texture_for(ctx: &egui::Context, cache: &mut Cache, key: &PhotoKey) -> Option<TextureHandle> {
    if let Some(found) = cache.textures.get(key) {
        return found.clone();
    }
    let pass = ctx.cumulative_pass_nr();
    if cache.pass != pass {
        cache.pass = pass;
        cache.decodes_in_pass = 0;
    }
    if cache.decodes_in_pass >= DECODES_PER_PASS {
        ctx.request_repaint();
        return None;
    }
    cache.decodes_in_pass += 1;

    let texture = match decode_round(&key.0) {
        Ok(image) => Some(ctx.load_texture(
            format!("avatar:{}", key.0.display()),
            image,
            TextureOptions::LINEAR,
        )),
        Err(err) => {
            log::warn!("avatar {} ilegível: {err}", key.0.display());
            None
        }
    };
    cache.textures.insert(key.clone(), texture.clone());
    texture
}

/// Recorta o centro em quadrado, reduz e aplica a máscara circular com borda
/// suavizada, para poder desenhar como um retângulo comum.
fn decode_round(path: &std::path::Path) -> anyhow::Result<ColorImage> {
    let image = image::open(path)?;
    let side = image.width().min(image.height());
    let x = (image.width() - side) / 2;
    let y = (image.height() - side) / 2;
    let square = image
        .crop_imm(x, y, side, side)
        .resize_exact(
            PHOTO_SIDE,
            PHOTO_SIDE,
            image::imageops::FilterType::Triangle,
        )
        .to_rgba8();

    let n = PHOTO_SIDE as f32;
    let center = n / 2.0;
    let mut pixels = square.into_raw();
    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let px = (index as u32 % PHOTO_SIDE) as f32 + 0.5;
        let py = (index as u32 / PHOTO_SIDE) as f32 + 0.5;
        let distance = ((px - center).powi(2) + (py - center).powi(2)).sqrt();
        let coverage = (center - distance + 0.5).clamp(0.0, 1.0);
        pixel[3] = (f32::from(pixel[3]) * coverage) as u8;
    }
    let side = PHOTO_SIDE as usize;
    Ok(ColorImage::from_rgba_unmultiplied([side, side], &pixels))
}

/// Cabeça e ombros, no estilo do avatar padrão do WhatsApp.
fn silhouette(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    painter.circle_filled(center + vec2(0.0, -radius * 0.22), radius * 0.36, color);
    let base_y = center.y + radius * 0.82;
    let rx = radius * 0.55;
    let ry = radius * 0.62;
    let steps = 24;
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = std::f32::consts::PI * (1.0 + i as f32 / steps as f32);
            pos2(center.x + rx * t.cos(), base_y + ry * t.sin())
        })
        .collect();
    painter.add(Shape::convex_polygon(points, color, egui::Stroke::NONE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_from_names() {
        assert_eq!(initials("Maria Clara Souza").as_deref(), Some("MS"));
        assert_eq!(initials("joão").as_deref(), Some("J"));
        assert_eq!(initials("🎉 Festa da Firma").as_deref(), Some("FF"));
        assert_eq!(initials("🎉"), None);
    }

    #[test]
    fn color_is_stable() {
        let jid = "5511999999999@s.whatsapp.net";
        assert_eq!(color_for(jid), color_for(jid));
    }
}
