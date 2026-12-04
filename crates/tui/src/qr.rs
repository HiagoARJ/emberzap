//! QR code desenhado com meios-blocos: cada linha do terminal cobre duas
//! linhas de módulos, então o código fica quase quadrado.

use anyhow::Result;
use qrcode::{Color, EcLevel, QrCode};

/// Margem em módulos; o padrão pede 4, mas 2 já basta para a câmera do
/// telefone e economiza linhas em terminais pequenos.
const QUIET: usize = 2;

/// Linhas de texto em que `█`/`▀`/`▄` marcam módulos escuros. Devem ser
/// desenhadas com frente escura sobre fundo claro.
pub fn lines(code: &str) -> Result<Vec<String>> {
    let qr = QrCode::with_error_correction_level(code.as_bytes(), EcLevel::L)?;
    let size = qr.width();
    let colors = qr.to_colors();
    let total = size + 2 * QUIET;
    let dark = |x: usize, y: usize| -> bool {
        if x < QUIET || y < QUIET || x >= size + QUIET || y >= size + QUIET {
            return false;
        }
        colors[(y - QUIET) * size + (x - QUIET)] == Color::Dark
    };
    let mut out = Vec::with_capacity(total.div_ceil(2));
    for y in (0..total).step_by(2) {
        let line: String = (0..total)
            .map(|x| match (dark(x, y), dark(x, y + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            })
            .collect();
        out.push(line);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_square_with_finder_patterns() -> Result<()> {
        let rows = lines("2@abc,def,ghi")?;
        let cols = rows[0].chars().count();
        assert_eq!(rows.len(), cols.div_ceil(2));
        assert!(rows.iter().all(|r| r.chars().count() == cols));
        // Linha 1 (módulos 2 e 3) atravessa o topo do padrão localizador.
        assert!(
            rows[1]
                .chars()
                .skip(QUIET)
                .take(7)
                .all(|c| c == '█' || c == '▀')
        );
        assert!(rows[0].chars().all(|c| c == ' ' || c == '▄'));
        Ok(())
    }
}
