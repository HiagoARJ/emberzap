use std::path::{Path, PathBuf};

/// Variantes do ícone do programa (`ui/src/lib/types.ts`, `APP_ICON_IDS`).
const ICON_VARIANTS: [&str; 7] = [
    "default", "classic", "graphite", "light", "ocean", "sunset", "mono",
];

fn main() {
    // `tauri::generate_context!` exige que `frontendDist` exista já na compilação. Num checkout
    // limpo (antes do `pnpm --dir ui build`) criamos um placeholder para `cargo check`/`cargo test`
    // funcionarem; o `cargo tauri build` roda o build da interface antes e substitui o conteúdo.
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dist = manifest.join("../ui/dist");
    if !dist.join("index.html").exists() {
        let _ = std::fs::create_dir_all(&dist);
        let _ = std::fs::write(
            dist.join("index.html"),
            "<!doctype html><meta charset=utf-8><title>emberzap</title>\
             <p style=\"font-family:sans-serif\">Interface não compilada. Rode <code>pnpm --dir ui build</code>.</p>",
        );
    }
    icon_variants(&manifest);
    tauri_build::build()
}

/// Gera `$OUT_DIR/icon_variants.rs` com `include_bytes!` de cada `icons/variants/<id>.png` e
/// `<id>-32.png` que existir agora, e `None` para os que faltam: a pasta pode nem existir, e o
/// app cai no ícone base em tempo de execução (`src/app_icon.rs`).
fn icon_variants(manifest: &Path) {
    // A pasta inteira (o Cargo varre o diretório): criar a pasta ou um PNG novo recompila.
    println!("cargo:rerun-if-changed=icons");
    let dir = manifest.join("icons").join("variants");
    let embed = |name: String| -> String {
        let path = dir.join(name);
        if path.is_file() {
            format!("Some(include_bytes!({:?}))", path.to_string_lossy())
        } else {
            "None".to_owned()
        }
    };
    let mut out = String::from(
        "/// Gerado pelo `build.rs`: as variantes presentes na compilação.\n\
         const VARIANTS: &[Variant] = &[\n",
    );
    for id in ICON_VARIANTS {
        out.push_str(&format!(
            "    Variant {{ id: {id:?}, big: {}, small: {} }},\n",
            embed(format!("{id}.png")),
            embed(format!("{id}-32.png"))
        ));
    }
    out.push_str("];\n");
    let target = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("icon_variants.rs");
    // Só regrava se mudou, para não forçar recompilação à toa.
    if std::fs::read_to_string(&target).ok().as_deref() != Some(out.as_str()) {
        std::fs::write(&target, out).expect("gravando icon_variants.rs");
    }
}
