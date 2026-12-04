//! Embute o ícone e as informações de versão no `ferrozap.exe`.
//!
//! Em vez de depender do `rc.exe` (via `winresource`/`embed-resource`), o
//! script monta o arquivo `.res` diretamente — o formato é simples — e o
//! entrega ao `link.exe`, que aceita `.res` como entrada. Assim não há
//! dependência de build nem exigência do Windows SDK além do que o MSVC já usa.
//! Em outros alvos (Linux, `windows-gnu`) não faz nada.
//!
//! O ícone é gerado por `packaging/make-icon.ps1`.

use std::env;
use std::fs;
use std::path::PathBuf;

const ICON: &str = "assets/ferrozap.ico";

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
/// Inglês (EUA), o par língua/codepage que o Explorer procura primeiro.
const LANG: u16 = 0x0409;
const CODEPAGE: u16 = 1200; // UTF-16

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    if target_env != "msvc" {
        println!("cargo:warning=ícone/versão só são embutidos no alvo MSVC");
        return;
    }

    let ico = fs::read(ICON).unwrap_or_else(|err| panic!("lendo {ICON}: {err}"));
    let mut res = Vec::new();
    // Todo .res começa com um recurso vazio de 32 bytes.
    push_resource(&mut res, 0, 0, 0, &[]);
    push_icon(&mut res, &ico);
    push_resource(&mut res, RT_VERSION, 1, 0x0030, &version_info());

    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let path = out.join("ferrozap.res");
    fs::write(&path, res).expect("gravando ferrozap.res");
    println!("cargo:rustc-link-arg-bins={}", path.display());
}

/// Um recurso com tipo e nome numéricos: cabeçalho de 32 bytes + dados
/// alinhados a 4.
fn push_resource(res: &mut Vec<u8>, kind: u16, name: u16, flags: u16, data: &[u8]) {
    put_u32(res, data.len() as u32);
    put_u32(res, 32);
    put_u16(res, 0xFFFF); // tipo numérico
    put_u16(res, kind);
    put_u16(res, 0xFFFF); // nome numérico
    put_u16(res, name);
    put_u32(res, 0); // DataVersion
    put_u16(res, flags);
    put_u16(res, if kind == 0 { 0 } else { LANG });
    put_u32(res, 0); // Version
    put_u32(res, 0); // Characteristics
    res.extend_from_slice(data);
    align(res);
}

/// Converte o `.ico` (ICONDIR + entradas + imagens) em um `RT_ICON` por
/// imagem e um `RT_GROUP_ICON` que as lista. O grupo 1 é o que o Explorer
/// mostra para o executável.
fn push_icon(res: &mut Vec<u8>, ico: &[u8]) {
    assert!(
        ico.len() >= 6 && u16_at(ico, 2) == 1,
        "{ICON} não é um arquivo .ico"
    );
    let count = usize::from(u16_at(ico, 4));
    let mut group = Vec::new();
    put_u16(&mut group, 0);
    put_u16(&mut group, 1);
    put_u16(&mut group, count as u16);
    for index in 0..count {
        let entry = &ico[6 + index * 16..6 + (index + 1) * 16];
        let size = u32_at(entry, 8) as usize;
        let offset = u32_at(entry, 12) as usize;
        let id = index as u16 + 1;
        push_resource(res, RT_ICON, id, 0x1010, &ico[offset..offset + size]);
        // GRPICONDIRENTRY: os 12 primeiros bytes iguais aos do .ico, depois o id.
        group.extend_from_slice(&entry[..12]);
        put_u16(&mut group, id);
    }
    push_resource(res, RT_GROUP_ICON, 1, 0x1030, &group);
}

/// `VS_VERSIONINFO` com a versão do pacote (`CARGO_PKG_VERSION`).
fn version_info() -> Vec<u8> {
    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION");
    let parts: Vec<u16> = version
        .split(['.', '-', '+'])
        .take(3)
        .map(|part| part.parse().unwrap_or(0))
        .collect();
    let [major, minor, patch] = [0, 1, 2].map(|i| u32::from(parts.get(i).copied().unwrap_or(0)));
    let ms = (major << 16) | minor;
    let ls = patch << 16;

    let mut fixed = Vec::new();
    for value in [
        0xFEEF_04BD, // assinatura
        0x0001_0000, // versão da estrutura
        ms,
        ls, // FileVersion
        ms,
        ls,          // ProductVersion
        0x3F,        // FileFlagsMask
        0,           // FileFlags
        0x0004_0004, // VOS_NT_WINDOWS32
        1,           // VFT_APP
        0,
        0,
        0,
    ] {
        put_u32(&mut fixed, value);
    }

    let description = env::var("CARGO_PKG_DESCRIPTION")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "Cliente WhatsApp não oficial para desktop".to_owned());
    let strings = [
        ("CompanyName", "Jose Hiago Araujo da Costa"),
        ("FileDescription", description.as_str()),
        ("FileVersion", version.as_str()),
        ("InternalName", "ferrozap"),
        ("LegalCopyright", "© Jose Hiago Araujo da Costa. Licença MIT."),
        ("OriginalFilename", "ferrozap.exe"),
        ("ProductName", "ferrozap"),
        ("ProductVersion", version.as_str()),
    ];
    let entries: Vec<Vec<u8>> = strings
        .iter()
        .map(|(key, value)| {
            let text = utf16z(value);
            block(key, &text, (text.len() / 2) as u16, 1, &[])
        })
        .collect();
    let table = block(&format!("{LANG:04x}{CODEPAGE:04x}"), &[], 0, 1, &entries);
    let string_info = block("StringFileInfo", &[], 0, 1, &[table]);

    let mut translation = Vec::new();
    put_u16(&mut translation, LANG);
    put_u16(&mut translation, CODEPAGE);
    let var = block("Translation", &translation, 4, 0, &[]);
    let var_info = block("VarFileInfo", &[], 0, 1, &[var]);

    block(
        "VS_VERSION_INFO",
        &fixed,
        fixed.len() as u16,
        0,
        &[string_info, var_info],
    )
}

/// Bloco genérico do `VS_VERSIONINFO`: comprimento, tamanho do valor, tipo
/// (1 = texto), chave UTF-16 terminada em zero, valor e filhos, cada parte
/// alinhada a 4 bytes a partir do início do bloco.
fn block(key: &str, value: &[u8], value_len: u16, kind: u16, children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    put_u16(&mut out, 0); // comprimento, preenchido no fim
    put_u16(&mut out, value_len);
    put_u16(&mut out, kind);
    out.extend_from_slice(&utf16z(key));
    align(&mut out);
    out.extend_from_slice(value);
    for child in children {
        align(&mut out);
        out.extend_from_slice(child);
    }
    let len = out.len() as u16;
    out[..2].copy_from_slice(&len.to_le_bytes());
    out
}

fn utf16z(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn align(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

fn put_u16(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn put_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn u16_at(buf: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([buf[at], buf[at + 1]])
}

fn u32_at(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}
