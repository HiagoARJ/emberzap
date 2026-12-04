//! Fontes de emoji em bitmap (CBDT/CBLC, como a da Apple convertida) costumam trazer cada emoji
//! em vários tamanhos prontos ("strikes") e passar de 200 MB. O WebView recusa fontes da página
//! com mais de 30 MB, então aqui fica só o strike mais próximo de [`TARGET_PPEM`]: o resto dos
//! tamanhos sai da escala desse, e o arquivo cai para ~20 MB sem reencodar nenhuma imagem.

use anyhow::{Context as _, Result, bail};

/// Limite do Chromium para fontes carregadas pela página.
pub const WEBFONT_LIMIT: usize = 30 * 1024 * 1024;
/// Tamanho do strike mantido: perto do que o app desenha (30 px CSS × escala de tela).
const TARGET_PPEM: u8 = 64;

fn u16_at(b: &[u8], at: usize) -> Result<u16> {
    let s = b.get(at..at + 2).context("fonte truncada")?;
    Ok(u16::from_be_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    let s = b.get(at..at + 4).context("fonte truncada")?;
    Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

fn usize_of(v: u32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

fn u32_of(v: usize) -> Result<u32> {
    u32::try_from(v).context("fonte grande demais")
}

struct Table {
    tag: [u8; 4],
    data: Vec<u8>,
}

fn read_tables(font: &[u8]) -> Result<(u32, Vec<Table>)> {
    let version = u32_at(font, 0)?;
    let count = usize::from(u16_at(font, 4)?);
    let mut tables = Vec::with_capacity(count);
    for i in 0..count {
        let rec = 12 + i * 16;
        let tag: [u8; 4] = font
            .get(rec..rec + 4)
            .context("fonte truncada")?
            .try_into()
            .context("fonte truncada")?;
        let offset = usize_of(u32_at(font, rec + 8)?);
        let len = usize_of(u32_at(font, rec + 12)?);
        let data = font
            .get(offset..offset.saturating_add(len))
            .with_context(|| format!("tabela {} fora do arquivo", String::from_utf8_lossy(&tag)))?
            .to_vec();
        tables.push(Table { tag, data });
    }
    Ok((version, tables))
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, c| {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(w))
    })
}

fn write_font(version: u32, mut tables: Vec<Table>) -> Result<Vec<u8>> {
    tables.sort_by_key(|t| t.tag);
    let count = tables.len();
    let pow = (0..16u32)
        .rev()
        .find(|p| (1usize << p) <= count)
        .unwrap_or(0);
    let search = (1u16 << pow) * 16;
    let count16 = u16::try_from(count).context("tabelas demais")?;
    let mut out = Vec::new();
    out.extend_from_slice(&version.to_be_bytes());
    out.extend_from_slice(&count16.to_be_bytes());
    out.extend_from_slice(&search.to_be_bytes());
    out.extend_from_slice(&u16::try_from(pow).unwrap_or(0).to_be_bytes());
    out.extend_from_slice(&(count16 * 16 - search).to_be_bytes());
    let mut offset = 12 + count * 16;
    let mut head_at = None;
    for t in &mut tables {
        if &t.tag == b"head" && t.data.len() >= 12 {
            put_u32(&mut t.data, 8, 0);
        }
    }
    for t in &tables {
        out.extend_from_slice(&t.tag);
        out.extend_from_slice(&checksum(&t.data).to_be_bytes());
        out.extend_from_slice(&u32_of(offset)?.to_be_bytes());
        out.extend_from_slice(&u32_of(t.data.len())?.to_be_bytes());
        offset += t.data.len().div_ceil(4) * 4;
    }
    for t in &tables {
        if &t.tag == b"head" {
            head_at = Some(out.len());
        }
        out.extend_from_slice(&t.data);
        out.resize(out.len().div_ceil(4) * 4, 0);
    }
    if let Some(at) = head_at
        && out.len() >= at + 12
    {
        let adjust = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
        put_u32(&mut out, at + 8, adjust);
    }
    Ok(out)
}

/// Faixa de bytes (relativa a `imageDataOffset`) usada por uma subtabela de índice do CBLC.
fn image_range(cblc: &[u8], sub: usize, glyphs: usize) -> Result<(usize, usize)> {
    let format = u16_at(cblc, sub)?;
    let body = sub + 8;
    Ok(match format {
        1 => (
            usize_of(u32_at(cblc, body)?),
            usize_of(u32_at(cblc, body + glyphs * 4)?),
        ),
        3 => (
            usize::from(u16_at(cblc, body)?),
            usize::from(u16_at(cblc, body + glyphs * 2)?),
        ),
        2 => (0, usize_of(u32_at(cblc, body)?) * glyphs),
        4 => {
            let n = usize_of(u32_at(cblc, body)?);
            let first = usize::from(u16_at(cblc, body + 4 + 2)?);
            let last = usize::from(u16_at(cblc, body + 4 + n * 4 + 2)?);
            (first, last)
        }
        5 => {
            let size = usize_of(u32_at(cblc, body)?);
            let n = usize_of(u32_at(cblc, body + 12)?);
            (0, size * n)
        }
        other => bail!("formato de índice de bitmap {other} desconhecido"),
    })
}

/// Fonte CBDT grande: devolve uma cópia só com o strike mais próximo de 64 px. Sem CBDT/CBLC,
/// ou já pequena, devolve `None` (use a original).
pub fn shrink_bitmap_font(font: &[u8]) -> Result<Option<Vec<u8>>> {
    if font.len() <= WEBFONT_LIMIT {
        return Ok(None);
    }
    let (version, mut tables) = read_tables(font)?;
    let (Some(cblc_i), Some(cbdt_i)) = (
        tables.iter().position(|t| &t.tag == b"CBLC"),
        tables.iter().position(|t| &t.tag == b"CBDT"),
    ) else {
        return Ok(None);
    };
    let cblc = &tables[cblc_i].data;
    let cbdt = &tables[cbdt_i].data;
    let strikes = usize_of(u32_at(cblc, 4)?);
    if strikes <= 1 {
        return Ok(None);
    }
    let ppem = |i: usize| cblc.get(8 + i * 48 + 44).copied().unwrap_or(0);
    // Do maior strike até 64 px para baixo: fica o primeiro cuja fonte resultante caiba no
    // limite (a mesma imagem pesa mais ou menos conforme a fonte; medir é mais seguro que estimar).
    let mut order: Vec<usize> = (0..strikes).filter(|&i| ppem(i) <= TARGET_PPEM).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(ppem(i)));
    if order.is_empty() {
        order = (0..strikes).collect();
        order.sort_by_key(|&i| ppem(i));
    }
    let (cblc, cbdt) = (cblc.clone(), cbdt.clone());
    let mut last = None;
    for strike in order {
        let (new_cblc, new_cbdt) = keep_strike(&cblc, &cbdt, strike)?;
        let mut candidate: Vec<Table> = tables
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != cblc_i && *i != cbdt_i)
            .map(|(_, t)| Table {
                tag: t.tag,
                data: t.data.clone(),
            })
            .collect();
        candidate.push(Table {
            tag: *b"CBLC",
            data: new_cblc,
        });
        candidate.push(Table {
            tag: *b"CBDT",
            data: new_cbdt,
        });
        let font = write_font(version, candidate)?;
        if font.len() <= WEBFONT_LIMIT {
            return Ok(Some(font));
        }
        last = Some(font);
    }
    // Nenhum coube: devolve o menor, e quem chama avisa que passou do limite.
    tables.clear();
    Ok(last)
}

/// CBLC/CBDT novos só com o strike `strike` (as imagens dele copiadas para um CBDT novo).
fn keep_strike(cblc: &[u8], cbdt: &[u8], strike: usize) -> Result<(Vec<u8>, Vec<u8>)> {
    let rec = 8 + strike * 48;
    let array_off = usize_of(u32_at(cblc, rec)?);
    let tables_size = usize_of(u32_at(cblc, rec + 4)?);
    let subtables = usize_of(u32_at(cblc, rec + 8)?);
    let mut block = cblc
        .get(array_off..array_off + tables_size)
        .context("índice de bitmap fora da tabela")?
        .to_vec();

    let mut new_cbdt = cbdt.get(..4).context("CBDT vazio")?.to_vec();
    for s in 0..subtables {
        let entry = s * 8;
        let first = usize::from(u16_at(&block, entry)?);
        let last = usize::from(u16_at(&block, entry + 2)?);
        let sub = usize_of(u32_at(&block, entry + 4)?);
        let glyphs = last
            .checked_sub(first)
            .context("faixa de glifos inválida")?
            + 1;
        let (from, to) = image_range(&block, sub, glyphs)?;
        let base = usize_of(u32_at(&block, sub + 4)?);
        let data = cbdt
            .get(base + from..base + to)
            .context("imagem de emoji fora do CBDT")?;
        // Os deslocamentos de cada glifo continuam relativos a `imageDataOffset`: só ele muda.
        let new_base = new_cbdt
            .len()
            .checked_sub(from)
            .context("deslocamento inválido")?;
        put_u32(&mut block, sub + 4, u32_of(new_base)?);
        new_cbdt.extend_from_slice(data);
    }

    let mut new_cblc = Vec::with_capacity(56 + block.len());
    new_cblc.extend_from_slice(&cblc[..4]);
    new_cblc.extend_from_slice(&1u32.to_be_bytes());
    let mut size_rec = cblc.get(rec..rec + 48).context("CBLC truncado")?.to_vec();
    put_u32(&mut size_rec, 0, 56);
    new_cblc.extend_from_slice(&size_rec);
    new_cblc.extend_from_slice(&block);
    Ok((new_cblc, new_cbdt))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fonte mínima com CBLC de 2 strikes (formato de índice 1) e um glifo cada.
    fn tiny_font(pad: usize) -> Vec<u8> {
        let mut cbdt = vec![0, 3, 0, 0];
        cbdt.extend(std::iter::repeat_n(0xAA, pad)); // imagem do strike grande
        cbdt.extend([0xBB; 6]); // imagem do strike de 64
        let big_at = 4u32;
        let small_at = u32::try_from(4 + pad).unwrap();
        let mut cblc = vec![0, 3, 0, 0];
        cblc.extend(2u32.to_be_bytes());
        let arrays_at = 8 + 2 * 48;
        let one_array = 8 + 8 + 8; // entrada + cabeçalho + 2 offsets u32
        for (i, ppem) in [(0usize, 160u8), (1, 64)] {
            let mut r = vec![0u8; 48];
            put_u32(&mut r, 0, u32::try_from(arrays_at + i * one_array).unwrap());
            put_u32(&mut r, 4, u32::try_from(one_array).unwrap());
            put_u32(&mut r, 8, 1);
            r[44] = ppem;
            r[45] = ppem;
            cblc.extend(r);
        }
        for (base, len) in [(big_at, pad), (small_at, 6)] {
            cblc.extend([0, 1, 0, 1]); // glifos 1..1
            cblc.extend(8u32.to_be_bytes()); // subtabela logo após a entrada
            cblc.extend([0, 1, 0, 17]); // formato de índice 1, imagem 17 (PNG)
            cblc.extend(base.to_be_bytes());
            cblc.extend(0u32.to_be_bytes());
            cblc.extend(u32::try_from(len).unwrap().to_be_bytes());
        }
        let head = vec![0u8; 54];
        write_font(
            0x0001_0000,
            vec![
                Table {
                    tag: *b"CBDT",
                    data: cbdt,
                },
                Table {
                    tag: *b"CBLC",
                    data: cblc,
                },
                Table {
                    tag: *b"head",
                    data: head,
                },
            ],
        )
        .unwrap()
    }

    #[test]
    fn keeps_only_the_strike_near_64() {
        let font = tiny_font(WEBFONT_LIMIT + 10);
        let small = shrink_bitmap_font(&font).unwrap().expect("encolhe");
        assert!(small.len() < 1024, "ficou com {} bytes", small.len());
        let (_, tables) = read_tables(&small).unwrap();
        let cblc = &tables.iter().find(|t| &t.tag == b"CBLC").unwrap().data;
        let cbdt = &tables.iter().find(|t| &t.tag == b"CBDT").unwrap().data;
        assert_eq!(u32_at(cblc, 4).unwrap(), 1);
        assert_eq!(cblc[8 + 44], 64);
        // A imagem do strike mantido continua apontada certo.
        let sub = 56 + 8;
        let base = usize_of(u32_at(cblc, sub + 4).unwrap());
        assert_eq!(&cbdt[base..base + 6], &[0xBB; 6]);
    }

    /// Manual: `FZ_FONT_IN=… FZ_FONT_OUT=… cargo test -p ferrozap-app shrink_real_font -- --ignored`.
    #[test]
    #[ignore = "usa um arquivo de fonte real do disco"]
    fn shrink_real_font() {
        let input = std::env::var("FZ_FONT_IN").expect("FZ_FONT_IN");
        let output = std::env::var("FZ_FONT_OUT").expect("FZ_FONT_OUT");
        let bytes = std::fs::read(input).unwrap();
        let small = shrink_bitmap_font(&bytes).unwrap().expect("reduz");
        println!(
            "{} MB -> {} MB",
            bytes.len() / 1_048_576,
            small.len() / 1_048_576
        );
        std::fs::write(output, small).unwrap();
    }

    #[test]
    fn small_or_non_bitmap_fonts_are_left_alone() {
        assert!(shrink_bitmap_font(&tiny_font(10)).unwrap().is_none());
    }
}
