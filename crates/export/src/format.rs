//! Exportação de uma conversa em texto (formato do WhatsApp), JSON e HTML.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use emberzap_core::{ChatKind, ChatStore, Media, MediaKind, Message, MessageContent, MessageKey};
use serde::Serialize;

use crate::render::{ChatJson, MessageJson, Zone, sender_label, status_label};

const PAGE: usize = 500;

/// Todas as mensagens da conversa, em ordem cronológica.
pub fn load_all_messages(store: &dyn ChatStore, chat: &str) -> Result<Vec<Message>> {
    let mut pages: Vec<Vec<Message>> = Vec::new();
    let mut seen: HashSet<MessageKey> = HashSet::new();
    let mut before: Option<MessageKey> = None;
    loop {
        let page = store.list_messages(chat, before.as_ref(), PAGE)?;
        let fresh: Vec<Message> = page
            .into_iter()
            .filter(|m| seen.insert(m.key.clone()))
            .collect();
        // Página vazia ou repetida: chegou ao começo (ou o armazenamento não
        // avança com `before`), então para em vez de girar para sempre.
        let Some(first) = fresh.first() else { break };
        before = Some(first.key.clone());
        let full = fresh.len() == PAGE;
        pages.push(fresh);
        if !full {
            break;
        }
    }
    Ok(pages.into_iter().rev().flatten().collect())
}

pub struct Export<'a> {
    pub store: &'a dyn ChatStore,
    pub jid: &'a str,
    /// Nome exibido da conversa.
    pub name: &'a str,
    pub messages: &'a [Message],
    pub zone: &'a Zone,
    /// Unix em segundos.
    pub exported_at: i64,
    /// Exportação em `.zip`: nome de cada anexo dentro do arquivo. Sem isto, os anexos
    /// apontam para o arquivo baixado no disco.
    pub attachments: Option<&'a HashMap<MessageKey, String>>,
}

impl Export<'_> {
    /// Como [`sender_label`], mas recorre ao nome de perfil visto em outra
    /// mensagem da mesma pessoa: mensagens apagadas, por exemplo, chegam sem ele.
    fn sender(&self, book: &HashMap<&str, &str>, message: &Message) -> String {
        let label = sender_label(self.store, message);
        if label.starts_with('+')
            && let Some(name) = book.get(message.sender.as_str())
        {
            return (*name).to_owned();
        }
        label
    }

    fn name_book(&self) -> HashMap<&str, &str> {
        self.messages
            .iter()
            .filter_map(|m| {
                let name = m.sender_name.as_deref().filter(|n| !n.trim().is_empty())?;
                Some((m.sender.as_str(), name))
            })
            .collect()
    }

    /// Nome do anexo: o do `.zip` ou o do arquivo baixado.
    fn attachment_name(&self, key: &MessageKey, media: &Media) -> Option<String> {
        match self.attachments {
            Some(names) => names.get(key).cloned(),
            None => {
                let path = media.local_path.as_deref().filter(|p| p.exists())?;
                path.file_name().map(|n| n.to_string_lossy().into_owned())
            }
        }
    }

    /// Corpo da mensagem como o WhatsApp escreve no `.txt`.
    fn txt_body(&self, message: &Message) -> String {
        let mut body = match &message.content {
            MessageContent::Text(text) => text.clone(),
            MessageContent::Media(media) => {
                let mut body = match self.attachment_name(&message.key, media) {
                    Some(name) => format!("{name} (arquivo anexado)"),
                    None => "<Mídia oculta>".to_owned(),
                };
                if let Some(caption) = media.caption.as_deref().filter(|c| !c.is_empty()) {
                    body.push('\n');
                    body.push_str(caption);
                }
                body
            }
            MessageContent::Location {
                latitude,
                longitude,
                name,
            } => {
                let link =
                    format!("localização: https://maps.google.com/?q={latitude},{longitude}");
                match name {
                    Some(name) => format!("{name}\n{link}"),
                    None => link,
                }
            }
            MessageContent::ContactCard { display_name, .. } => {
                format!("{display_name}.vcf (arquivo anexado)")
            }
            MessageContent::Revoked if message.key.from_me => {
                "Você apagou esta mensagem".to_owned()
            }
            MessageContent::Revoked => "Esta mensagem foi apagada".to_owned(),
            MessageContent::System(text) => text.clone(),
            MessageContent::Unsupported(what) => format!("[{what}]"),
        };
        if message.edited {
            body.push_str(" <Mensagem editada>");
        }
        body
    }
}

pub fn to_txt(export: &Export) -> String {
    let book = export.name_book();
    let mut out = String::new();
    for message in export.messages {
        let when = export.zone.short(message.timestamp);
        let body = export.txt_body(message);
        // Avisos do sistema não têm remetente, como no export do WhatsApp.
        if matches!(message.content, MessageContent::System(_)) {
            let _ = writeln!(out, "{when} - {body}");
        } else {
            let who = export.sender(&book, message);
            let _ = writeln!(out, "{when} - {who}: {body}");
        }
    }
    out
}

#[derive(Serialize)]
struct JsonExport {
    format: &'static str,
    exported_at: String,
    chat: ChatJson,
    message_count: usize,
    messages: Vec<MessageJson>,
}

pub fn to_json(export: &Export) -> Result<String> {
    let chat = match export.store.get_chat(export.jid)? {
        Some(chat) => ChatJson::new(export.store, export.zone, &chat),
        None => anyhow::bail!("a conversa {} não existe no banco local", export.jid),
    };
    let messages = export
        .messages
        .iter()
        .map(|m| {
            let mut json = MessageJson::new(export.store, export.zone, export.name, m, true);
            // No `.zip`, o caminho é o do anexo dentro dele (relativo ao JSON).
            if let (Some(names), Some(media)) = (export.attachments, json.media.as_mut()) {
                media.local_path = names.get(&m.key).cloned();
            }
            json
        })
        .collect();
    let doc = JsonExport {
        format: "emberzap-export-v1",
        exported_at: export.zone.rfc3339(export.exported_at),
        chat,
        message_count: export.messages.len(),
        messages,
    };
    let mut text = serde_json::to_string_pretty(&doc)?;
    text.push('\n');
    Ok(text)
}

pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Texto escapado com quebras de linha preservadas.
fn html_text(text: &str) -> String {
    escape_html(text).replace('\n', "<br>")
}

/// Bytes fora do conjunto seguro de URL viram `%XX`.
fn percent_encode(raw: &str, out: &mut String) {
    for byte in raw.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
}

fn file_url(path: &Path) -> String {
    let raw = path.display().to_string().replace('\\', "/");
    let mut url = String::from(if raw.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    percent_encode(&raw, &mut url);
    url
}

fn relative_url(name: &str) -> String {
    let mut url = String::new();
    percent_encode(name, &mut url);
    url
}

fn image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

fn media_label(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Image => "Foto",
        MediaKind::Video => "Vídeo",
        MediaKind::Gif => "GIF",
        MediaKind::Audio => "Áudio",
        MediaKind::Voice => "Mensagem de voz",
        MediaKind::Document => "Documento",
        MediaKind::Sticker => "Figurinha",
    }
}

fn html_media(out: &mut String, export: &Export, key: &MessageKey, media: &Media) {
    out.push_str("<div class=\"media\">");
    let bundled = export
        .attachments
        .and_then(|names| names.get(key))
        .map(|name| relative_url(name));
    match (&bundled, media.kind) {
        // No `.zip` a foto está ao lado do HTML: mostra a própria imagem.
        (Some(url), MediaKind::Image | MediaKind::Sticker) => {
            let _ = write!(
                out,
                "<img class=\"thumb\" alt=\"{}\" src=\"{}\">",
                escape_html(media_label(media.kind)),
                escape_html(url)
            );
        }
        _ => {
            if let Some(thumb) = &media.thumbnail {
                let _ = write!(
                    out,
                    "<img class=\"thumb\" alt=\"{}\" src=\"data:{};base64,{}\">",
                    escape_html(media_label(media.kind)),
                    image_mime(thumb),
                    BASE64.encode(thumb)
                );
            }
        }
    }
    let mut label = media_label(media.kind).to_owned();
    if let Some(name) = &media.file_name {
        label = format!("{label}: {name}");
    }
    if let Some(secs) = media.duration_secs {
        label = format!("{label} ({}:{:02})", secs / 60, secs % 60);
    }
    let href = match (&bundled, export.attachments) {
        (Some(url), _) => Some(url.clone()),
        (None, Some(_)) => None,
        (None, None) => media
            .local_path
            .as_deref()
            .filter(|p| p.exists())
            .map(file_url),
    };
    match href {
        Some(href) => {
            let _ = write!(
                out,
                "<a class=\"file\" href=\"{}\">{}</a>",
                escape_html(&href),
                escape_html(&label)
            );
        }
        None => {
            let _ = write!(
                out,
                "<span class=\"file\">{} (não baixado)</span>",
                escape_html(&label)
            );
        }
    }
    out.push_str("</div>");
    if let Some(caption) = media.caption.as_deref().filter(|c| !c.is_empty()) {
        let _ = write!(out, "<div class=\"text\">{}</div>", html_text(caption));
    }
}

const CSS: &str = "\
:root{color-scheme:light dark;--bg:#efeae2;--in:#fff;--out:#d9fdd3;--fg:#111b21;--muted:#667781;--sys:#ffeecd;--quote:rgba(0,0,0,.05);--accent:#027eb5}
@media (prefers-color-scheme:dark){:root{--bg:#0b141a;--in:#202c33;--out:#005c4b;--fg:#e9edef;--muted:#8696a0;--sys:#182229;--quote:rgba(255,255,255,.07);--accent:#53bdeb}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.4 system-ui,-apple-system,'Segoe UI',Roboto,sans-serif}
header{position:sticky;top:0;background:var(--in);padding:12px 16px;border-bottom:1px solid var(--quote)}
header h1{margin:0;font-size:18px}
header p{margin:2px 0 0;color:var(--muted);font-size:13px}
main{max-width:860px;margin:0 auto;padding:12px 16px 32px;display:flex;flex-direction:column;gap:4px}
.day{align-self:center;background:var(--sys);color:var(--muted);font-size:12px;padding:4px 10px;border-radius:8px;margin:10px 0 4px}
.system{align-self:center;max-width:90%;text-align:center;background:var(--sys);color:var(--muted);font-size:13px;padding:4px 10px;border-radius:8px}
.msg{max-width:min(75%,560px);padding:6px 8px 4px;border-radius:8px;background:var(--in);box-shadow:0 1px .5px rgba(0,0,0,.13);overflow-wrap:anywhere}
.msg.me{align-self:flex-end;background:var(--out)}
.msg.them{align-self:flex-start}
.sender{font-weight:600;font-size:13px;color:var(--accent)}
.quote{border-left:4px solid var(--accent);background:var(--quote);border-radius:4px;padding:4px 8px;margin:2px 0 4px;font-size:13px;color:var(--muted)}
.thumb{display:block;max-width:100%;max-height:320px;border-radius:6px;margin-bottom:4px}
.file{font-size:13px;color:var(--muted)}
a.file{color:var(--accent)}
.revoked,.unsupported{font-style:italic;color:var(--muted)}
.meta{text-align:right;font-size:11px;color:var(--muted);margin-top:2px}
.reactions{font-size:13px;margin-top:2px}
";

pub fn to_html(export: &Export) -> String {
    let store = export.store;
    let zone = export.zone;
    let is_group = ChatKind::from_jid(export.jid) == ChatKind::Group;
    let title = escape_html(export.name);
    let book = export.name_book();

    let mut out = String::new();
    let _ = write!(
        out,
        "<!doctype html>\n<html lang=\"pt-BR\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title} — emberzap</title>\n<style>\n{CSS}</style>\n</head>\n<body>\n\
         <header><h1>{title}</h1><p>{} · {} mensagens · exportado em {}</p></header>\n<main>\n",
        escape_html(export.jid),
        export.messages.len(),
        escape_html(&zone.short(export.exported_at)),
    );

    let mut last_day = String::new();
    for message in export.messages {
        let day = zone.day(message.timestamp);
        if day != last_day {
            let _ = writeln!(out, "<div class=\"day\">{}</div>", escape_html(&day));
            last_day = day;
        }

        if let MessageContent::System(text) = &message.content {
            let _ = writeln!(out, "<div class=\"system\">{}</div>", html_text(text));
            continue;
        }

        let side = if message.key.from_me { "me" } else { "them" };
        let _ = write!(
            out,
            "<div class=\"msg {side}\" id=\"m-{}\">",
            escape_html(&message.key.id)
        );
        if is_group && !message.key.from_me {
            let _ = write!(
                out,
                "<div class=\"sender\">{}</div>",
                escape_html(&export.sender(&book, message))
            );
        }
        if let Some(quoted) = &message.quoted {
            let _ = write!(
                out,
                "<div class=\"quote\"><b>{}</b><br>{}</div>",
                escape_html(&store.display_name(&quoted.sender)),
                html_text(&quoted.preview)
            );
        }
        match &message.content {
            MessageContent::Text(text) => {
                let _ = write!(out, "<div class=\"text\">{}</div>", html_text(text));
            }
            MessageContent::Media(media) => html_media(&mut out, export, &message.key, media),
            MessageContent::Location {
                latitude,
                longitude,
                name,
            } => {
                let label = name.clone().unwrap_or_else(|| "Localização".to_owned());
                let _ = write!(
                    out,
                    "<div class=\"text\">📍 <a href=\"https://maps.google.com/?q={latitude},{longitude}\">{}</a></div>",
                    escape_html(&label)
                );
            }
            MessageContent::ContactCard { display_name, .. } => {
                let _ = write!(
                    out,
                    "<div class=\"text\">👤 {}</div>",
                    escape_html(display_name)
                );
            }
            MessageContent::Revoked => {
                let text = if message.key.from_me {
                    "Você apagou esta mensagem"
                } else {
                    "Esta mensagem foi apagada"
                };
                let _ = write!(out, "<div class=\"revoked\">🚫 {text}</div>");
            }
            MessageContent::Unsupported(what) => {
                let _ = write!(
                    out,
                    "<div class=\"unsupported\">[{}]</div>",
                    escape_html(what)
                );
            }
            MessageContent::System(_) => {}
        }
        if !message.reactions.is_empty() {
            let emojis: Vec<&str> = message.reactions.iter().map(|r| r.emoji.as_str()).collect();
            let _ = write!(
                out,
                "<div class=\"reactions\">{}</div>",
                escape_html(&emojis.join(" "))
            );
        }
        let mut meta = zone.time(message.timestamp);
        if message.edited {
            meta = format!("editada · {meta}");
        }
        if message.key.from_me {
            meta = format!("{meta} · {}", status_label(message.status));
        }
        let _ = writeln!(
            out,
            "<div class=\"meta\">{}</div></div>",
            escape_html(&meta)
        );
    }
    out.push_str("</main>\n</body>\n</html>\n");
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::testkit::{brt, contact, message, temp_path, text_message};
    use emberzap_core::{MessageStatus, Quoted, Reaction};
    use emberzap_store::SqliteChatStore;

    const GROUP: &str = "120363000000000001@g.us";
    const ANA: &str = "5511977776666@s.whatsapp.net";
    const BIA: &str = "5511955554444@s.whatsapp.net";
    // 18/11/2026 18:53 em Brasília.
    const T0: i64 = 1_795_038_780;

    fn from(sender: &str, mut m: Message) -> Message {
        m.sender = sender.to_owned();
        m
    }

    fn fixture() -> SqliteChatStore {
        let store = SqliteChatStore::open_in_memory().unwrap();
        store
            .patch_chat(
                GROUP,
                &emberzap_core::ChatPatch {
                    name: Some("Família".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        store
            .upsert_contact(&contact(ANA, Some("Ana"), None))
            .unwrap();
        let thumb = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
        let mut bia = from(
            BIA,
            text_message(
                GROUP,
                "m3",
                false,
                T0 + 120,
                "<script>alert('x')</script> & tal",
            ),
        );
        bia.sender_name = Some("Bia".into());
        let mut photo = from(
            ANA,
            message(
                GROUP,
                "m4",
                false,
                T0 + 86_400,
                MessageContent::Media(Media {
                    kind: MediaKind::Image,
                    mime: "image/jpeg".into(),
                    file_name: None,
                    size: Some(1234),
                    caption: Some("olha isso".into()),
                    duration_secs: None,
                    width: Some(800),
                    height: Some(600),
                    thumbnail: Some(thumb),
                    local_path: None,
                    opaque: vec![9, 9],
                }),
            ),
        );
        photo.reactions.push(Reaction {
            sender: BIA.into(),
            emoji: "❤️".into(),
            ts: T0 + 86_500,
        });
        let mut reply = text_message(GROUP, "m5", true, T0 + 86_460, "linda!\nsegunda linha");
        reply.quoted = Some(Quoted {
            id: "m4".into(),
            sender: ANA.into(),
            preview: "📷 Foto: olha isso".into(),
            chat: None,
        });
        reply.status = MessageStatus::Read;
        let mut edited = from(
            ANA,
            text_message(GROUP, "m6", false, T0 + 86_500, "corrigido"),
        );
        edited.edited = true;
        let messages = vec![
            from(
                GROUP,
                message(
                    GROUP,
                    "m1",
                    false,
                    T0,
                    MessageContent::System("Ana criou o grupo \"Família\"".into()),
                ),
            ),
            from(ANA, text_message(GROUP, "m2", false, T0 + 60, "Oi, gente")),
            bia,
            photo,
            reply,
            edited,
            from(
                BIA,
                message(GROUP, "m7", false, T0 + 86_520, MessageContent::Revoked),
            ),
        ];
        store.upsert_messages(&messages).unwrap();
        store
    }

    fn export<'a>(
        store: &'a SqliteChatStore,
        messages: &'a [Message],
        zone: &'a Zone,
    ) -> Export<'a> {
        Export {
            store,
            jid: GROUP,
            name: "Família",
            messages,
            zone,
            exported_at: T0 + 2 * 86_400,
            attachments: None,
        }
    }

    #[test]
    fn txt_matches_whatsapp_export_format() {
        let store = fixture();
        let messages = load_all_messages(&store, GROUP).unwrap();
        let zone = brt();
        let txt = to_txt(&export(&store, &messages, &zone));
        let expected = "\
18/11/2026 18:53 - Ana criou o grupo \"Família\"
18/11/2026 18:54 - Ana: Oi, gente
18/11/2026 18:55 - Bia: <script>alert('x')</script> & tal
19/11/2026 18:53 - Ana: <Mídia oculta>
olha isso
19/11/2026 18:54 - Você: linda!
segunda linha
19/11/2026 18:54 - Ana: corrigido <Mensagem editada>
19/11/2026 18:55 - Bia: Esta mensagem foi apagada
";
        assert_eq!(txt, expected);
    }

    #[test]
    fn txt_names_downloaded_attachments() {
        let store = fixture();
        let dir = temp_path("anexo");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("IMG-20261119-WA0001.jpg");
        std::fs::write(&file, b"x").unwrap();
        let key = MessageKey {
            chat: GROUP.into(),
            id: "m4".into(),
            from_me: false,
        };
        store.set_media_path(&key, &file).unwrap();
        let messages = load_all_messages(&store, GROUP).unwrap();
        let zone = brt();
        let txt = to_txt(&export(&store, &messages, &zone));
        assert!(
            txt.contains("- Ana: IMG-20261119-WA0001.jpg (arquivo anexado)\nolha isso\n"),
            "{txt}"
        );
        let html = to_html(&export(&store, &messages, &zone));
        assert!(html.contains("href=\"file:///"), "{html}");

        // No `.zip`, o nome do anexo dentro dele e links relativos.
        let names = HashMap::from([(key, "IMG 1.jpg".to_owned())]);
        let mut bundled = export(&store, &messages, &zone);
        bundled.attachments = Some(&names);
        assert!(to_txt(&bundled).contains("- Ana: IMG 1.jpg (arquivo anexado)"));
        let html = to_html(&bundled);
        assert!(html.contains("src=\"IMG%201.jpg\""), "{html}");
        assert!(!html.contains("file:///"), "{html}");
        let json: serde_json::Value = serde_json::from_str(&to_json(&bundled).unwrap()).unwrap();
        assert_eq!(json["messages"][3]["media"]["local_path"], "IMG 1.jpg");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn json_has_every_field() {
        let store = fixture();
        let messages = load_all_messages(&store, GROUP).unwrap();
        let zone = brt();
        let json = to_json(&export(&store, &messages, &zone)).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(doc["chat"]["jid"], GROUP);
        assert_eq!(doc["chat"]["kind"], "group");
        assert_eq!(doc["message_count"], 7);
        let msgs = doc["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 7);
        assert_eq!(msgs[0]["type"], "system");
        assert_eq!(msgs[1]["sender_display"], "Ana");
        assert_eq!(msgs[1]["datetime"], "2026-11-18T18:54:00-03:00");
        let photo = &msgs[3];
        assert_eq!(photo["type"], "media");
        assert_eq!(photo["media"]["kind"], "image");
        assert_eq!(photo["media"]["width"], 800);
        assert_eq!(
            photo["media"]["thumbnail_base64"],
            BASE64.encode([0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3])
        );
        assert_eq!(photo["media"]["opaque_base64"], BASE64.encode([9, 9]));
        assert_eq!(photo["reactions"][0]["emoji"], "❤️");
        assert_eq!(msgs[4]["from_me"], true);
        assert_eq!(msgs[4]["status"], "read");
        assert_eq!(msgs[4]["quoted"]["id"], "m4");
        assert_eq!(msgs[5]["edited"], true);
        assert_eq!(msgs[6]["type"], "revoked");
    }

    #[test]
    fn html_escapes_and_embeds_thumbnails() {
        let store = fixture();
        let messages = load_all_messages(&store, GROUP).unwrap();
        let zone = brt();
        let html = to_html(&export(&store, &messages, &zone));
        assert!(!html.contains("<script>"), "{html}");
        assert!(
            html.contains("&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt; &amp; tal"),
            "{html}"
        );
        assert!(
            html.contains("src=\"data:image/jpeg;base64,/9j/4AECAw==\""),
            "{html}"
        );
        assert!(html.contains("linda!<br>segunda linha"));
        assert!(html.contains("class=\"msg me\""));
        assert!(html.contains("<div class=\"sender\">Bia</div>"));
        assert!(html.contains("<div class=\"day\">19/11/2026</div>"));
        assert!(html.contains("Ana criou o grupo &quot;Família&quot;"));
        assert!(html.starts_with("<!doctype html>"));
    }

    #[test]
    fn load_all_pages_through_long_chats() {
        let store = SqliteChatStore::open_in_memory().unwrap();
        let many: Vec<Message> = (0..1203)
            .map(|i| text_message(ANA, &format!("id{i:04}"), false, T0 + i, &format!("n{i}")))
            .collect();
        store.upsert_messages(&many).unwrap();
        let all = load_all_messages(&store, ANA).unwrap();
        assert_eq!(all.len(), 1203);
        assert_eq!(all[0].key.id, "id0000");
        assert_eq!(all[1202].key.id, "id1202");
    }

    #[test]
    fn file_url_encodes_spaces() {
        let url = file_url(&PathBuf::from("C:\\Users\\Hi ago\\a#b.jpg"));
        assert_eq!(url, "file:///C:/Users/Hi%20ago/a%23b.jpg");
    }
}
