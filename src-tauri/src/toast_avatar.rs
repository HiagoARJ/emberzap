//! Foto da conversa no toast, à esquerda e recortada em círculo pelo Windows
//! (`appLogoOverride` + `hint-crop="circle"`), como o WhatsApp oficial.
//!
//! Usa a foto já baixada (grupos guardam a foto como contato com o mesmo JID). Sem ela, pede o
//! download uma vez por sessão (a próxima notificação já sai com a foto) e usa um avatar padrão
//! cinza, desenhado aqui e gravado uma vez na pasta de dados.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use emberzap_core::{ChatKind, Command};
use image::{Rgba, RgbaImage};

use crate::state::{AppState, lock};

/// JIDs sem foto cujo download já foi pedido nesta sessão.
static ASKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

const SIZE: u32 = 128;
const BACKGROUND: [u8; 3] = [0x6a, 0x74, 0x7b];
const FIGURE: [u8; 3] = [0xcf, 0xd5, 0xd9];
const FIGURE_BACK: [u8; 3] = [0xa3, 0xab, 0xb1];

/// Imagem para o toast da conversa `jid`.
pub fn for_chat(state: &AppState, jid: &str, kind: ChatKind) -> Option<PathBuf> {
    let photo = state
        .store
        .get_contact(jid)
        .ok()
        .flatten()
        .and_then(|c| c.avatar_path)
        .filter(|p| p.is_file());
    if photo.is_some() {
        return photo;
    }
    let first_time = lock(&ASKED)
        .get_or_insert_with(HashSet::new)
        .insert(jid.to_owned());
    if first_time {
        let _ = state.send(Command::FetchAvatar {
            jid: jid.to_owned(),
            group: None,
        });
    }
    default_avatar(kind == ChatKind::Group)
}

/// Avatar padrão (pessoa ou grupo), gerado na primeira vez.
fn default_avatar(group: bool) -> Option<PathBuf> {
    let dir = emberzap_desktop::data_dir()
        .ok()?
        .join("notification-avatars");
    let path = dir.join(if group { "grupo.png" } else { "pessoa.png" });
    if path.is_file() {
        return Some(path);
    }
    let written = std::fs::create_dir_all(&dir)
        .map_err(anyhow::Error::from)
        .and_then(|()| draw(group).save(&path).map_err(anyhow::Error::from));
    match written {
        Ok(()) => Some(path),
        Err(e) => {
            log::warn!("avatar padrão das notificações: {e:#}");
            None
        }
    }
}

/// Silhueta (cabeça + ombros) centrada em `(cx, cy)`, na escala `s`.
fn in_person(x: f32, y: f32, cx: f32, cy: f32, s: f32) -> bool {
    let (hx, hy, hr) = (cx, cy - 16.0 * s, 21.0 * s);
    let head = (x - hx).powi(2) + (y - hy).powi(2) <= hr * hr;
    let (bx, by, rx, ry) = (cx, cy + 42.0 * s, 40.0 * s, 33.0 * s);
    let body = ((x - bx) / rx).powi(2) + ((y - by) / ry).powi(2) <= 1.0;
    head || body
}

/// Desenha com 4×4 amostras por pixel (bordas suaves).
fn draw(group: bool) -> RgbaImage {
    const SS: u32 = 4;
    let c = SIZE as f32 / 2.0;
    let mut img = RgbaImage::new(SIZE, SIZE);
    for py in 0..SIZE {
        for px in 0..SIZE {
            let mut acc = [0f32; 3];
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = px as f32 + (sx as f32 + 0.5) / SS as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / SS as f32;
                    let color = if group {
                        if in_person(x, y, c + 14.0, c + 8.0, 0.82) {
                            FIGURE
                        } else if in_person(x, y, c - 20.0, c - 2.0, 0.72) {
                            FIGURE_BACK
                        } else {
                            BACKGROUND
                        }
                    } else if in_person(x, y, c, c, 1.0) {
                        FIGURE
                    } else {
                        BACKGROUND
                    };
                    for (a, v) in acc.iter_mut().zip(color) {
                        *a += f32::from(v);
                    }
                }
            }
            let n = (SS * SS) as f32;
            img.put_pixel(
                px,
                py,
                Rgba([
                    (acc[0] / n).round() as u8,
                    (acc[1] / n).round() as u8,
                    (acc[2] / n).round() as u8,
                    255,
                ]),
            );
        }
    }
    img
}

/// `file:///C:/...` para o atributo `src` do toast (o escape de XML fica com quem monta o XML).
pub fn file_uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file:///");
    for c in text.trim_start_matches('/').chars() {
        match c {
            ' ' => out.push_str("%20"),
            '#' => out.push_str("%23"),
            '%' => out.push_str("%25"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_avatars_have_a_figure_on_the_background() {
        for group in [false, true] {
            let img = draw(group);
            assert_eq!(img.dimensions(), (SIZE, SIZE));
            let corner = img.get_pixel(2, 2).0;
            assert_eq!(&corner[..3], &BACKGROUND, "canto é fundo");
            let center = img.get_pixel(SIZE / 2 + 12, SIZE / 2 + 30).0;
            assert_ne!(&center[..3], &BACKGROUND, "silhueta no meio");
        }
    }

    /// Manual: `FZ_AVATAR_OUT=pasta cargo test -p emberzap-app write_default_avatars -- --ignored`.
    #[test]
    #[ignore]
    fn write_default_avatars() {
        let dir = PathBuf::from(std::env::var("FZ_AVATAR_OUT").expect("FZ_AVATAR_OUT"));
        draw(false).save(dir.join("pessoa.png")).unwrap();
        draw(true).save(dir.join("grupo.png")).unwrap();
    }

    #[test]
    fn file_uri_uses_forward_slashes_and_escapes() {
        assert_eq!(
            file_uri(Path::new(r"C:\Users\A B\fotos\a#1.jpg")),
            "file:///C:/Users/A%20B/fotos/a%231.jpg"
        );
    }
}
