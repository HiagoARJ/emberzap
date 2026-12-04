//! QR code no terminal com meio-blocos Unicode (dois módulos por caractere).

use anyhow::{Context as _, Result};
use qrcode::QrCode;
use qrcode::render::unicode::Dense1x2;

/// `invert = false` serve para terminais de fundo escuro: os módulos claros
/// viram blocos acesos e os escuros ficam com a cor do fundo.
pub fn render(data: &str, invert: bool) -> Result<String> {
    let code = QrCode::new(data.as_bytes()).context("gerando o QR code")?;
    let (dark, light) = if invert {
        (Dense1x2::Dark, Dense1x2::Light)
    } else {
        (Dense1x2::Light, Dense1x2::Dark)
    };
    Ok(code
        .render::<Dense1x2>()
        .dark_color(dark)
        .light_color(light)
        .quiet_zone(true)
        .build())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_half_blocks() {
        let text = render("2@abc,def,ghi", false).unwrap();
        assert!(text.lines().count() > 10);
        assert!(text.chars().any(|c| matches!(c, '▀' | '▄' | '█')));
        assert_ne!(text, render("2@abc,def,ghi", true).unwrap());
    }
}
