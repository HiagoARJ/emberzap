//! Janela mínima só com o painel de conversa, sobre um armazenamento em
//! memória com mensagens de todos os tipos e um "backend" que ecoa comandos.
//!
//! `cargo run -p emberzap-ui --example conversation`
//! F2 alterna entre o grupo e a conversa direta.
//!
//! Para conferir o layout sem mexer no mouse/teclado: `EMBERZAP_CHAT=direta`
//! abre a conversa direta, `EMBERZAP_THEME=claro` usa o tema claro e
//! `EMBERZAP_SHOT=arquivo.png` salva uma captura da janela depois de alguns
//! quadros e fecha.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use eframe::egui;
use emberzap_core::{
    Chat, ChatActivity, ChatKind, ChatPatch, ChatStore, Command, CommandReceiver, CommandSender,
    Contact, Event, Media, MediaKind, Message, MessageContent, MessageKey, MessageStatus, Quoted,
    Reaction,
};
use emberzap_ui::conversation::ConversationView;
use emberzap_ui::env::Env;
use emberzap_ui::theme::Theme;

const ME: &str = "5511900000000@s.whatsapp.net";
const GROUP: &str = "120363000000000001@g.us";
const ANA: &str = "5511911111111@s.whatsapp.net";
const BRUNO: &str = "5511922222222@s.whatsapp.net";
const CARLA: &str = "5511933333333@s.whatsapp.net";
const DIEGO: &str = "5521944444444@s.whatsapp.net";

fn main() -> eframe::Result<()> {
    let store = Arc::new(MemStore::default());
    let files = std::env::temp_dir().join("emberzap-example");
    let _ = std::fs::create_dir_all(&files);
    seed(&store, &files);

    let (commands, rx) = CommandSender::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let ctx_slot: Arc<Mutex<Option<egui::Context>>> = Arc::default();
    spawn_backend(
        Arc::clone(&store),
        rx,
        event_tx,
        Arc::clone(&ctx_slot),
        files,
    );

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("emberzap — conversa")
            .with_inner_size([880.0, 760.0])
            .with_position([40.0, 40.0]),
        ..Default::default()
    };
    eframe::run_native(
        "emberzap-conversation-example",
        options,
        Box::new(move |cc| {
            if let Ok(mut slot) = ctx_slot.lock() {
                *slot = Some(cc.egui_ctx.clone());
            }
            install_fonts(&cc.egui_ctx);
            let light = std::env::var("EMBERZAP_THEME").as_deref() == Ok("claro");
            let (theme, egui_theme) = if light {
                (Theme::light(), egui::Theme::Light)
            } else {
                (Theme::dark(), egui::Theme::Dark)
            };
            cc.egui_ctx.set_theme(egui_theme);
            cc.egui_ctx.set_visuals_of(egui_theme, visuals(&theme));
            let env = Env {
                store: store.clone(),
                commands,
                theme,
            };
            let mut view = ConversationView::new();
            let current = match std::env::var("EMBERZAP_CHAT").as_deref() {
                Ok("direta") => ANA,
                _ => GROUP,
            };
            if let Ok(Some(chat)) = env.store.get_chat(current) {
                view.open(&env, &chat);
            }
            Ok(Box::new(ExampleApp {
                env,
                view,
                events: event_rx,
                current,
                frames: 0,
                shot: std::env::var_os("EMBERZAP_SHOT").map(PathBuf::from),
                shot_saved: Arc::default(),
            }))
        }),
    )
}

struct ExampleApp {
    env: Env,
    view: ConversationView,
    events: Receiver<Event>,
    current: &'static str,
    frames: u32,
    shot: Option<PathBuf>,
    shot_saved: Arc<std::sync::atomic::AtomicBool>,
}

impl eframe::App for ExampleApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.events.try_recv() {
            self.view.on_event(&self.env, &event);
        }
        if ui.input(|i| i.key_pressed(egui::Key::F2)) {
            self.current = if self.current == GROUP { ANA } else { GROUP };
            if let Ok(Some(chat)) = self.env.store.get_chat(self.current) {
                self.view.open(&self.env, &chat);
            }
        }
        self.capture(ui.ctx());
        let theme = self.env.theme.clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme.chat_background))
            .show(ui, |ui| self.view.show(ui, &self.env));
    }
}

impl ExampleApp {
    fn capture(&mut self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        let Some(path) = self.shot.clone() else {
            return;
        };
        self.frames += 1;
        if self.shot_saved.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        ctx.request_repaint();
        if self.frames == 90 {
            let saved = Arc::clone(&self.shot_saved);
            let repaint = ctx.clone();
            ctx.request_screenshot(move |image| {
                let [w, h] = image.size;
                let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                if let Some(buffer) = image::RgbaImage::from_raw(w as u32, h as u32, bytes)
                    && let Err(err) = buffer.save(&path)
                {
                    eprintln!("falha ao salvar captura: {err}");
                }
                saved.store(true, Ordering::SeqCst);
                repaint.request_repaint();
            });
        }
    }
}

fn visuals(theme: &Theme) -> egui::Visuals {
    let mut v = if theme.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = theme.panel;
    v.window_fill = theme.surface;
    v.extreme_bg_color = theme.surface;
    v.text_edit_bg_color = Some(theme.surface);
    v.hyperlink_color = theme.link;
    v.selection.bg_fill = theme.accent.gamma_multiply(0.45);
    v.widgets.inactive.weak_bg_fill = theme.surface_hover;
    v.widgets.hovered.weak_bg_fill = theme.surface_selected;
    v
}

fn install_fonts(ctx: &egui::Context) {
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
        .join("Fonts");
    let mut defs = egui::FontDefinitions::default();
    let mut load = |name: &str, file: &str| -> bool {
        match std::fs::read(dir.join(file)) {
            Ok(bytes) => {
                defs.font_data
                    .insert(name.to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
                true
            }
            Err(_) => false,
        }
    };
    let regular = load("Segoe UI", "segoeui.ttf");
    let semibold = load("Segoe UI Semibold", "seguisb.ttf");
    let emoji = load("Segoe UI Emoji", "seguiemj.ttf");
    let symbol = load("Segoe UI Symbol", "seguisym.ttf");
    let defaults = defs
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut proportional = Vec::new();
    for (ok, name) in [
        (regular, "Segoe UI"),
        (emoji, "Segoe UI Emoji"),
        (symbol, "Segoe UI Symbol"),
    ] {
        if ok {
            proportional.push(name.to_owned());
        }
    }
    proportional.extend(defaults);
    defs.families
        .insert(egui::FontFamily::Proportional, proportional.clone());
    let mut bold = Vec::new();
    if semibold {
        bold.push("Segoe UI Semibold".to_owned());
    }
    bold.extend(proportional);
    defs.families
        .insert(egui::FontFamily::Name("semibold".into()), bold);
    if let Some(mono) = defs.families.get_mut(&egui::FontFamily::Monospace)
        && emoji
    {
        mono.push("Segoe UI Emoji".to_owned());
    }
    ctx.set_fonts(defs);
}

// ---------------------------------------------------------------------------
// Armazenamento em memória

#[derive(Default)]
struct MemStore {
    chats: Mutex<HashMap<String, Chat>>,
    messages: Mutex<HashMap<String, Vec<Message>>>,
    contacts: Mutex<HashMap<String, Contact>>,
}

fn poisoned() -> anyhow::Error {
    anyhow::anyhow!("mutex envenenado")
}

impl MemStore {
    fn with_message(&self, key: &MessageKey, f: impl FnOnce(&mut Message)) -> Result<()> {
        let mut all = self.messages.lock().map_err(|_| poisoned())?;
        if let Some(message) = all
            .get_mut(&key.chat)
            .and_then(|list| list.iter_mut().find(|m| m.key == *key))
        {
            f(message);
        }
        Ok(())
    }
}

impl ChatStore for MemStore {
    fn patch_chat(&self, jid: &str, patch: &ChatPatch) -> Result<()> {
        let mut chats = self.chats.lock().map_err(|_| poisoned())?;
        let chat = chats.entry(jid.to_owned()).or_insert_with(|| Chat {
            jid: jid.to_owned(),
            kind: ChatKind::from_jid(jid),
            name: None,
            last_ts: 0,
            last_preview: None,
            unread: 0,
            archived: false,
            pinned: false,
            muted_until: None,
        });
        if let Some(name) = &patch.name {
            chat.name = Some(name.clone());
        }
        if let Some(unread) = patch.unread {
            chat.unread = unread;
        }
        Ok(())
    }

    fn get_chat(&self, jid: &str) -> Result<Option<Chat>> {
        Ok(self.chats.lock().map_err(|_| poisoned())?.get(jid).cloned())
    }

    fn list_chats(&self) -> Result<Vec<Chat>> {
        let mut chats: Vec<Chat> = self
            .chats
            .lock()
            .map_err(|_| poisoned())?
            .values()
            .cloned()
            .collect();
        chats.sort_by_key(|c| std::cmp::Reverse(c.last_ts));
        Ok(chats)
    }

    fn add_unread(&self, _jid: &str, _count: u32) -> Result<()> {
        Ok(())
    }

    fn delete_chat(&self, jid: &str) -> Result<()> {
        self.chats.lock().map_err(|_| poisoned())?.remove(jid);
        Ok(())
    }

    fn upsert_message(&self, message: &Message) -> Result<bool> {
        self.patch_chat(&message.key.chat, &ChatPatch::default())?;
        let mut all = self.messages.lock().map_err(|_| poisoned())?;
        let list = all.entry(message.key.chat.clone()).or_default();
        let new = match list.iter_mut().find(|m| m.key == message.key) {
            Some(existing) => {
                let reactions = std::mem::take(&mut existing.reactions);
                *existing = message.clone();
                existing.reactions = reactions;
                false
            }
            None => {
                list.push(message.clone());
                true
            }
        };
        list.sort_by_key(|m| m.timestamp);
        drop(all);
        if let Some(chat) = self
            .chats
            .lock()
            .map_err(|_| poisoned())?
            .get_mut(&message.key.chat)
            && message.timestamp >= chat.last_ts
        {
            chat.last_ts = message.timestamp;
            chat.last_preview = Some(message.content.preview());
        }
        Ok(new)
    }

    fn upsert_messages(&self, messages: &[Message]) -> Result<usize> {
        let mut count = 0;
        for message in messages {
            if self.upsert_message(message)? {
                count += 1;
            }
        }
        Ok(count)
    }

    fn get_message(&self, key: &MessageKey) -> Result<Option<Message>> {
        let all = self.messages.lock().map_err(|_| poisoned())?;
        Ok(all
            .get(&key.chat)
            .and_then(|list| list.iter().find(|m| m.key == *key))
            .cloned())
    }

    fn list_messages(
        &self,
        chat: &str,
        before: Option<&MessageKey>,
        limit: usize,
    ) -> Result<Vec<Message>> {
        let all = self.messages.lock().map_err(|_| poisoned())?;
        let Some(list) = all.get(chat) else {
            return Ok(Vec::new());
        };
        let end = match before {
            Some(key) => list.iter().position(|m| m.key == *key).unwrap_or(0),
            None => list.len(),
        };
        let start = end.saturating_sub(limit);
        Ok(list[start..end].to_vec())
    }

    fn set_message_status(&self, key: &MessageKey, status: MessageStatus) -> Result<()> {
        self.with_message(key, |m| {
            if status > m.status
                || (m.status == MessageStatus::Pending && status == MessageStatus::Failed)
            {
                m.status = status;
            }
        })
    }

    fn set_message_content(
        &self,
        key: &MessageKey,
        content: &MessageContent,
        edited: bool,
    ) -> Result<()> {
        self.with_message(key, |m| {
            m.content = content.clone();
            m.edited = edited;
        })
    }

    fn set_media_path(&self, key: &MessageKey, path: &Path) -> Result<()> {
        self.with_message(key, |m| {
            if let MessageContent::Media(media) = &mut m.content {
                media.local_path = Some(path.to_path_buf());
            }
        })
    }

    fn set_reaction(
        &self,
        key: &MessageKey,
        sender: &str,
        emoji: Option<&str>,
        ts: i64,
    ) -> Result<()> {
        self.with_message(key, |m| {
            m.reactions.retain(|r| r.sender != sender);
            if let Some(emoji) = emoji {
                m.reactions.push(Reaction {
                    sender: sender.to_owned(),
                    emoji: emoji.to_owned(),
                    ts,
                });
            }
        })
    }

    fn upsert_contact(&self, contact: &Contact) -> Result<()> {
        self.contacts
            .lock()
            .map_err(|_| poisoned())?
            .insert(contact.jid.clone(), contact.clone());
        Ok(())
    }

    fn get_contact(&self, jid: &str) -> Result<Option<Contact>> {
        Ok(self
            .contacts
            .lock()
            .map_err(|_| poisoned())?
            .get(jid)
            .cloned())
    }

    fn list_contacts(&self) -> Result<Vec<Contact>> {
        Ok(self
            .contacts
            .lock()
            .map_err(|_| poisoned())?
            .values()
            .cloned()
            .collect())
    }
}

// ---------------------------------------------------------------------------
// Dados de exemplo

fn now() -> i64 {
    chrono::Local::now().timestamp()
}

struct Seq(u32);

impl Seq {
    fn next(&mut self) -> String {
        self.0 += 1;
        format!("MSG{:05}", self.0)
    }
}

fn message(chat: &str, id: String, sender: &str, ts: i64, content: MessageContent) -> Message {
    let from_me = sender == ME;
    Message {
        key: MessageKey {
            chat: chat.to_owned(),
            id,
            from_me,
        },
        sender: sender.to_owned(),
        sender_name: None,
        timestamp: ts,
        content,
        status: if from_me {
            MessageStatus::Read
        } else {
            MessageStatus::Delivered
        },
        quoted: None,
        reactions: Vec::new(),
        edited: false,
    }
}

fn text(t: &str) -> MessageContent {
    MessageContent::Text(t.to_owned())
}

fn jpeg(width: u32, height: u32, tint: [u8; 3]) -> Vec<u8> {
    let image = image::RgbImage::from_fn(width, height, |x, y| {
        let fx = x as f32 / width as f32;
        let fy = y as f32 / height as f32;
        let wave = ((fx * 9.0).sin() * (fy * 7.0).cos() * 0.5 + 0.5) * 70.0;
        image::Rgb([
            (tint[0] as f32 * (1.0 - fy) + wave) as u8,
            (tint[1] as f32 * fx + wave * 0.5) as u8,
            (tint[2] as f32 * (1.0 - fx * 0.5)) as u8,
        ])
    });
    let mut out = Cursor::new(Vec::new());
    let _ = image::DynamicImage::ImageRgb8(image).write_to(&mut out, image::ImageFormat::Jpeg);
    out.into_inner()
}

fn sticker_png(path: &Path) {
    let image = image::RgbaImage::from_fn(256, 256, |x, y| {
        let dx = x as f32 - 128.0;
        let dy = y as f32 - 128.0;
        let d = (dx * dx + dy * dy).sqrt();
        if d < 110.0 {
            let eye = ((dx + 40.0).powi(2) + (dy + 30.0).powi(2)).sqrt() < 14.0
                || ((dx - 40.0).powi(2) + (dy + 30.0).powi(2)).sqrt() < 14.0;
            let smile = d > 55.0 && d < 68.0 && dy > 10.0;
            if eye || smile {
                image::Rgba([60, 40, 20, 255])
            } else {
                image::Rgba([255, 204, 77, 255])
            }
        } else {
            image::Rgba([0, 0, 0, 0])
        }
    });
    let _ = image.save(path);
}

fn media(kind: MediaKind, mime: &str) -> Media {
    Media {
        kind,
        mime: mime.to_owned(),
        file_name: None,
        size: None,
        caption: None,
        duration_secs: None,
        width: None,
        height: None,
        thumbnail: None,
        local_path: None,
        opaque: Vec::new(),
    }
}

fn seed(store: &MemStore, files: &Path) {
    let contacts = [
        (ANA, "Ana Souza"),
        (BRUNO, "Bruno Lima"),
        (CARLA, "Carla Mendes"),
    ];
    for (jid, name) in contacts {
        let _ = store.upsert_contact(&Contact {
            jid: jid.to_owned(),
            name: Some(name.to_owned()),
            push_name: None,
            avatar_path: None,
        });
    }
    let _ = store.patch_chat(
        GROUP,
        &ChatPatch {
            name: Some("Família 🏡".to_owned()),
            ..Default::default()
        },
    );
    let _ = store.patch_chat(ANA, &ChatPatch::default());

    let mut seq = Seq(0);
    let day = 86_400;
    let t0 = now();
    let mut list = Vec::new();

    // Histórico antigo para testar a paginação.
    for i in 0..180 {
        let sender = [ANA, BRUNO, CARLA, ME][i % 4];
        let ts = t0 - 12 * day + i as i64 * 1800;
        list.push(message(
            GROUP,
            seq.next(),
            sender,
            ts,
            text(&format!("Mensagem antiga nº {}", i + 1)),
        ));
    }

    let three = t0 - 3 * day;
    let mut m = message(
        GROUP,
        seq.next(),
        "",
        three,
        MessageContent::System("Ana Souza criou o grupo \"Família 🏡\"".into()),
    );
    m.sender = ANA.to_owned();
    list.push(m);
    list.push(message(
        GROUP,
        seq.next(),
        ANA,
        three + 60,
        text("Bem-vindos ao grupo! 🎉"),
    ));
    let mut welcome = message(
        GROUP,
        seq.next(),
        DIEGO,
        three + 120,
        text("Oi gente, sou o Diego, primo da Carla 👋"),
    );
    welcome.sender_name = Some("Diego R.".into());
    list.push(welcome);

    let y = t0 - day;
    list.push(message(
        GROUP,
        seq.next(),
        BRUNO,
        y,
        text("Alguém viu o *resultado* do jogo ontem? Foi _inacreditável_, ~3 a 0~ 3 a 1 no fim."),
    ));
    let mut img = media(MediaKind::Image, "image/jpeg");
    img.thumbnail = Some(jpeg(64, 48, [40, 120, 200]));
    img.width = Some(1600);
    img.height = Some(1200);
    img.size = Some(1_850_000);
    list.push(message(
        GROUP,
        seq.next(),
        CARLA,
        y + 300,
        MessageContent::Media(img),
    ));

    let full = files.join("praia.jpg");
    let _ = std::fs::write(&full, jpeg(1200, 800, [220, 140, 60]));
    let mut img2 = media(MediaKind::Image, "image/jpeg");
    img2.thumbnail = Some(jpeg(48, 32, [220, 140, 60]));
    img2.width = Some(1200);
    img2.height = Some(800);
    img2.caption = Some("Fim de tarde na praia 🌅 olha que *céu*".into());
    img2.local_path = Some(full);
    let mut beach = message(GROUP, seq.next(), ME, y + 600, MessageContent::Media(img2));
    beach.reactions = vec![
        Reaction {
            sender: ANA.into(),
            emoji: "❤️".into(),
            ts: y + 700,
        },
        Reaction {
            sender: BRUNO.into(),
            emoji: "❤️".into(),
            ts: y + 710,
        },
        Reaction {
            sender: CARLA.into(),
            emoji: "😮".into(),
            ts: y + 720,
        },
    ];
    list.push(beach);

    let mut video = media(MediaKind::Video, "video/mp4");
    video.thumbnail = Some(jpeg(36, 64, [90, 60, 160]));
    video.width = Some(720);
    video.height = Some(1280);
    video.duration_secs = Some(42);
    video.size = Some(8_400_000);
    list.push(message(
        GROUP,
        seq.next(),
        ANA,
        y + 900,
        MessageContent::Media(video),
    ));

    let mut doc = media(MediaKind::Document, "application/pdf");
    doc.file_name = Some("Orçamento reforma cozinha 2026.pdf".into());
    doc.size = Some(482_000);
    list.push(message(
        GROUP,
        seq.next(),
        BRUNO,
        y + 1200,
        MessageContent::Media(doc),
    ));

    let mut voice = media(MediaKind::Voice, "audio/ogg; codecs=opus");
    voice.duration_secs = Some(17);
    voice.size = Some(28_000);
    list.push(message(
        GROUP,
        seq.next(),
        CARLA,
        y + 1500,
        MessageContent::Media(voice),
    ));

    // Hoje
    let t = t0 - 3 * 3600;
    let question = seq.next();
    list.push(message(GROUP, question.clone(), ANA, t, text("Que horas vai ser o almoço de domingo? Preciso avisar a tia Lúcia, que vai trazer a sobremesa e quer chegar cedo para ajudar na cozinha.")));
    let mut answer = message(
        GROUP,
        seq.next(),
        ME,
        t + 120,
        text(
            "Meio-dia! Endereço no mapa: https://www.google.com/maps e cardápio em www.exemplo.com.br/cardapio_domingo.",
        ),
    );
    answer.quoted = Some(Quoted {
        id: question,
        sender: ANA.into(),
        preview: "Que horas vai ser o almoço de domingo? Preciso avisar a tia Lúcia, que vai trazer a sobremesa…".into(),
        chat: None,
    });
    answer.edited = true;
    answer.reactions = vec![Reaction {
        sender: ANA.into(),
        emoji: "👍".into(),
        ts: t + 200,
    }];
    list.push(answer);
    list.push(message(GROUP, seq.next(), BRUNO, t + 300, text("😂")));
    list.push(message(
        GROUP,
        seq.next(),
        BRUNO,
        t + 310,
        text("Trago o `carvão` e o gelo ```sem falta```"),
    ));
    list.push(message(
        GROUP,
        seq.next(),
        CARLA,
        t + 400,
        MessageContent::Revoked,
    ));
    list.push(message(
        GROUP,
        seq.next(),
        CARLA,
        t + 420,
        MessageContent::Location {
            latitude: -23.561_684,
            longitude: -46.655_981,
            name: Some("Av. Paulista, 1578".into()),
        },
    ));
    list.push(message(
        GROUP,
        seq.next(),
        ANA,
        t + 500,
        MessageContent::ContactCard {
            display_name: "Tia Lúcia".into(),
            vcard: "BEGIN:VCARD\nFN:Tia Lúcia\nEND:VCARD".into(),
        },
    ));
    list.push(message(
        GROUP,
        seq.next(),
        DIEGO,
        t + 560,
        MessageContent::Unsupported("enquete".into()),
    ));

    let sticker_path = files.join("sticker.png");
    sticker_png(&sticker_path);
    let mut sticker = media(MediaKind::Sticker, "image/webp");
    sticker.width = Some(256);
    sticker.height = Some(256);
    sticker.local_path = Some(sticker_path);
    list.push(message(
        GROUP,
        seq.next(),
        ANA,
        t + 600,
        MessageContent::Media(sticker),
    ));

    let notes = files.join("lista de compras.txt");
    let _ = std::fs::write(&notes, "arroz\nfeijão\ncarvão\ngelo\n");
    let mut doc2 = media(MediaKind::Document, "text/plain");
    doc2.file_name = Some("lista de compras.txt".into());
    doc2.size = Some(26);
    doc2.local_path = Some(notes);
    list.push(message(
        GROUP,
        seq.next(),
        ME,
        t + 700,
        MessageContent::Media(doc2),
    ));

    let mut gif = media(MediaKind::Gif, "video/mp4");
    gif.thumbnail = Some(jpeg(60, 40, [30, 180, 120]));
    gif.width = Some(480);
    gif.height = Some(320);
    list.push(message(
        GROUP,
        seq.next(),
        BRUNO,
        t + 800,
        MessageContent::Media(gif),
    ));

    let mut pending = message(
        GROUP,
        seq.next(),
        ME,
        t + 900,
        text("Essa ainda está saindo…"),
    );
    pending.status = MessageStatus::Pending;
    list.push(pending);
    let mut failed = message(
        GROUP,
        seq.next(),
        ME,
        t + 910,
        text("Essa falhou ao enviar"),
    );
    failed.status = MessageStatus::Failed;
    list.push(failed);
    let mut delivered = message(
        GROUP,
        seq.next(),
        ME,
        t + 920,
        text(
            "E essa foi entregue, mas ninguém leu ainda. Um texto um pouco mais comprido para ver a quebra de linha funcionando direitinho dentro da bolha, com a hora no canto.",
        ),
    );
    delivered.status = MessageStatus::Delivered;
    list.push(delivered);

    // Conversa direta
    let d = t0 - 2 * 3600;
    list.push(message(ANA, seq.next(), ANA, d, text("Oi! Tudo bem? 😊")));
    list.push(message(
        ANA,
        seq.next(),
        ME,
        d + 60,
        text("Tudo ótimo, e você?"),
    ));
    list.push(message(
        ANA,
        seq.next(),
        ANA,
        d + 120,
        text("Bem também! Me manda aquele *documento* depois?"),
    ));

    let _ = store.upsert_messages(&list);
}

// ---------------------------------------------------------------------------
// Backend de mentira

fn spawn_backend(
    store: Arc<MemStore>,
    mut rx: CommandReceiver,
    events: Sender<Event>,
    ctx: Arc<Mutex<Option<egui::Context>>>,
    files: PathBuf,
) {
    let emit = move |event: Event| {
        let _ = events.send(event);
        if let Ok(slot) = ctx.lock()
            && let Some(ctx) = slot.as_ref()
        {
            ctx.request_repaint();
        }
    };
    let emit = Arc::new(emit);
    std::thread::spawn(move || {
        let mut counter = 0u32;
        while let Some(command) = rx.blocking_recv() {
            println!("comando: {command:?}");
            match command {
                Command::SendText { chat, text, quoted } => {
                    counter += 1;
                    let mut msg = message(
                        &chat,
                        format!("OUT{counter:04}"),
                        ME,
                        now(),
                        MessageContent::Text(text.clone()),
                    );
                    msg.status = MessageStatus::Pending;
                    if let Some(key) = quoted
                        && let Ok(Some(original)) = store.get_message(&key)
                    {
                        msg.quoted = Some(Quoted {
                            id: key.id,
                            sender: original.sender,
                            preview: original.content.preview(),
                            chat: None,
                        });
                    }
                    send_and_progress(&store, &emit, msg);
                    if chat == ANA {
                        let store = Arc::clone(&store);
                        let emit = Arc::clone(&emit);
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(1200));
                            emit(Event::Activity {
                                chat: ANA.into(),
                                participant: ANA.into(),
                                activity: ChatActivity::Typing,
                            });
                            std::thread::sleep(Duration::from_secs(3));
                            let reply = message(
                                ANA,
                                format!("IN{}", now()),
                                ANA,
                                now(),
                                MessageContent::Text(format!("Recebi: “{text}”")),
                            );
                            let _ = store.upsert_message(&reply);
                            emit(Event::Activity {
                                chat: ANA.into(),
                                participant: ANA.into(),
                                activity: ChatActivity::Idle,
                            });
                            emit(Event::MessagesChanged { chat: ANA.into() });
                        });
                    }
                }
                Command::SendMedia {
                    chat,
                    path,
                    kind,
                    caption,
                } => {
                    counter += 1;
                    let mut m = media(kind, "application/octet-stream");
                    m.file_name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                    m.size = std::fs::metadata(&path).ok().map(|meta| meta.len());
                    m.caption = caption;
                    m.local_path = Some(path);
                    let mut msg = message(
                        &chat,
                        format!("OUT{counter:04}"),
                        ME,
                        now(),
                        MessageContent::Media(m),
                    );
                    msg.status = MessageStatus::Pending;
                    send_and_progress(&store, &emit, msg);
                }
                Command::DownloadMedia { key } => {
                    let store = Arc::clone(&store);
                    let emit = Arc::clone(&emit);
                    let files = files.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(1500));
                        let Ok(Some(msg)) = store.get_message(&key) else {
                            return;
                        };
                        let MessageContent::Media(media) = &msg.content else {
                            return;
                        };
                        let path = match media.kind {
                            MediaKind::Image => {
                                let path = files.join(format!("{}.jpg", key.id));
                                let _ = std::fs::write(&path, jpeg(1600, 1200, [40, 120, 200]));
                                path
                            }
                            _ => {
                                let name = media
                                    .file_name
                                    .clone()
                                    .unwrap_or_else(|| format!("{}.bin", key.id));
                                let path = files.join(name);
                                let _ = std::fs::write(&path, b"conteudo de exemplo");
                                path
                            }
                        };
                        let _ = store.set_media_path(&key, &path);
                        emit(Event::MediaDownloaded {
                            key: key.clone(),
                            path,
                        });
                        emit(Event::MessagesChanged { chat: key.chat });
                    });
                }
                Command::React { key, emoji } => {
                    let emoji = (!emoji.is_empty()).then_some(emoji);
                    let _ = store.set_reaction(&key, ME, emoji.as_deref(), now());
                    emit(Event::MessagesChanged { chat: key.chat });
                }
                Command::Edit { key, text } => {
                    let _ = store.set_message_content(&key, &MessageContent::Text(text), true);
                    emit(Event::MessagesChanged { chat: key.chat });
                }
                Command::Revoke { key } => {
                    let _ = store.set_message_content(&key, &MessageContent::Revoked, false);
                    emit(Event::MessagesChanged { chat: key.chat });
                }
                Command::SubscribePresence { jid } => {
                    emit(Event::Presence {
                        jid: jid.clone(),
                        online: false,
                        last_seen: Some(now() - 50 * 60),
                    });
                    let emit = Arc::clone(&emit);
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(4));
                        emit(Event::Presence {
                            jid,
                            online: true,
                            last_seen: None,
                        });
                    });
                }
                Command::Shutdown => break,
                _ => {}
            }
        }
    });
}

fn send_and_progress(
    store: &Arc<MemStore>,
    emit: &Arc<impl Fn(Event) + Send + Sync + 'static>,
    msg: Message,
) {
    let _ = store.upsert_message(&msg);
    emit(Event::MessagesChanged {
        chat: msg.key.chat.clone(),
    });
    let store = Arc::clone(store);
    let emit = Arc::clone(emit);
    std::thread::spawn(move || {
        for (delay, status) in [
            (400, MessageStatus::Sent),
            (900, MessageStatus::Delivered),
            (1500, MessageStatus::Read),
        ] {
            std::thread::sleep(Duration::from_millis(delay));
            let _ = store.set_message_status(&msg.key, status);
            emit(Event::MessagesChanged {
                chat: msg.key.chat.clone(),
            });
        }
    });
}
