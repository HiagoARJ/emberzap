//! Painel da conversa aberta: cabeçalho, mensagens e compositor.

mod bubble;
mod composer;
mod format;
mod icons;
mod labels;
mod media;
mod rows;

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use egui::{
    Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Id, Margin, Modal, Panel,
    RichText, ScrollArea, Sense, Stroke, Ui, Vec2, pos2, vec2,
};
use ferrozap_core::{
    Chat, ChatActivity, ChatKind, CommandSender, Event, Jid, Message, MessageContent, MessageKey,
    jid_user,
};

use crate::env::Env;
use crate::theme::Theme;
use composer::{Composer, Draft, ReplyTo};
use format::Span;
use labels::ReactionGroup;
use media::{Source, Texture, TextureCache};
use rows::Row;

/// Mensagens por página, tanto na abertura quanto ao rolar para cima.
const PAGE: usize = 60;
/// Sem novidade nesse tempo, "digitando…" some do cabeçalho.
const ACTIVITY_TTL: Duration = Duration::from_secs(10);
/// Sem `MediaDownloaded` nesse tempo, o botão de baixar volta.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);
/// Distância do topo (em pontos) que dispara a carga da página anterior.
const LOAD_OLDER_MARGIN: f32 = 600.0;
/// Linhas fora da tela, até essa distância, continuam sendo desenhadas.
const OVERSCAN: f32 = 500.0;
const HIGHLIGHT: Duration = Duration::from_millis(1600);

pub struct ConversationView {
    open: Option<OpenChat>,
    drafts: HashMap<Jid, Draft>,
    composer: Composer,
    textures: TextureCache,
    viewer: Option<PathBuf>,
    confirm_revoke: Option<MessageKey>,
}

/// Mensagem já preparada para desenhar (texto analisado, nomes resolvidos).
pub(crate) struct Item {
    pub msg: Message,
    pub spans: Vec<Span>,
    /// Faixas de caracteres (não bytes) de `spans` que são links.
    pub links: Vec<(Range<usize>, String)>,
    pub muted: bool,
    pub big_emoji: bool,
    pub sender_name: String,
    pub reactions: Vec<ReactionGroup>,
    pub quote: Option<QuoteView>,
}

pub(crate) struct QuoteView {
    pub id: String,
    pub sender: Jid,
    pub own: bool,
    pub name: String,
    pub preview: String,
}

/// O que a interação com uma bolha pediu; aplicado depois de desenhar a lista.
pub(crate) enum Action {
    Reply(String),
    React { key: MessageKey, emoji: String },
    Copy(String),
    Edit(String),
    AskRevoke(MessageKey),
    Download(MessageKey),
    View(PathBuf),
    OpenFile(PathBuf),
    OpenUrl(String),
    JumpTo(String),
}

/// Contexto emprestado para desenhar as bolhas de um quadro.
pub(crate) struct Cx<'a> {
    pub theme: &'a Theme,
    pub kind: ChatKind,
    pub bold: FontFamily,
    pub textures: &'a mut TextureCache,
    pub downloading: &'a HashMap<String, Instant>,
    pub own_jid: Option<&'a str>,
    pub names: &'a HashMap<Jid, String>,
    pub actions: &'a mut Vec<Action>,
    pub highlight: Option<(&'a str, f32)>,
    pub side_pad: f32,
}

struct OpenChat {
    chat: Chat,
    title: String,
    commands: CommandSender,
    items: Vec<Item>,
    rows: Vec<Row>,
    /// Altura medida de cada linha no último quadro; 0 = ainda não medida.
    heights: Vec<f32>,
    heights_width: f32,
    day: NaiveDate,
    has_more: bool,
    own_jid: Option<Jid>,
    names: HashMap<Jid, String>,
    activity: HashMap<Jid, (ChatActivity, Instant)>,
    presence: Option<(bool, Option<i64>)>,
    downloading: HashMap<String, Instant>,
    scroll: ScrollState,
    unseen: usize,
    highlight: Option<(String, Instant)>,
    jump_to: Option<String>,
}

#[derive(Default)]
struct ScrollState {
    /// Ir para o fim no próximo quadro.
    to_bottom: bool,
    /// Rolar para o fim quando a próxima recarga trouxer mensagens nossas.
    bottom_on_reload: bool,
    at_bottom: bool,
    /// Altura do conteúdo e deslocamento quando a página anterior foi pedida.
    preserve: Option<(f32, f32)>,
    /// Deslocamento a aplicar no próximo passe.
    set_offset: Option<f32>,
}

impl Default for ConversationView {
    fn default() -> Self {
        Self::new()
    }
}

impl ConversationView {
    pub fn new() -> Self {
        Self {
            open: None,
            drafts: HashMap::new(),
            composer: Composer::new(),
            textures: TextureCache::new(),
            viewer: None,
            confirm_revoke: None,
        }
    }

    /// Troca de conversa: guarda o rascunho da anterior e carrega as últimas
    /// mensagens da nova, rolando para o fim.
    pub fn open(&mut self, env: &Env, chat: &Chat) {
        if self
            .open
            .as_ref()
            .is_some_and(|open| open.chat.jid == chat.jid)
        {
            if let Some(open) = &mut self.open {
                open.chat = chat.clone();
                open.title = env.store.display_name(&chat.jid);
            }
            return;
        }
        self.close();
        let mut open = OpenChat {
            chat: chat.clone(),
            title: env.store.display_name(&chat.jid),
            commands: env.commands.clone(),
            items: Vec::new(),
            rows: Vec::new(),
            heights: Vec::new(),
            heights_width: 0.0,
            day: labels::today(),
            has_more: true,
            own_jid: None,
            names: HashMap::new(),
            activity: HashMap::new(),
            presence: None,
            downloading: HashMap::new(),
            scroll: ScrollState {
                to_bottom: true,
                at_bottom: true,
                ..Default::default()
            },
            unseen: 0,
            highlight: None,
            jump_to: None,
        };
        open.load_latest(env);
        if chat.kind == ChatKind::Direct {
            env.send(ferrozap_core::Command::SubscribePresence {
                jid: chat.jid.clone(),
            });
        }
        if let Some(draft) = self.drafts.remove(&chat.jid) {
            self.composer.restore(draft);
        }
        self.composer.request_focus();
        self.open = Some(open);
    }

    pub fn close(&mut self) {
        if let Some(open) = self.open.take() {
            self.composer.stop_typing(&open.commands, &open.chat.jid);
            let draft = self.composer.take_draft();
            if !draft.text.trim().is_empty() || draft.reply.is_some() {
                self.drafts.insert(open.chat.jid.clone(), draft);
            }
        }
        self.viewer = None;
        self.confirm_revoke = None;
    }

    pub fn on_event(&mut self, env: &Env, event: &Event) {
        let Some(open) = &mut self.open else { return };
        let jid = open.chat.jid.clone();
        match event {
            Event::MessagesChanged { chat } if *chat == jid => open.reload(env),
            Event::Activity {
                chat,
                participant,
                activity,
            } if *chat == jid => {
                if *activity == ChatActivity::Idle {
                    open.activity.remove(participant);
                } else {
                    open.activity
                        .insert(participant.clone(), (*activity, Instant::now()));
                }
            }
            Event::Presence {
                jid: who,
                online,
                last_seen,
            } if *who == jid => {
                let last_seen = last_seen.or(open.presence.and_then(|(_, seen)| seen));
                open.presence = Some((*online, last_seen));
            }
            Event::MediaDownloaded { key, path } if key.chat == jid => {
                open.downloading.remove(&key.id);
                if let Some(item) = open.items.iter_mut().find(|item| item.msg.key == *key)
                    && let MessageContent::Media(media) = &mut item.msg.content
                {
                    media.local_path = Some(path.clone());
                }
            }
            Event::ContactsChanged => {
                open.names.clear();
                open.title = env.store.display_name(&jid);
                open.rebuild_items(env);
            }
            Event::ChatsChanged => {
                if let Ok(Some(chat)) = env.store.get_chat(&jid) {
                    open.chat = chat;
                }
                open.title = env.store.display_name(&jid);
            }
            _ => {}
        }
    }

    pub fn show(&mut self, ui: &mut Ui, env: &Env) {
        self.textures.poll(ui.ctx());
        let theme = env.theme.clone();
        let Some(open) = &mut self.open else {
            placeholder(ui, &theme);
            return;
        };
        open.expire(ui.ctx());

        Panel::top("ferrozap-conversation-header")
            .frame(
                Frame::new()
                    .fill(theme.surface)
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show_separator_line(false)
            .show(ui, |ui| header(ui, env, open));

        let jid = open.chat.jid.clone();
        let title = open.title.clone();
        let mut sent = false;
        Panel::bottom("ferrozap-conversation-composer")
            .frame(
                Frame::new()
                    .fill(theme.surface)
                    .inner_margin(Margin::symmetric(12, 8)),
            )
            .show_separator_line(false)
            .show(ui, |ui| {
                sent = self
                    .composer
                    .show(ui, env, &jid, &title, &mut self.textures);
            });
        if sent {
            open.scroll.bottom_on_reload = true;
            open.scroll.to_bottom = true;
        }

        let mut actions = Vec::new();
        messages_area(ui, env, open, &mut self.textures, &mut actions);
        self.apply(ui.ctx(), env, actions);

        let dropped: Vec<PathBuf> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.composer.attach(dropped);
        }

        self.viewer_modal(ui, &theme);
        self.revoke_modal(ui, env);
    }

    fn apply(&mut self, ctx: &egui::Context, env: &Env, actions: Vec<Action>) {
        let Some(open) = &mut self.open else { return };
        for action in actions {
            match action {
                Action::Reply(id) => {
                    if let Some(item) = open.items.iter().find(|item| item.msg.key.id == id) {
                        let own = item.msg.key.from_me;
                        self.composer.start_reply(ReplyTo {
                            key: item.msg.key.clone(),
                            sender: item.msg.sender.clone(),
                            name: if own {
                                "Você".to_owned()
                            } else {
                                item.sender_name.clone()
                            },
                            own,
                            preview: item.msg.content.preview(),
                        });
                    }
                }
                Action::React { key, emoji } => {
                    env.send(ferrozap_core::Command::React { key, emoji })
                }
                Action::Copy(text) => ctx.copy_text(text),
                Action::Edit(id) => {
                    if let Some(item) = open.items.iter().find(|item| item.msg.key.id == id)
                        && let MessageContent::Text(text) = &item.msg.content
                    {
                        self.composer.start_edit(item.msg.key.clone(), text.clone());
                    }
                }
                Action::AskRevoke(key) => self.confirm_revoke = Some(key),
                Action::Download(key) => {
                    open.downloading.insert(key.id.clone(), Instant::now());
                    env.send(ferrozap_core::Command::DownloadMedia { key });
                }
                Action::View(path) => self.viewer = Some(path),
                Action::OpenFile(path) => media::open_external(path),
                Action::OpenUrl(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
                Action::JumpTo(id) => open.jump(env, &id),
            }
        }
    }

    fn viewer_modal(&mut self, ui: &Ui, theme: &Theme) {
        let Some(path) = self.viewer.clone() else {
            return;
        };
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();
        let key = format!("view:{}", path.display());
        let mut open_external = false;
        let mut close = false;
        let response = Modal::new(Id::unique("ferrozap-image-viewer"))
            .frame(Frame::NONE)
            .backdrop_color(Color32::from_black_alpha(235))
            .show(&ctx, |ui| {
                let max = (screen.size() - vec2(64.0, 120.0)).max(Vec2::splat(64.0));
                let source = path.clone();
                match self
                    .textures
                    .get(&ctx, &key, 4096, || Some(Source::File(source)))
                {
                    Texture::Ready(texture) => {
                        let size = texture.size_vec2();
                        let scale = (max.x / size.x).min(max.y / size.y).min(1.0);
                        ui.add(egui::Image::from_texture((texture.id(), size * scale)));
                    }
                    Texture::Loading => {
                        ui.add_sized(vec2(120.0, 120.0), egui::Spinner::new().size(36.0));
                    }
                    Texture::Failed => {
                        ui.label(
                            RichText::new("Não foi possível abrir a imagem.").color(theme.text),
                        );
                    }
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Abrir no app padrão").clicked() {
                        open_external = true;
                    }
                    if ui.button("Fechar").clicked() {
                        close = true;
                    }
                    if let Some(name) = path.file_name() {
                        ui.label(
                            RichText::new(name.to_string_lossy())
                                .color(Color32::from_white_alpha(200))
                                .size(12.5),
                        );
                    }
                });
            });
        if open_external {
            media::open_external(path.clone());
        }
        if close || response.should_close() {
            self.textures.forget(&key);
            self.viewer = None;
        }
    }

    fn revoke_modal(&mut self, ui: &Ui, env: &Env) {
        let Some(key) = self.confirm_revoke.clone() else {
            return;
        };
        let theme = &env.theme;
        let mut confirm = false;
        let mut cancel = false;
        let response = Modal::new(Id::unique("ferrozap-confirm-revoke"))
            .frame(
                Frame::popup(ui.style())
                    .fill(theme.surface)
                    .inner_margin(Margin::same(20))
                    .corner_radius(CornerRadius::same(10)),
            )
            .show(ui.ctx(), |ui| {
                ui.set_width(340.0);
                ui.label(
                    RichText::new("Apagar mensagem para todos?")
                        .size(16.0)
                        .color(theme.text),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("A mensagem será apagada para todos nesta conversa.")
                        .color(theme.text_muted),
                );
                ui.add_space(14.0);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let button = egui::Button::new(RichText::new("Apagar").color(Color32::WHITE))
                        .fill(theme.danger)
                        .min_size(vec2(90.0, 32.0));
                    if ui.add(button).clicked() {
                        confirm = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        if confirm {
            env.send(ferrozap_core::Command::Revoke { key });
        }
        if confirm || cancel || response.should_close() {
            self.confirm_revoke = None;
        }
    }
}

impl OpenChat {
    fn load_latest(&mut self, env: &Env) {
        match env.store.list_messages(&self.chat.jid, None, PAGE) {
            Ok(messages) => {
                self.has_more = messages.len() >= PAGE;
                self.set_messages(env, messages);
            }
            Err(err) => log::warn!("falha ao ler mensagens de {}: {err:#}", self.chat.jid),
        }
    }

    /// Relê depois de uma mudança, mantendo as páginas antigas já carregadas.
    fn reload(&mut self, env: &Env) {
        let limit = self.items.len().max(PAGE) + 100;
        let mut messages = match env.store.list_messages(&self.chat.jid, None, limit) {
            Ok(messages) => messages,
            Err(err) => {
                log::warn!("falha ao ler mensagens de {}: {err:#}", self.chat.jid);
                return;
            }
        };
        let oldest = self.items.first().map(|item| item.msg.key.clone());
        let newest = self.items.last().map(|item| item.msg.key.clone());
        match oldest
            .as_ref()
            .and_then(|key| messages.iter().position(|m| m.key == *key))
        {
            Some(pos) => {
                messages.drain(..pos);
            }
            None if messages.len() < limit => self.has_more = false,
            None => {}
        }

        let new_start = newest
            .as_ref()
            .and_then(|key| messages.iter().position(|m| m.key == *key))
            .map_or(0, |pos| pos + 1);
        let fresh = &messages[new_start.min(messages.len())..];
        let incoming = fresh.iter().filter(|m| !m.key.from_me).count();
        let ours = fresh.iter().any(|m| m.key.from_me);
        for message in fresh {
            self.activity.remove(&message.sender);
        }
        if ours && self.scroll.bottom_on_reload {
            self.scroll.to_bottom = true;
            self.scroll.bottom_on_reload = false;
        } else if !self.scroll.at_bottom {
            self.unseen += incoming;
        }
        self.set_messages(env, messages);
    }

    fn load_older(&mut self, env: &Env) -> bool {
        let Some(before) = self.items.first().map(|item| item.msg.key.clone()) else {
            self.has_more = false;
            return false;
        };
        match env.store.list_messages(&self.chat.jid, Some(&before), PAGE) {
            Ok(mut older) => {
                self.has_more = older.len() >= PAGE;
                if older.is_empty() {
                    return false;
                }
                let current: Vec<Message> = self.items.drain(..).map(|item| item.msg).collect();
                older.extend(current);
                self.set_messages(env, older);
                true
            }
            Err(err) => {
                log::warn!("falha ao ler mensagens antigas: {err:#}");
                self.has_more = false;
                false
            }
        }
    }

    fn set_messages(&mut self, env: &Env, messages: Vec<Message>) {
        if let Some(own) = messages.iter().find(|m| m.key.from_me) {
            self.own_jid = Some(own.sender.clone());
        }
        let items: Vec<Item> = messages
            .into_iter()
            .map(|msg| self.make_item(env, msg))
            .collect();
        let known: HashSet<String> = items
            .iter()
            .filter(|item| item.msg.key.from_me)
            .map(|item| item.msg.key.id.clone())
            .collect();
        self.items = items;
        for item in &mut self.items {
            if let Some(quote) = &mut item.quote
                && known.contains(&quote.id)
            {
                quote.own = true;
                quote.name = "Você".to_owned();
            }
        }
        self.rebuild_rows();
    }

    fn rebuild_items(&mut self, env: &Env) {
        let messages: Vec<Message> = self.items.drain(..).map(|item| item.msg).collect();
        self.set_messages(env, messages);
    }

    fn rebuild_rows(&mut self) {
        self.day = labels::today();
        self.rows = rows::build(self.items.iter().map(|item| &item.msg), self.day);
        self.heights = vec![0.0; self.rows.len()];
    }

    fn name_of(&mut self, env: &Env, jid: &str, push_name: Option<&str>) -> String {
        if let Some(name) = self.names.get(jid) {
            return name.clone();
        }
        let mut name = env.store.display_name(jid);
        if name == format!("+{}", jid_user(jid))
            && let Some(push) = push_name.filter(|p| !p.trim().is_empty())
        {
            name = format!("~ {push}");
        }
        self.names.insert(jid.to_owned(), name.clone());
        name
    }

    fn make_item(&mut self, env: &Env, msg: Message) -> Item {
        let sender_name = if msg.key.from_me {
            "Você".to_owned()
        } else {
            self.name_of(env, &msg.sender, msg.sender_name.as_deref())
        };
        for reaction in &msg.reactions {
            if self.own_jid.as_deref() != Some(reaction.sender.as_str()) {
                self.name_of(env, &reaction.sender, None);
            }
        }
        let quote = msg.quoted.as_ref().map(|quoted| {
            let own = self.own_jid.as_deref() == Some(quoted.sender.as_str());
            QuoteView {
                id: quoted.id.clone(),
                sender: quoted.sender.clone(),
                own,
                name: if own {
                    "Você".to_owned()
                } else {
                    self.name_of(env, &quoted.sender.clone(), None)
                },
                preview: quoted.preview.clone(),
            }
        });

        let (spans, muted, big_emoji) = content_spans(&msg);
        let links = link_ranges(&spans);
        Item {
            reactions: if matches!(msg.content, MessageContent::Revoked) {
                Vec::new()
            } else {
                labels::group_reactions(&msg.reactions)
            },
            msg,
            spans,
            links,
            muted,
            big_emoji,
            sender_name,
            quote,
        }
    }

    fn expire(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.activity
            .retain(|_, (_, since)| now.duration_since(*since) < ACTIVITY_TTL);
        if let Some(oldest) = self.activity.values().map(|(_, since)| *since).min() {
            let left = ACTIVITY_TTL.saturating_sub(now.duration_since(oldest));
            ctx.request_repaint_after(left + Duration::from_millis(50));
        }
        self.downloading
            .retain(|_, since| now.duration_since(*since) < DOWNLOAD_TIMEOUT);
        if !self.downloading.is_empty() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if self
            .highlight
            .as_ref()
            .is_some_and(|(_, since)| since.elapsed() >= HIGHLIGHT)
        {
            self.highlight = None;
        }
        if labels::today() != self.day {
            self.rebuild_rows();
        }
    }

    /// Rola até a mensagem citada, buscando páginas antigas se preciso.
    fn jump(&mut self, env: &Env, id: &str) {
        for _ in 0..10 {
            if self.items.iter().any(|item| item.msg.key.id == id) {
                self.jump_to = Some(id.to_owned());
                return;
            }
            if !self.has_more || !self.load_older(env) {
                break;
            }
        }
        log::debug!("mensagem citada {id} não encontrada");
    }

    fn subtitle(&self, env: &Env) -> (String, bool) {
        let mut active: Vec<(&Jid, ChatActivity)> = self
            .activity
            .iter()
            .map(|(jid, (activity, _))| (jid, *activity))
            .collect();
        active.sort_by(|a, b| a.0.cmp(b.0));
        if let Some(&(first, activity)) = active.first() {
            let verb = match activity {
                ChatActivity::Recording => "gravando áudio…",
                _ => "digitando…",
            };
            if self.chat.kind != ChatKind::Group {
                return (verb.to_owned(), true);
            }
            let name = self
                .names
                .get(first)
                .cloned()
                .unwrap_or_else(|| env.store.display_name(first));
            let text = match active.len() {
                1 => format!("{name} está {verb}"),
                2 => format!("{name} e mais 1 estão {verb}"),
                n => format!("{name} e mais {} estão {verb}", n - 1),
            };
            return (text, true);
        }
        match self.chat.kind {
            ChatKind::Direct => {
                let text = self
                    .presence
                    .and_then(|(online, seen)| {
                        labels::presence_label(online, seen, chrono::Local::now())
                    })
                    .unwrap_or_default();
                (text, false)
            }
            ChatKind::Group => {
                let mut seen = HashSet::new();
                let mut names: Vec<String> = Vec::new();
                for item in self.items.iter().rev() {
                    if item.msg.key.from_me || rows::is_system(&item.msg) {
                        continue;
                    }
                    if seen.insert(item.msg.sender.clone()) {
                        names.push(item.sender_name.clone());
                    }
                    if names.len() >= 6 {
                        break;
                    }
                }
                if names.is_empty() {
                    return (String::new(), false);
                }
                names.sort();
                names.push("Você".to_owned());
                (names.join(", "), false)
            }
            ChatKind::Newsletter => ("Canal".to_owned(), false),
            ChatKind::Broadcast => ("Lista de transmissão".to_owned(), false),
        }
    }
}

/// Texto que a bolha mostra, com o estilo de cada trecho.
fn content_spans(msg: &Message) -> (Vec<Span>, bool, bool) {
    let plain = |text: String| Span {
        text,
        style: format::Style::default(),
        link: None,
    };
    match &msg.content {
        MessageContent::Text(text) => (format::parse(text), false, format::is_emoji_only(text)),
        MessageContent::Media(media) => {
            let spans = media
                .caption
                .as_deref()
                .filter(|c| !c.trim().is_empty())
                .map(format::parse)
                .unwrap_or_default();
            (spans, false, false)
        }
        MessageContent::Location {
            latitude,
            longitude,
            name,
        } => {
            let mut spans = vec![plain(format!(
                "📍 {}\n{latitude:.5}, {longitude:.5}\n",
                name.as_deref().unwrap_or("Localização")
            ))];
            spans.push(Span {
                text: "Abrir no mapa".to_owned(),
                style: format::Style::default(),
                link: Some(format!(
                    "https://www.google.com/maps/search/?api=1&query={latitude},{longitude}"
                )),
            });
            (spans, false, false)
        }
        MessageContent::ContactCard { display_name, .. } => (
            vec![plain(format!("👤 {display_name}\nCartão de contato"))],
            false,
            false,
        ),
        MessageContent::Revoked => {
            let text = if msg.key.from_me {
                "🚫 Você apagou esta mensagem"
            } else {
                "🚫 Esta mensagem foi apagada"
            };
            (vec![plain(text.to_owned())], true, false)
        }
        MessageContent::System(_) => (Vec::new(), false, false),
        MessageContent::Unsupported(what) => (
            vec![plain(format!(
                "Mensagem não suportada ({what}). Veja no celular."
            ))],
            true,
            false,
        ),
    }
}

fn link_ranges(spans: &[Span]) -> Vec<(Range<usize>, String)> {
    let mut at = 0;
    let mut ranges = Vec::new();
    for span in spans {
        let len = span.text.chars().count();
        if let Some(url) = &span.link {
            ranges.push((at..at + len, url.clone()));
        }
        at += len;
    }
    ranges
}

/// Texto para "Copiar".
pub(crate) fn copy_text(item: &Item) -> String {
    match &item.msg.content {
        MessageContent::Text(_) | MessageContent::Media(_) => format::plain(&item.spans),
        MessageContent::Location {
            latitude,
            longitude,
            ..
        } => format!("{latitude}, {longitude}"),
        MessageContent::ContactCard { display_name, .. } => display_name.clone(),
        _ => String::new(),
    }
}

fn bold_family(ctx: &egui::Context) -> FontFamily {
    let name = FontFamily::Name("semibold".into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&name)) {
        name
    } else {
        FontFamily::Proportional
    }
}

fn placeholder(ui: &mut Ui, theme: &Theme) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, 0.0, theme.chat_background);
    let center = rect.center();
    ui.painter().text(
        center - vec2(0.0, 14.0),
        Align2::CENTER_CENTER,
        "ferrozap",
        FontId::new(30.0, bold_family(ui.ctx())),
        theme.text,
    );
    ui.painter().text(
        center + vec2(0.0, 22.0),
        Align2::CENTER_CENTER,
        "Selecione uma conversa para começar",
        FontId::proportional(14.5),
        theme.text_muted,
    );
    ui.allocate_rect(rect, Sense::hover());
}

fn header(ui: &mut Ui, env: &Env, open: &OpenChat) {
    let theme = &env.theme;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        crate::avatar::avatar(ui, env, &open.chat.jid, 40.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    RichText::new(&open.title)
                        .font(FontId::new(16.0, bold_family(ui.ctx())))
                        .color(theme.text),
                )
                .truncate(),
            );
            let (subtitle, active) = open.subtitle(env);
            if !subtitle.is_empty() {
                let color = if active {
                    theme.accent
                } else {
                    theme.text_muted
                };
                ui.add(
                    egui::Label::new(RichText::new(subtitle).size(13.0).color(color)).truncate(),
                );
            }
        });
    });
}

fn messages_area(
    ui: &mut Ui,
    env: &Env,
    open: &mut OpenChat,
    textures: &mut TextureCache,
    actions: &mut Vec<Action>,
) {
    let theme = &env.theme;
    let area_rect = ui.available_rect_before_wrap();
    ui.painter()
        .rect_filled(area_rect, 0.0, theme.chat_background);

    let width = area_rect.width();
    if (open.heights_width - width).abs() > 0.5 {
        open.heights.iter_mut().for_each(|h| *h = 0.0);
        open.heights_width = width;
    }

    let mut area = ScrollArea::vertical()
        .id_salt(("ferrozap-messages", &open.chat.jid))
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .content_margin(Margin {
            left: 0,
            right: 0,
            top: 8,
            bottom: 12,
        });
    if let Some(offset) = open.scroll.set_offset.take() {
        area = area.vertical_scroll_offset(offset);
    }
    let to_bottom = std::mem::take(&mut open.scroll.to_bottom);
    if to_bottom {
        // Além do fim: a ScrollArea limita ao máximo e marca "presa ao fim",
        // e o `stick_to_bottom` mantém lá mesmo que as alturas mudem depois
        // (fontes e miniaturas chegando).
        area = area.vertical_scroll_offset(1.0e7);
    }

    let side_pad = (width * 0.06).clamp(12.0, 64.0);
    let jump_to = open.jump_to.take();
    let mut jumped = None;

    let OpenChat {
        chat,
        items,
        rows,
        heights,
        downloading,
        own_jid,
        names,
        highlight,
        ..
    } = &mut *open;
    let highlight = highlight.as_ref().map(|(id, since)| {
        let t = since.elapsed().as_secs_f32() / HIGHLIGHT.as_secs_f32();
        (id.as_str(), (1.0 - t).clamp(0.0, 1.0))
    });
    if highlight.is_some() {
        ui.ctx().request_repaint();
    }
    let mut cx = Cx {
        theme,
        kind: chat.kind,
        bold: bold_family(ui.ctx()),
        textures,
        downloading,
        own_jid: own_jid.as_deref(),
        names,
        actions,
        highlight,
        side_pad,
    };

    let output = area.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let clip = ui.clip_rect();
        let w = ui.available_width();
        // Conversa curta fica encostada no compositor, como no WhatsApp.
        if heights.iter().all(|h| *h > 0.0) {
            let total: f32 = heights.iter().sum();
            let free = clip.height() - 20.0 - total;
            if free > 0.0 {
                ui.add_space(free);
            }
        }
        for (index, row) in rows.iter().enumerate() {
            let known = heights.get(index).copied().unwrap_or(0.0);
            let top = ui.cursor().top();
            let target = match row {
                Row::Message { index: i, .. } => jump_to
                    .as_deref()
                    .is_some_and(|id| items[*i].msg.key.id == id),
                Row::Day(_) => false,
            };
            let visible = known <= 0.0
                || target
                || (top + known >= clip.top() - OVERSCAN && top <= clip.bottom() + OVERSCAN);
            if !visible {
                ui.allocate_space(vec2(w, known));
                continue;
            }
            let response = match row {
                Row::Day(label) => ui.push_id(("day", index), |ui| bubble::day_row(ui, &cx, label)),
                Row::Message {
                    index: i,
                    first_of_run,
                } => {
                    let item = &items[*i];
                    ui.push_id(&item.msg.key.id, |ui| {
                        bubble::message_row(ui, &mut cx, item, *first_of_run);
                    })
                }
            }
            .response;
            if let Some(h) = heights.get_mut(index) {
                *h = response.rect.height().max(1.0);
            }
            if target {
                ui.scroll_to_rect(response.rect, Some(Align::Center));
                jumped = jump_to.clone();
            }
        }
    });

    let offset = output.state.clamped_offset().y;
    let content_h = output.content_size.y;
    let view_h = output.inner_rect.height();
    open.scroll.at_bottom = content_h <= view_h || offset >= content_h - view_h - 24.0;
    if open.scroll.at_bottom {
        open.unseen = 0;
    }
    if let Some(id) = jumped {
        open.highlight = Some((id, Instant::now()));
    }

    if to_bottom {
        ui.ctx().request_discard("conversa: rolar para o fim");
    }
    if let Some((old_h, old_offset)) = open.scroll.preserve.take() {
        open.scroll.set_offset = Some(old_offset + (content_h - old_h));
        ui.ctx()
            .request_discard("conversa: manter posição após carregar página");
    } else if open.has_more && (offset < LOAD_OLDER_MARGIN || content_h <= view_h) && !to_bottom {
        let before_offset = offset;
        if open.load_older(env) {
            open.scroll.preserve = Some((content_h, before_offset));
            ui.ctx().request_repaint();
        }
    }

    jump_button(ui, theme, open, output.inner_rect);
    drop_overlay(ui, theme, area_rect);
}

fn jump_button(ui: &mut Ui, theme: &Theme, open: &mut OpenChat, rect: egui::Rect) {
    if open.scroll.at_bottom {
        return;
    }
    let center = pos2(rect.right() - 36.0, rect.bottom() - 30.0);
    let button = egui::Rect::from_center_size(center, Vec2::splat(42.0));
    let response = ui
        .interact(button, Id::unique("ferrozap-jump-bottom"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Ir para o fim");
    let painter = ui.painter();
    painter.circle_filled(center + vec2(0.0, 1.5), 21.0, Color32::from_black_alpha(60));
    let fill = if response.hovered() {
        theme.surface_hover
    } else {
        theme.surface
    };
    painter.circle_filled(center, 21.0, fill);
    icons::chevron_down(painter, button, theme.text_muted);
    if open.unseen > 0 {
        let text = if open.unseen > 99 {
            "99+".to_owned()
        } else {
            open.unseen.to_string()
        };
        let badge = egui::Rect::from_center_size(
            center + vec2(13.0, -17.0),
            vec2(22.0_f32.max(8.0 * text.len() as f32 + 10.0), 20.0),
        );
        painter.rect_filled(badge, CornerRadius::same(10), theme.accent);
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(11.5),
            theme.on_accent,
        );
    }
    if response.clicked() {
        open.scroll.to_bottom = true;
        open.unseen = 0;
    }
}

fn drop_overlay(ui: &Ui, theme: &Theme, rect: egui::Rect) {
    let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
    if !hovering {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, theme.chat_background.gamma_multiply(0.92));
    painter.rect_stroke(
        rect.shrink(16.0),
        CornerRadius::same(12),
        Stroke::new(2.0, theme.accent),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "Solte os arquivos para enviar",
        FontId::proportional(18.0),
        theme.text,
    );
}
