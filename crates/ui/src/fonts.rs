//! Fontes do sistema para acentos, símbolos e emoji coloridos.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily, FontId};

/// Família com peso semibold, usada em títulos e contadores; cai na
/// proporcional quando a fonte não existe.
const SEMIBOLD: &str = "semibold";

pub fn install(ctx: &egui::Context) {
    let mut definitions = FontDefinitions::default();
    let dir = fonts_dir();

    let regular = load(&mut definitions, &dir, "Segoe UI", &["segoeui.ttf"]);
    let semibold = load(
        &mut definitions,
        &dir,
        "Segoe UI Semibold",
        &["seguisb.ttf", "segoeuib.ttf"],
    );
    let emoji = load(&mut definitions, &dir, "Segoe UI Emoji", &["seguiemj.ttf"]);
    let symbol = load(&mut definitions, &dir, "Segoe UI Symbol", &["seguisym.ttf"]);

    let defaults = definitions
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    // Segoe UI na frente para ficar com a cara do WhatsApp Desktop; as
    // padrões do egui continuam no fim da cadeia caso falte algo.
    let mut proportional: Vec<String> = Vec::new();
    proportional.extend(regular.clone());
    proportional.extend(emoji.clone());
    proportional.extend(symbol.clone());
    proportional.extend(defaults.iter().cloned());
    definitions
        .families
        .insert(FontFamily::Proportional, proportional.clone());

    if let Some(monospace) = definitions.families.get_mut(&FontFamily::Monospace) {
        monospace.extend(emoji.clone());
        monospace.extend(symbol.clone());
    }

    let mut bold: Vec<String> = Vec::new();
    bold.extend(semibold);
    bold.extend(proportional);
    definitions
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), bold);

    if regular.is_none() {
        log::warn!(
            "Segoe UI não encontrada em {}; usando fontes padrão",
            dir.display()
        );
    }
    if emoji.is_none() {
        log::warn!("Segoe UI Emoji não encontrada; emoji podem aparecer como quadrados");
    }

    ctx.set_fonts(definitions);
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

fn fonts_dir() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts")
}

/// Registra a primeira das `files` que existir e devolve o nome registrado.
fn load(
    definitions: &mut FontDefinitions,
    dir: &Path,
    name: &str,
    files: &[&str],
) -> Option<String> {
    for file in files {
        let path = dir.join(file);
        match std::fs::read(&path) {
            Ok(bytes) => {
                definitions
                    .font_data
                    .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
                return Some(name.to_owned());
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => log::warn!("não foi possível ler {}: {err}", path.display()),
        }
    }
    None
}
