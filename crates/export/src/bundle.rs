//! Arquivo final da exportação: o texto sozinho ou um `.zip` com o texto e as mídias,
//! com os nomes que o "Exportar conversa" do WhatsApp usa.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{Datelike, Timelike};
use ferrozap_core::{ChatStore, MediaKind, Message, MessageContent, MessageKey};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::format::{Export, to_html, to_json, to_txt};
use crate::render::Zone;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Txt,
    Html,
    Json,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Txt => "txt",
            Self::Html => "html",
            Self::Json => "json",
        }
    }
}

/// Teto de mídias baixadas para uma exportação (as mais recentes primeiro).
pub const MAX_MEDIA_DOWNLOADS: usize = 300;
/// Teto, em bytes, do que se baixa para uma exportação (pelo tamanho anunciado).
pub const MAX_MEDIA_DOWNLOAD_BYTES: u64 = 1024 * 1024 * 1024;

/// "Conversa do WhatsApp com X", sem caracteres que o Windows recusa em nomes de arquivo.
pub fn base_name(chat_name: &str) -> String {
    let cleaned: String = chat_name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned: String = cleaned.trim().trim_matches('.').chars().take(80).collect();
    let cleaned = if cleaned.trim().is_empty() {
        "conversa".to_owned()
    } else {
        cleaned.trim().to_owned()
    };
    format!("Conversa do WhatsApp com {cleaned}")
}

/// Onde gravar: `requested` pode ser uma pasta (vai o nome padrão, sem sobrescrever) ou o
/// arquivo escolhido; com mídia a extensão vira `.zip`.
pub fn target_path(requested: &Path, chat_name: &str, format: Format, with_media: bool) -> PathBuf {
    let extension = if with_media {
        "zip"
    } else {
        format.extension()
    };
    if requested.is_dir() {
        let base = base_name(chat_name);
        let mut candidate = requested.join(format!("{base}.{extension}"));
        let mut n = 2;
        while candidate.exists() {
            candidate = requested.join(format!("{base} ({n}).{extension}"));
            n += 1;
        }
        return candidate;
    }
    requested.with_extension(extension)
}

/// Mídias sem arquivo no disco que valem baixar para a exportação, dentro dos tetos.
pub fn missing_media(messages: &[Message]) -> Vec<MessageKey> {
    let mut picked = Vec::new();
    let mut bytes = 0u64;
    for message in messages.iter().rev() {
        let MessageContent::Media(media) = &message.content else {
            continue;
        };
        let on_disk = media.local_path.as_deref().is_some_and(Path::is_file);
        // Sem `opaque` o backend real falha logo (sem rede); a demonstração "baixa" assim mesmo.
        if on_disk {
            continue;
        }
        let size = media.size.unwrap_or(0);
        if picked.len() >= MAX_MEDIA_DOWNLOADS
            || bytes.saturating_add(size) > MAX_MEDIA_DOWNLOAD_BYTES
        {
            break;
        }
        bytes += size;
        picked.push(message.key.clone());
    }
    picked
}

/// Prefixo do WhatsApp para o anexo ("IMG-20261119-WA0001.jpg").
fn prefix(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Image => "IMG",
        MediaKind::Video | MediaKind::Gif => "VID",
        MediaKind::Audio => "AUD",
        MediaKind::Voice => "PTT",
        MediaKind::Document => "DOC",
        MediaKind::Sticker => "STK",
    }
}

fn clean_entry_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    cleaned.trim().trim_matches('.').chars().take(120).collect()
}

/// Nome de cada anexo dentro do `.zip` (só das mídias com arquivo no disco).
pub fn attachment_names(messages: &[Message], zone: &Zone) -> HashMap<MessageKey, String> {
    let mut names = HashMap::new();
    let mut used: HashSet<String> = HashSet::new();
    let mut per_day: HashMap<String, u32> = HashMap::new();
    for message in messages {
        let MessageContent::Media(media) = &message.content else {
            continue;
        };
        let Some(path) = media.local_path.as_deref().filter(|p| p.is_file()) else {
            continue;
        };
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_else(|| "bin".to_owned());
        let original = media
            .file_name
            .as_deref()
            .map(clean_entry_name)
            .filter(|n| !n.is_empty());
        let wanted = match (media.kind, original) {
            // Documento mantém o nome original, como no WhatsApp.
            (MediaKind::Document, Some(name)) => name,
            (kind, _) => {
                let day = zone
                    .datetime(message.timestamp)
                    .format("%Y%m%d")
                    .to_string();
                let counter = per_day.entry(day.clone()).or_insert(0);
                *counter += 1;
                format!("{}-{day}-WA{:04}.{extension}", prefix(kind), counter)
            }
        };
        let mut name = wanted.clone();
        let mut n = 2;
        while !used.insert(name.to_lowercase()) {
            name = match wanted.rsplit_once('.') {
                Some((stem, ext)) => format!("{stem} ({n}).{ext}"),
                None => format!("{wanted} ({n})"),
            };
            n += 1;
        }
        names.insert(message.key.clone(), name);
    }
    names
}

/// O que exportar.
pub struct Request<'a> {
    pub store: &'a dyn ChatStore,
    pub jid: &'a str,
    pub name: &'a str,
    pub messages: &'a [Message],
    pub zone: &'a Zone,
    pub exported_at: i64,
    pub format: Format,
    pub with_media: bool,
}

fn render(export: &Export, format: Format) -> Result<String> {
    Ok(match format {
        Format::Txt => to_txt(export),
        Format::Html => to_html(export),
        Format::Json => to_json(export)?,
    })
}

/// Grava a exportação em `path` (já com a extensão final, ver [`target_path`]). Escreve num
/// `.part` e renomeia, para um arquivo pela metade nunca ficar com o nome final.
pub fn write(request: &Request, path: &Path) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("não foi possível criar a pasta {}", dir.display()))?;
    }
    let mut partial = path.as_os_str().to_owned();
    partial.push(".part");
    let partial = PathBuf::from(partial);
    let result = if request.with_media {
        write_zip(request, &partial)
    } else {
        let export = export_of(request, None);
        render(&export, request.format).and_then(|text| {
            std::fs::write(&partial, text)
                .with_context(|| format!("não foi possível gravar {}", partial.display()))
        })
    };
    if let Err(err) = result {
        let _ = std::fs::remove_file(&partial);
        return Err(err);
    }
    if path.exists() {
        std::fs::remove_file(path)
            .with_context(|| format!("não foi possível substituir {}", path.display()))?;
    }
    std::fs::rename(&partial, path)
        .with_context(|| format!("não foi possível gravar {}", path.display()))
}

fn export_of<'a>(
    request: &'a Request<'a>,
    attachments: Option<&'a HashMap<MessageKey, String>>,
) -> Export<'a> {
    Export {
        store: request.store,
        jid: request.jid,
        name: request.name,
        messages: request.messages,
        zone: request.zone,
        exported_at: request.exported_at,
        attachments,
    }
}

fn write_zip(request: &Request, path: &Path) -> Result<()> {
    let names = attachment_names(request.messages, request.zone);
    let export = export_of(request, Some(&names));
    let text = render(&export, request.format)?;

    let file =
        File::create(path).with_context(|| format!("não foi possível criar {}", path.display()))?;
    let mut zip = ZipWriter::new(BufWriter::new(file));
    let when = request.zone.datetime(request.exported_at);
    let stamp = zip::DateTime::from_date_and_time(
        u16::try_from(when.year()).unwrap_or(1980),
        u8::try_from(when.month()).unwrap_or(1),
        u8::try_from(when.day()).unwrap_or(1),
        u8::try_from(when.hour()).unwrap_or(0),
        u8::try_from(when.minute()).unwrap_or(0),
        u8::try_from(when.second()).unwrap_or(0),
    )
    .unwrap_or_default();
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(stamp);

    let text_name = format!("{}.{}", base_name(request.name), request.format.extension());
    zip.start_file(text_name.as_str(), options)?;
    zip.write_all(text.as_bytes())?;

    // Ordem da conversa, para o `.zip` abrir com os anexos na sequência das mensagens.
    for message in request.messages {
        let (Some(name), MessageContent::Media(media)) =
            (names.get(&message.key), &message.content)
        else {
            continue;
        };
        let Some(source) = media.local_path.as_deref() else {
            continue;
        };
        let mut input = match File::open(source) {
            Ok(input) => input,
            Err(err) => {
                log::warn!("anexo da exportação ilegível: {err}");
                continue;
            }
        };
        let size = input.metadata().map(|m| m.len()).unwrap_or(0);
        zip.start_file(
            name.as_str(),
            options.large_file(size >= u64::from(u32::MAX)),
        )?;
        std::io::copy(&mut input, &mut zip)
            .with_context(|| format!("não foi possível copiar {name} para o .zip"))?;
    }
    let mut out = zip.finish().context("não foi possível fechar o .zip")?;
    out.flush().context("não foi possível gravar o .zip")?;
    let file = out
        .into_inner()
        .map_err(|e| anyhow::anyhow!("não foi possível gravar o .zip: {}", e.error()))?;
    file.sync_all().context("não foi possível gravar o .zip")?;
    Ok(())
}

/// Confere o que a interface mandou antes de exportar.
pub fn parse_format(text: &str) -> Result<Format> {
    Ok(match text {
        "txt" => Format::Txt,
        "html" => Format::Html,
        "json" => Format::Json,
        other => bail!("formato de exportação desconhecido: {other}"),
    })
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use super::*;
    use crate::testkit::{brt, message, temp_path, text_message};
    use ferrozap_core::Media;
    use ferrozap_store::SqliteChatStore;

    const ANA: &str = "5511977776666@s.whatsapp.net";
    const T0: i64 = 1_795_038_780;

    fn media_message(id: &str, ts: i64, kind: MediaKind, path: Option<PathBuf>) -> Message {
        message(
            ANA,
            id,
            false,
            ts,
            MessageContent::Media(Media {
                kind,
                mime: "image/jpeg".into(),
                file_name: (kind == MediaKind::Document).then(|| "Relatório: Q3.pdf".into()),
                size: Some(10),
                caption: None,
                duration_secs: None,
                width: None,
                height: None,
                thumbnail: None,
                local_path: path,
                opaque: vec![1],
            }),
        )
    }

    #[test]
    fn names_follow_whatsapp() {
        assert_eq!(base_name("Ana"), "Conversa do WhatsApp com Ana");
        assert_eq!(base_name(" a/b:c? "), "Conversa do WhatsApp com a_b_c_");
        assert_eq!(base_name("..."), "Conversa do WhatsApp com conversa");

        let dir = temp_path("nomes");
        std::fs::create_dir_all(&dir).unwrap();
        let first = target_path(&dir, "Ana", Format::Txt, false);
        assert_eq!(first, dir.join("Conversa do WhatsApp com Ana.txt"));
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(
            target_path(&dir, "Ana", Format::Txt, false),
            dir.join("Conversa do WhatsApp com Ana (2).txt")
        );
        assert_eq!(
            target_path(&dir.join("x.txt"), "Ana", Format::Html, true),
            dir.join("x.zip")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn zip_has_text_and_attachments() {
        let dir = temp_path("zip");
        std::fs::create_dir_all(&dir).unwrap();
        let photo = dir.join("3EB0A.jpg");
        std::fs::write(&photo, b"jpeg").unwrap();
        let doc = dir.join("3EB0B.pdf");
        std::fs::write(&doc, b"pdf").unwrap();
        let photo2 = dir.join("3EB0C.jpg");
        std::fs::write(&photo2, b"jpeg2").unwrap();

        let store = SqliteChatStore::open_in_memory().unwrap();
        let messages = vec![
            text_message(ANA, "t1", false, T0, "oi"),
            media_message("p1", T0 + 1, MediaKind::Image, Some(photo)),
            media_message("d1", T0 + 2, MediaKind::Document, Some(doc)),
            media_message("p2", T0 + 3, MediaKind::Image, Some(photo2)),
            media_message("p3", T0 + 4, MediaKind::Image, None),
        ];
        store.upsert_messages(&messages).unwrap();
        let messages = crate::load_all_messages(&store, ANA).unwrap();
        assert_eq!(missing_media(&messages).len(), 1);

        let zone = brt();
        let request = Request {
            store: &store,
            jid: ANA,
            name: "Ana",
            messages: &messages,
            zone: &zone,
            exported_at: T0 + 10,
            format: Format::Txt,
            with_media: true,
        };
        let path = target_path(&dir, "Ana", Format::Txt, true);
        write(&request, &path).unwrap();
        assert!(!dir.join("Conversa do WhatsApp com Ana.zip.part").exists());

        let mut archive = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let mut entries: Vec<String> = archive
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect();
        entries.sort();
        assert_eq!(
            entries,
            [
                "Conversa do WhatsApp com Ana.txt",
                "IMG-20261118-WA0001.jpg",
                "IMG-20261118-WA0002.jpg",
                "Relatório_ Q3.pdf",
            ]
        );
        let mut text = String::new();
        archive
            .by_name("Conversa do WhatsApp com Ana.txt")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert!(
            text.contains("IMG-20261118-WA0001.jpg (arquivo anexado)"),
            "{text}"
        );
        assert!(
            text.contains("Relatório_ Q3.pdf (arquivo anexado)"),
            "{text}"
        );
        assert!(text.contains("<Mídia oculta>"), "{text}");
        let mut bytes = Vec::new();
        archive
            .by_name("IMG-20261118-WA0002.jpg")
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, b"jpeg2");

        // Sem mídia: só o texto, no arquivo pedido.
        let plain = dir.join("saida.html");
        let request = Request {
            format: Format::Html,
            with_media: false,
            ..request
        };
        write(&request, &plain).unwrap();
        assert!(
            std::fs::read_to_string(&plain)
                .unwrap()
                .starts_with("<!doctype html>")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn formats_parse() {
        assert_eq!(parse_format("json").unwrap(), Format::Json);
        assert!(parse_format("pdf").is_err());
    }
}
