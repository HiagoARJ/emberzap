//! Ícones desenhados por código (sem arquivos binários no repositório).

/// Imagem RGBA8 sem pré-multiplicação, linhas de cima para baixo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIcon {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

const BRAND_GREEN: [u8; 3] = [0x00, 0xa8, 0x84];
const BADGE_RED: [u8; 3] = [0xe5, 0x38, 0x3b];
const WHITE: [u8; 3] = [0xff, 0xff, 0xff];

/// Amostras por eixo para antisserrilhamento por supersampling.
const SUPERSAMPLE: u32 = 4;

/// Balão de conversa verde com três pontos brancos, fundo transparente.
pub fn draw_app_icon(size: u32) -> AppIcon {
    let tail = [(0.20, 0.62), (0.42, 0.82), (0.10, 0.92)];
    let dots = [(0.32, 0.47), (0.50, 0.47), (0.68, 0.47)];
    rasterize(size, size, |x, y| {
        let in_dot = dots.iter().any(|&(cx, cy)| in_circle(x, y, cx, cy, 0.062));
        if in_dot {
            return Some(WHITE);
        }
        let in_bubble = in_circle(x, y, 0.52, 0.47, 0.41) || in_triangle((x, y), tail);
        in_bubble.then_some(BRAND_GREEN)
    })
}

/// Selo de não lidas (círculo vermelho com o número) para sobrepor ao botão da barra de tarefas.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn draw_badge(count: u32, size: u32) -> AppIcon {
    let label: Vec<u8> = if count > 9 {
        vec![9, PLUS]
    } else {
        vec![count.min(9) as u8]
    };
    // Glifos 3x5; cada "pixel" do glifo vira um quadrado de `cell` (fração do ícone).
    let cell = if label.len() == 1 { 0.13 } else { 0.10 };
    let gap = cell;
    let glyph_w = 3.0 * cell;
    let total_w = glyph_w * label.len() as f32 + gap * (label.len() as f32 - 1.0);
    let left = 0.5 - total_w / 2.0;
    let top = 0.5 - 2.5 * cell;

    rasterize(size, size, |x, y| {
        if !in_circle(x, y, 0.5, 0.5, 0.5) {
            return None;
        }
        let gy = ((y - top) / cell).floor();
        if (0.0..5.0).contains(&gy) {
            for (i, &glyph) in label.iter().enumerate() {
                let gx_origin = left + i as f32 * (glyph_w + gap);
                let gx = ((x - gx_origin) / cell).floor();
                if (0.0..3.0).contains(&gx) && glyph_pixel(glyph, gx as usize, gy as usize) {
                    return Some(WHITE);
                }
            }
        }
        Some(BADGE_RED)
    })
}

/// Desenha uma forma dada por `shade(x, y)` em coordenadas normalizadas 0..1.
fn rasterize(width: u32, height: u32, shade: impl Fn(f32, f32) -> Option<[u8; 3]>) -> AppIcon {
    let samples = (SUPERSAMPLE * SUPERSAMPLE) as f32;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for py in 0..height {
        for px in 0..width {
            let mut sum = [0.0f32; 3];
            let mut covered = 0.0f32;
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let x = (px as f32 + (sx as f32 + 0.5) / SUPERSAMPLE as f32) / width as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SUPERSAMPLE as f32) / height as f32;
                    if let Some(c) = shade(x, y) {
                        covered += 1.0;
                        for (acc, ch) in sum.iter_mut().zip(c) {
                            *acc += f32::from(ch);
                        }
                    }
                }
            }
            if covered == 0.0 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                for acc in sum {
                    rgba.push((acc / covered).round() as u8);
                }
                rgba.push((covered / samples * 255.0).round() as u8);
            }
        }
    }
    AppIcon {
        rgba,
        width,
        height,
    }
}

fn in_circle(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> bool {
    let (dx, dy) = (x - cx, y - cy);
    dx * dx + dy * dy <= r * r
}

fn in_triangle(p: (f32, f32), [a, b, c]: [(f32, f32); 3]) -> bool {
    let cross = |o: (f32, f32), u: (f32, f32), v: (f32, f32)| {
        (u.0 - o.0) * (v.1 - o.1) - (u.1 - o.1) * (v.0 - o.0)
    };
    let d1 = cross(a, b, p);
    let d2 = cross(b, c, p);
    let d3 = cross(c, a, p);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

const PLUS: u8 = 10;

/// Fonte 3x5: cada linha usa os 3 bits menos significativos (bit 2 = coluna esquerda).
const GLYPHS: [[u8; 5]; 11] = [
    [0b111, 0b101, 0b101, 0b101, 0b111], // 0
    [0b010, 0b110, 0b010, 0b010, 0b111], // 1
    [0b111, 0b001, 0b111, 0b100, 0b111], // 2
    [0b111, 0b001, 0b111, 0b001, 0b111], // 3
    [0b101, 0b101, 0b111, 0b001, 0b001], // 4
    [0b111, 0b100, 0b111, 0b001, 0b111], // 5
    [0b111, 0b100, 0b111, 0b101, 0b111], // 6
    [0b111, 0b001, 0b010, 0b010, 0b010], // 7
    [0b111, 0b101, 0b111, 0b101, 0b111], // 8
    [0b111, 0b101, 0b111, 0b001, 0b111], // 9
    [0b000, 0b010, 0b111, 0b010, 0b000], // +
];

fn glyph_pixel(glyph: u8, col: usize, row: usize) -> bool {
    GLYPHS
        .get(usize::from(glyph))
        .and_then(|g| g.get(row))
        .is_some_and(|bits| bits & (0b100 >> col) != 0)
}

/// PNG mínimo (deflate em blocos "stored", sem compressão). Serve para o
/// `IconUri` do registro de notificações, que exige um arquivo de imagem.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn encode_png(icon: &AppIcon) -> Vec<u8> {
    let row_len = icon.width as usize * 4;
    let mut raw = Vec::with_capacity((row_len + 1) * icon.height as usize);
    for row in icon.rgba.chunks(row_len) {
        raw.push(0); // filtro "None"
        raw.extend_from_slice(row);
    }

    let mut zlib = vec![0x78, 0x01];
    let mut blocks = raw.chunks(0xffff).peekable();
    if blocks.peek().is_none() {
        zlib.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    }
    while let Some(block) = blocks.next() {
        let last = blocks.peek().is_none();
        let len = block.len() as u16;
        zlib.push(u8::from(last));
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&icon.width.to_be_bytes());
    ihdr.extend_from_slice(&icon.height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 bits, RGBA

    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    write_chunk(&mut png, b"IHDR", &ihdr);
    write_chunk(&mut png, b"IDAT", &zlib);
    write_chunk(&mut png, b"IEND", &[]);
    png
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = Crc32::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.finish().to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

struct Crc32(u32);

impl Crc32 {
    fn new() -> Self {
        Self(0xffff_ffff)
    }

    fn update(&mut self, data: &[u8]) {
        for &byte in data {
            self.0 ^= u32::from(byte);
            for _ in 0..8 {
                let mask = (self.0 & 1).wrapping_neg();
                self.0 = (self.0 >> 1) ^ (0xedb8_8320 & mask);
            }
        }
    }

    fn finish(&self) -> u32 {
        !self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_icon_has_expected_shape() {
        let icon = draw_app_icon(64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
        let pixel = |x: usize, y: usize| &icon.rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        // Cantos transparentes, interior do balão verde e opaco, ponto central branco.
        assert_eq!(pixel(0, 0)[3], 0);
        assert_eq!(pixel(63, 0)[3], 0);
        assert_eq!(pixel(33, 15), &[0x00, 0xa8, 0x84, 0xff]);
        assert_eq!(pixel(32, 30), &[0xff, 0xff, 0xff, 0xff]);
    }

    #[test]
    fn badge_draws_digit_over_red() {
        let badge = draw_badge(3, 32);
        assert_eq!(badge.rgba.len(), 32 * 32 * 4);
        let has_white = badge.rgba.chunks(4).any(|p| p == [0xff, 0xff, 0xff, 0xff]);
        let has_red = badge.rgba.chunks(4).any(|p| p == [0xe5, 0x38, 0x3b, 0xff]);
        assert!(has_white && has_red);
        assert_ne!(draw_badge(12, 32), draw_badge(9, 32));
        assert_eq!(draw_badge(12, 32), draw_badge(99, 32));
    }

    #[test]
    fn crc_and_adler_match_known_values() {
        let mut crc = Crc32::new();
        crc.update(b"IEND");
        assert_eq!(crc.finish(), 0xae42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
    }

    #[test]
    fn png_is_well_formed() {
        let icon = draw_app_icon(200); // linhas cruas > 64 KiB: força vários blocos
        let png = encode_png(&icon);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[16..20], &200u32.to_be_bytes());
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    }
}
