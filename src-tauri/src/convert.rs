//! `emberzap_core` → DTOs do IPC: nomes resolvidos, URLs de assets, miniaturas em data URL.

use std::collections::HashMap;
use std::path::Path;

use base64::Engine as _;
use emberzap_core as core;
use emberzap_core::{ChatStore, jid_user};
use tauri::AppHandle;

use crate::dto;
use crate::state::{AppState, WaveInfo, lock};

/// Nome das mensagens/reações da própria conta.
pub const ME_NAME: &str = "Você";

pub fn connection(state: &core::ConnectionState) -> dto::ConnectionState {
    use core::ConnectionState as C;
    match state.clone() {
        C::Starting => dto::ConnectionState::Starting,
        C::WaitingForQr {
            code,
            expires_in_secs,
        } => dto::ConnectionState::WaitingForQr {
            code,
            expires_in_secs,
        },
        C::PairingCode {
            code,
            expires_in_secs,
        } => dto::ConnectionState::PairingCode {
            code,
            expires_in_secs,
        },
        C::Connecting => dto::ConnectionState::Connecting,
        C::Syncing => dto::ConnectionState::Syncing,
        C::Online => dto::ConnectionState::Online,
        C::Offline { reason } => dto::ConnectionState::Offline { reason },
        C::LoggedOut => dto::ConnectionState::LoggedOut,
    }
}

pub fn activity(activity: core::ChatActivity) -> dto::ChatActivity {
    match activity {
        core::ChatActivity::Idle => dto::ChatActivity::Idle,
        core::ChatActivity::Typing => dto::ChatActivity::Typing,
        core::ChatActivity::Recording => dto::ChatActivity::Recording,
    }
}

pub fn key(key: &core::MessageKey) -> dto::MessageKey {
    dto::MessageKey {
        chat: key.chat.clone(),
        id: key.id.clone(),
        from_me: key.from_me,
    }
}

pub fn core_key(key: dto::MessageKey) -> core::MessageKey {
    core::MessageKey {
        chat: key.chat,
        id: key.id,
        from_me: key.from_me,
    }
}

pub fn core_media_kind(kind: dto::MediaKind) -> core::MediaKind {
    use dto::MediaKind as K;
    match kind {
        K::Image => core::MediaKind::Image,
        K::Video => core::MediaKind::Video,
        K::Gif => core::MediaKind::Gif,
        K::Audio => core::MediaKind::Audio,
        K::Voice => core::MediaKind::Voice,
        K::Document => core::MediaKind::Document,
        K::Sticker => core::MediaKind::Sticker,
    }
}

fn media_kind(kind: core::MediaKind) -> dto::MediaKind {
    use core::MediaKind as K;
    match kind {
        K::Image => dto::MediaKind::Image,
        K::Video => dto::MediaKind::Video,
        K::Gif => dto::MediaKind::Gif,
        K::Audio => dto::MediaKind::Audio,
        K::Voice => dto::MediaKind::Voice,
        K::Document => dto::MediaKind::Document,
        K::Sticker => dto::MediaKind::Sticker,
    }
}

fn chat_kind(kind: core::ChatKind) -> dto::ChatKind {
    match kind {
        core::ChatKind::Direct => dto::ChatKind::Direct,
        core::ChatKind::Group => dto::ChatKind::Group,
        core::ChatKind::Newsletter => dto::ChatKind::Newsletter,
        core::ChatKind::Broadcast => dto::ChatKind::Broadcast,
    }
}

fn status(status: core::MessageStatus) -> dto::MessageStatus {
    use core::MessageStatus as S;
    match status {
        S::Failed => dto::MessageStatus::Failed,
        S::Pending => dto::MessageStatus::Pending,
        S::Sent => dto::MessageStatus::Sent,
        S::Delivered => dto::MessageStatus::Delivered,
        S::Read => dto::MessageStatus::Read,
        S::Played => dto::MessageStatus::Played,
    }
}

/// `i64::MAX` ("para sempre") vira `Number.MAX_SAFE_INTEGER`, que o JS representa exato.
fn muted_until(value: Option<i64>) -> Option<i64> {
    value.map(|v| v.min(dto::MAX_SAFE_INTEGER))
}

/// Miniatura JPEG (às vezes PNG/WebP) como data URL.
pub fn data_url(bytes: &[u8]) -> String {
    let mime = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:{mime};base64,{encoded}")
}

/// Texto que pode ter prévia de link (evita consultar o store para cada mensagem).
pub fn may_have_link(text: &str) -> bool {
    core::first_url(text).is_some()
}

/// Mesmo JID de conta, ignorando servidor e dispositivo.
fn same_user(a: &str, b: &str) -> bool {
    jid_user(a) == jid_user(b)
}

/// Prévia da lista: até onde vai o texto de uma linha (a interface corta antes).
const PREVIEW_CHARS: usize = 160;

pub fn privacy_value(value: core::PrivacyValue) -> dto::PrivacyValue {
    use core::PrivacyValue as V;
    match value {
        V::All => dto::PrivacyValue::All,
        V::Contacts => dto::PrivacyValue::Contacts,
        V::ContactBlacklist => dto::PrivacyValue::ContactBlacklist,
        V::None => dto::PrivacyValue::None,
        V::MatchLastSeen => dto::PrivacyValue::MatchLastSeen,
    }
}

pub fn core_privacy_value(value: dto::PrivacyValue) -> core::PrivacyValue {
    use dto::PrivacyValue as V;
    match value {
        V::All => core::PrivacyValue::All,
        V::Contacts => core::PrivacyValue::Contacts,
        V::ContactBlacklist => core::PrivacyValue::ContactBlacklist,
        V::None => core::PrivacyValue::None,
        V::MatchLastSeen => core::PrivacyValue::MatchLastSeen,
    }
}

pub fn core_privacy_setting(key: dto::PrivacyKey) -> core::PrivacySetting {
    use dto::PrivacyKey as K;
    match key {
        K::LastSeen => core::PrivacySetting::LastSeen,
        K::Online => core::PrivacySetting::Online,
        K::ProfilePhoto => core::PrivacySetting::ProfilePhoto,
        K::About => core::PrivacySetting::About,
        K::Groups => core::PrivacySetting::Groups,
        K::ReadReceipts => core::PrivacySetting::ReadReceipts,
    }
}

pub fn privacy(settings: &core::PrivacySettings) -> dto::PrivacySettings {
    dto::PrivacySettings {
        last_seen: privacy_value(settings.last_seen),
        online: privacy_value(settings.online),
        profile_photo: privacy_value(settings.profile_photo),
        about: privacy_value(settings.about),
        groups: privacy_value(settings.groups),
        read_receipts: privacy_value(settings.read_receipts),
        default_disappearing_secs: settings.default_disappearing_secs,
    }
}

pub fn gallery_query(query: dto::GalleryQuery) -> core::GalleryQuery {
    core::GalleryQuery {
        tab: match query.tab {
            dto::MediaTab::Media => core::GalleryTab::Media,
            dto::MediaTab::Documents => core::GalleryTab::Documents,
            dto::MediaTab::Links => core::GalleryTab::Links,
        },
        chat: query.chat,
        search: query.search,
        sort: match query.sort {
            dto::GallerySort::Newest => core::GallerySort::Newest,
            dto::GallerySort::Oldest => core::GallerySort::Oldest,
            dto::GallerySort::Largest => core::GallerySort::Largest,
        },
        cursor: query.cursor.map(core_key),
        limit: query.limit.clamp(1, 200) as usize,
    }
}

/// Primeira linha, sem espaços nas pontas e com no máximo `PREVIEW_CHARS` caracteres.
/// Troca cada `@<5–20 dígitos>` (que não esteja colado a letra/número) pelo nome que `resolve`
/// devolver; sem nome, mantém o número.
pub fn replace_mentions(text: &str, mut resolve: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut prev: Option<char> = None;
    while let Some(pos) = rest.find('@') {
        let before = &rest[..pos];
        let prev_char = before.chars().next_back().or(prev);
        out.push_str(before);
        let after = &rest[pos + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        let glued = prev_char.is_some_and(char::is_alphanumeric);
        if !glued && (5..=20).contains(&digits) {
            let user = &after[..digits];
            match resolve(user) {
                // Entre isolamentos Unicode (U+2068…U+2069, invisíveis): a interface reconhece
                // a menção inteira, mesmo com espaços no nome, e a destaca em verde e negrito.
                Some(name) => {
                    out.push_str("@\u{2068}");
                    out.push_str(&name);
                    out.push('\u{2069}');
                }
                None => {
                    out.push_str("@\u{2068}");
                    out.push_str(user);
                    out.push('\u{2069}');
                }
            }
            prev = user.chars().next_back();
            rest = &after[digits..];
        } else {
            out.push('@');
            prev = Some('@');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn one_line(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.chars().take(PREVIEW_CHARS).collect())
}

/// Primeiro nome para a prévia ("Ana Beatriz" → "Ana"); número fica inteiro.
pub fn first_name(name: &str) -> String {
    let name = name.trim();
    if name.starts_with('+') {
        return name.to_owned();
    }
    name.split_whitespace().next().unwrap_or(name).to_owned()
}

/// Tipo, texto e duração da prévia estruturada (sem emoji: a interface desenha ícones).
pub fn preview_parts(
    content: &core::MessageContent,
) -> (dto::LastMessageKind, Option<String>, Option<u32>) {
    use core::MessageContent as C;
    use dto::LastMessageKind as K;
    match content {
        C::Text(text) => (K::Text, one_line(text), None),
        C::Media(media) => {
            let kind = match media.kind {
                core::MediaKind::Image => K::Image,
                core::MediaKind::Video => K::Video,
                core::MediaKind::Gif => K::Gif,
                core::MediaKind::Audio => K::Audio,
                core::MediaKind::Voice => K::Voice,
                core::MediaKind::Document => K::Document,
                core::MediaKind::Sticker => K::Sticker,
            };
            let text = media.caption.as_deref().and_then(one_line).or_else(|| {
                (media.kind == core::MediaKind::Document)
                    .then(|| media.file_name.as_deref().and_then(one_line))
                    .flatten()
            });
            let duration = matches!(
                media.kind,
                core::MediaKind::Audio
                    | core::MediaKind::Voice
                    | core::MediaKind::Video
                    | core::MediaKind::Gif
            )
            .then_some(media.duration_secs)
            .flatten();
            (kind, text, duration)
        }
        C::Location { name, .. } => (K::Location, name.as_deref().and_then(one_line), None),
        C::ContactCard { display_name, .. } => (K::ContactCard, one_line(display_name), None),
        C::Revoked => (K::Revoked, None, None),
        C::System(text) => (K::System, one_line(text), None),
        C::Unsupported(what) => (K::Unsupported, one_line(what), None),
    }
}

/// Converte com acesso ao store; guarda nomes já resolvidos durante uma chamada.
pub struct Resolver<'a> {
    app: &'a AppHandle,
    state: &'a AppState,
    me: Option<String>,
    /// Nome e se veio da agenda.
    names: HashMap<String, (String, bool)>,
    /// Agenda inteira já lida (listas grandes): evita uma consulta por conversa.
    contacts: Option<HashMap<String, core::Contact>>,
    /// Estrela, encaminhada e listas, lidas uma vez por conversa (`chat_menu.rs`).
    menu: crate::chat_menu::MenuCache,
    /// Menções da mensagem em conversão (`message` as leva para o DTO).
    mentions: Vec<dto::Mention>,
}

impl<'a> Resolver<'a> {
    pub fn new(app: &'a AppHandle, state: &'a AppState) -> Self {
        Self {
            app,
            state,
            me: state.me(),
            names: HashMap::new(),
            contacts: None,
            menu: crate::chat_menu::MenuCache::default(),
            mentions: Vec::new(),
        }
    }

    /// Com a agenda já carregada: nomes e fotos saem do mapa, sem consultar o store.
    pub fn with_contacts(
        app: &'a AppHandle,
        state: &'a AppState,
        contacts: Vec<core::Contact>,
    ) -> Self {
        let mut resolver = Self::new(app, state);
        resolver.contacts = Some(contacts.into_iter().map(|c| (c.jid.clone(), c)).collect());
        resolver
    }

    fn lookup_contact(&self, jid: &str) -> Option<core::Contact> {
        match &self.contacts {
            Some(map) => map.get(jid).cloned(),
            None => self.store().get_contact(jid).ok().flatten(),
        }
    }

    /// `ChatStore::display_name` sem consultas quando o chat e a agenda já estão à mão.
    fn chat_display_name(&self, chat: &core::Chat) -> String {
        if self.contacts.is_none() {
            return self.store().display_name(&chat.jid);
        }
        if chat.kind != core::ChatKind::Direct
            && let Some(name) = &chat.name
        {
            return name.clone();
        }
        if let Some(contact) = self.lookup_contact(&chat.jid)
            && let Some(name) = contact.name.or(contact.push_name)
        {
            return name;
        }
        chat.name.clone().unwrap_or_else(|| match chat.kind {
            core::ChatKind::Group => "Grupo".to_owned(),
            core::ChatKind::Newsletter => "Canal".to_owned(),
            _ => format!("+{}", jid_user(&chat.jid)),
        })
    }

    fn store(&self) -> &dyn ChatStore {
        self.state.store.as_ref()
    }

    fn is_me(&self, jid: &str) -> bool {
        self.me.as_deref().is_some_and(|me| same_user(me, jid))
    }

    /// Nome de quem enviou: "Você" para a conta; agenda › perfil gravado › nome que veio
    /// na mensagem › número.
    pub fn sender_name(&mut self, jid: &str, from_me: bool, push_name: Option<&str>) -> String {
        self.sender_label(jid, from_me, push_name).0
    }

    /// Nome de quem enviou e se ele veio da agenda (`false` = nome de perfil, que o WhatsApp
    /// mostra como "~Nome"). O número, último recurso, conta como salvo: não leva "~".
    pub fn sender_label(
        &mut self,
        jid: &str,
        from_me: bool,
        push_name: Option<&str>,
    ) -> (String, bool) {
        if from_me || self.is_me(jid) {
            return (ME_NAME.to_owned(), true);
        }
        if let Some(label) = self.names.get(jid) {
            return label.clone();
        }
        let contact = self.lookup_contact(jid);
        let push_name = push_name
            .filter(|n| !n.trim().is_empty())
            .map(str::to_owned);
        let label = match contact {
            Some(core::Contact {
                name: Some(name), ..
            }) => (name, true),
            Some(core::Contact {
                push_name: Some(push),
                ..
            }) => (push, false),
            _ => match push_name {
                Some(push) => (push, false),
                None if self.contacts.is_some() => (format!("+{}", jid_user(jid)), true),
                None => (self.store().display_name(jid), true),
            },
        };
        self.names.insert(jid.to_owned(), label.clone());
        label
    }

    /// Prévia estruturada da última mensagem.
    pub fn last_message(&mut self, message: &core::Message) -> dto::LastMessage {
        let from_me = message.key.from_me;
        let (name, saved) =
            self.sender_label(&message.sender, from_me, message.sender_name.as_deref());
        let (kind, text, duration_secs) = preview_parts(&message.content);
        let text = text.map(|t| self.with_mention_names(t));
        // A prévia não é clicável: as menções anotadas não servem para nada aqui.
        self.mentions.clear();
        dto::LastMessage {
            from_me,
            sender_name: if from_me { name } else { first_name(&name) },
            sender_saved: saved,
            status: status(message.status),
            kind,
            text,
            duration_secs,
        }
    }

    /// Item da galeria (o nome da conversa sai da agenda/do store).
    pub fn gallery_item(&mut self, message: core::Message) -> dto::GalleryItem {
        let sender_name = self.sender_name(
            &message.sender,
            message.key.from_me,
            message.sender_name.as_deref(),
        );
        let chat_name = self.store().display_name(&message.key.chat);
        let from_me = message.key.from_me;
        let (media, url, text) = match message.content {
            core::MessageContent::Media(media) => {
                let text = media.caption.clone().filter(|c| !c.trim().is_empty());
                (Some(self.media(media, from_me)), None, text)
            }
            core::MessageContent::Text(text) => {
                (None, core::first_url(&text).map(str::to_owned), Some(text))
            }
            _ => (None, None, None),
        };
        dto::GalleryItem {
            key: key(&message.key),
            chat_name,
            sender_name,
            timestamp: message.timestamp,
            media,
            url,
            text,
        }
    }

    /// Destinatário em "Dados da mensagem": nome como no WhatsApp e a foto, se já baixada.
    pub fn recipient(&mut self, receipt: core::MessageReceipt) -> dto::Recipient {
        let (name, saved) = self.sender_label(&receipt.participant, false, None);
        let avatar = self
            .lookup_contact(&receipt.participant)
            .and_then(|c| c.avatar_path);
        dto::Recipient {
            avatar_url: self.avatar_url(avatar.as_deref()),
            jid: receipt.participant,
            name,
            saved,
            delivered_at: receipt.delivered_at,
            read_at: receipt.read_at,
            played_at: receipt.played_at,
        }
    }

    pub fn avatar_url(&self, path: Option<&Path>) -> Option<String> {
        path.filter(|p| p.is_file())
            .and_then(|p| self.state.assets.url(p))
    }

    pub fn chat(&mut self, overview: core::ChatOverview, avatar: Option<&Path>) -> dto::Chat {
        let core::ChatOverview {
            chat,
            last,
            ephemeral_secs,
        } = overview;
        dto::Chat {
            display_name: self.chat_display_name(&chat),
            avatar_url: self.avatar_url(avatar),
            last_message: last.as_ref().map(|m| self.last_message(m)),
            disappearing_secs: ephemeral_secs,
            lists: self.menu.lists_of(self.state.store.as_ref(), &chat.jid),
            jid: chat.jid,
            kind: chat_kind(chat.kind),
            last_ts: chat.last_ts,
            last_preview: chat.last_preview,
            unread: chat.unread,
            archived: chat.archived,
            pinned: chat.pinned,
            muted_until: muted_until(chat.muted_until),
        }
    }

    /// Avatar de um chat (o backend grava a foto como contato com o mesmo JID, inclusive grupos).
    pub fn chat_with_avatar(&mut self, chat: core::Chat) -> dto::Chat {
        let avatar = self
            .store()
            .get_contact(&chat.jid)
            .ok()
            .flatten()
            .and_then(|c| c.avatar_path);
        let mut last = self
            .store()
            .list_messages(&chat.jid, None, 1)
            .ok()
            .and_then(|mut m| m.pop());
        if let Some(message) = &mut last {
            message.reactions.clear();
        }
        let ephemeral_secs = self.store().chat_ephemeral(&chat.jid).ok().flatten();
        let overview = core::ChatOverview {
            chat,
            last,
            ephemeral_secs,
        };
        self.chat(overview, avatar.as_deref())
    }

    pub fn profile(&self, profile: core::Profile) -> dto::Profile {
        dto::Profile {
            avatar_url: self.avatar_url(profile.avatar_path.as_deref()),
            jid: profile.jid,
            push_name: profile.push_name,
            about: profile.about,
        }
    }

    pub fn contact(&self, contact: core::Contact) -> dto::Contact {
        dto::Contact {
            display_name: self.store().display_name(&contact.jid),
            avatar_url: self.avatar_url(contact.avatar_path.as_deref()),
            jid: contact.jid,
            name: contact.name,
            push_name: contact.push_name,
        }
    }

    pub fn message(&mut self, message: core::Message) -> dto::Message {
        let from_me = message.key.from_me;
        let sender_name =
            self.sender_name(&message.sender, from_me, message.sender_name.as_deref());
        let quoted = message.quoted.map(|q| dto::Quoted {
            sender_name: self.sender_name(&q.sender, false, None),
            chat_name: q.chat.as_deref().map(|chat| self.quoted_chat_name(chat)),
            chat: q.chat,
            id: q.id,
            sender: q.sender,
            preview: q.preview,
        });
        let reactions = message
            .reactions
            .into_iter()
            .map(|r| dto::Reaction {
                sender_name: self.sender_name(&r.sender, false, None),
                sender: r.sender,
                emoji: r.emoji,
                ts: r.ts,
            })
            .collect();
        let (starred, forwarded) = self.menu.marks_of(self.state.store.as_ref(), &message.key);
        let link_preview = match &message.content {
            core::MessageContent::Text(text) if may_have_link(text) => self
                .store()
                .link_preview(&message.key)
                .ok()
                .flatten()
                .map(|p| self.link_preview(p)),
            _ => None,
        };
        self.mentions.clear();
        let content = self.content(message.content, from_me);
        dto::Message {
            starred,
            forwarded,
            link_preview,
            mentions: std::mem::take(&mut self.mentions),
            content,
            key: key(&message.key),
            sender: message.sender,
            sender_name,
            timestamp: message.timestamp,
            status: status(message.status),
            quoted,
            reactions,
            edited: message.edited,
        }
    }

    /// Nome da conversa de origem de uma citação de outra conversa.
    fn quoted_chat_name(&self, chat: &str) -> String {
        if chat == "status@broadcast" {
            return "Status".to_owned();
        }
        self.store().display_name(chat)
    }

    fn link_preview(&self, p: core::LinkPreview) -> dto::LinkPreview {
        dto::LinkPreview {
            domain: core::link_domain(&p.url),
            large: p.is_large(),
            image_url: self.avatar_url(p.hq_path.as_deref()),
            thumbnail: p.thumbnail.as_deref().map(data_url),
            title: p.title,
            description: p.description,
            url: p.url,
        }
    }

    /// Nome e conversa de uma menção `@<número>`: agenda › perfil. O número pode ser de
    /// telefone ou, em mensagens antigas de grupo, o usuário do LID.
    fn mention_target(&self, user: &str) -> (Option<String>, String) {
        for jid in [format!("{user}@s.whatsapp.net"), format!("{user}@lid")] {
            if let Some(contact) = self.lookup_contact(&jid)
                && let Some(name) = contact.name.or(contact.push_name)
            {
                // Nome de usuário salvo como nome ("@fulano"): o "@" já vem da menção.
                let name = name.trim().trim_start_matches('@').trim();
                if !name.is_empty() {
                    return (Some(name.to_owned()), jid);
                }
            }
        }
        // Sem contato: telefone tem até 13 dígitos; mais que isso é usuário de LID.
        let server = if user.len() > 13 {
            "lid"
        } else {
            "s.whatsapp.net"
        };
        (None, format!("{user}@{server}"))
    }

    /// Texto puro com as menções já com nome ("@Ana"), sem as marcas invisíveis: para toasts.
    pub fn plain_mentions(&mut self, text: String) -> String {
        let out = self.with_mention_names(text);
        self.mentions.clear();
        out.replace(['\u{2068}', '\u{2069}'], "")
    }

    /// Troca `@<número>` pelo nome salvo do contato, como o WhatsApp mostra, e anota a
    /// conversa de cada menção em `mentions`.
    fn with_mention_names(&mut self, text: String) -> String {
        if !text.contains('@') {
            return text;
        }
        let mut found = Vec::new();
        let out = replace_mentions(&text, |user| {
            let (name, jid) = self.mention_target(user);
            found.push(dto::Mention {
                name: name.clone().unwrap_or_else(|| user.to_owned()),
                jid,
            });
            name
        });
        self.mentions.extend(found);
        out
    }

    fn content(&mut self, content: core::MessageContent, from_me: bool) -> dto::MessageContent {
        use core::MessageContent as C;
        match content {
            C::Text(text) => dto::MessageContent::Text {
                text: self.with_mention_names(text),
            },
            C::Media(mut media) => {
                media.caption = media.caption.map(|c| self.with_mention_names(c));
                dto::MessageContent::Media {
                    media: self.media(media, from_me),
                }
            }
            C::Location {
                latitude,
                longitude,
                name,
            } => dto::MessageContent::Location {
                latitude,
                longitude,
                name,
            },
            C::ContactCard {
                display_name,
                vcard,
            } => dto::MessageContent::ContactCard {
                display_name,
                vcard,
            },
            C::Revoked => dto::MessageContent::Revoked,
            C::System(text) => dto::MessageContent::System { text },
            C::Unsupported(what) => dto::MessageContent::Unsupported { what },
        }
    }

    pub fn media(&self, media: core::Media, from_me: bool) -> dto::Media {
        let local = media.local_path.as_deref().filter(|p| p.is_file());
        let local_url = local.and_then(|path| self.local_url(path, from_me));
        let mut duration_secs = media.duration_secs;
        let mut waveform = emberzap_wa::voice_waveform(&media).map(|w| w.to_vec());
        if waveform.is_none()
            && media.kind == core::MediaKind::Voice
            && let Some(path) = local
            && let Some(info) = self.probe_cached(path)
        {
            waveform = Some(info.waveform);
            duration_secs = duration_secs.or(Some(info.duration_secs));
        }
        let has_audio = emberzap_wa::sticker_has_audio(&media);
        dto::Media {
            has_audio,
            kind: media_kind(media.kind),
            mime: media.mime,
            file_name: media.file_name,
            size: media.size,
            caption: media.caption,
            duration_secs,
            width: media.width,
            height: media.height,
            thumbnail: media.thumbnail.as_deref().map(data_url),
            local_path: local.map(|p| p.to_string_lossy().into_owned()),
            local_url,
            waveform,
        }
    }

    /// Recebidas ficam em `media/`; as enviadas podem apontar para o arquivo original.
    fn local_url(&self, path: &Path, from_me: bool) -> Option<String> {
        if from_me {
            self.state.assets.url_for_sent(self.app, path)
        } else {
            self.state.assets.url(path)
        }
    }

    /// `probe` decodifica o arquivo inteiro: uma vez por arquivo (notas de voz são curtas).
    fn probe_cached(&self, path: &Path) -> Option<WaveInfo> {
        if let Some(cached) = lock(&self.state.waveforms).get(path) {
            return cached.clone();
        }
        let info = match emberzap_media::probe(path) {
            Ok(info) => Some(WaveInfo {
                waveform: info.waveform.to_vec(),
                duration_secs: info.duration_secs,
            }),
            Err(err) => {
                log::debug!("probe de {} falhou: {err:#}", path.display());
                None
            }
        };
        lock(&self.state.waveforms).insert(path.to_owned(), info.clone());
        info
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_url_detects_mime() {
        assert!(data_url(&[0xFF, 0xD8, 0xFF]).starts_with("data:image/jpeg;base64,/9j/"));
        assert!(data_url(b"\x89PNG\r\n").starts_with("data:image/png;base64,"));
        assert!(data_url(b"RIFF\0\0\0\0WEBPVP8 ").starts_with("data:image/webp;base64,"));
    }

    #[test]
    fn muted_forever_is_js_safe() {
        assert_eq!(muted_until(Some(i64::MAX)), Some(dto::MAX_SAFE_INTEGER));
        assert_eq!(muted_until(Some(10)), Some(10));
        assert_eq!(muted_until(None), None);
    }

    #[test]
    fn preview_parts_have_no_emoji_and_pick_the_right_text() {
        use dto::LastMessageKind as K;
        let media = |kind, caption: Option<&str>, file: Option<&str>| {
            core::MessageContent::Media(core::Media {
                kind,
                mime: String::new(),
                file_name: file.map(str::to_owned),
                size: None,
                caption: caption.map(str::to_owned),
                duration_secs: Some(9),
                width: None,
                height: None,
                thumbnail: None,
                local_path: None,
                opaque: Vec::new(),
            })
        };
        assert_eq!(
            preview_parts(&core::MessageContent::Text("\n  oi  \nmundo".into())),
            (K::Text, Some("oi".into()), None)
        );
        assert_eq!(
            preview_parts(&media(core::MediaKind::Image, None, Some("x.jpg"))),
            (K::Image, None, None)
        );
        assert_eq!(
            preview_parts(&media(core::MediaKind::Video, Some("gol"), None)),
            (K::Video, Some("gol".into()), Some(9))
        );
        assert_eq!(
            preview_parts(&media(core::MediaKind::Document, Some(" "), Some("a.pdf"))),
            (K::Document, Some("a.pdf".into()), None)
        );
        assert_eq!(
            preview_parts(&media(core::MediaKind::Voice, None, None)),
            (K::Voice, None, Some(9))
        );
        assert_eq!(
            preview_parts(&core::MessageContent::Location {
                latitude: 0.0,
                longitude: 0.0,
                name: Some("Casa".into())
            }),
            (K::Location, Some("Casa".into()), None)
        );
        assert_eq!(
            preview_parts(&core::MessageContent::Revoked),
            (K::Revoked, None, None)
        );
        let long = "a".repeat(500);
        assert_eq!(
            preview_parts(&core::MessageContent::Text(long))
                .1
                .map(|t| t.len()),
            Some(PREVIEW_CHARS)
        );
    }

    #[test]
    fn mentions_become_saved_names() {
        let names = |u: &str| (u == "5511999990001").then(|| "Ana Souza".to_owned());
        assert_eq!(
            replace_mentions("oi @5511999990001, tudo bem?", names),
            "oi @\u{2068}Ana Souza\u{2069}, tudo bem?"
        );
        // Desconhecido fica o número (marcado como menção); e-mail (colado a letra) e
        // número curto não mexem.
        assert_eq!(
            replace_mentions("@262920885780602 ok", names),
            "@\u{2068}262920885780602\u{2069} ok"
        );
        assert_eq!(
            replace_mentions("ana@5511999990001", names),
            "ana@5511999990001"
        );
        assert_eq!(replace_mentions("@12 e @", names), "@12 e @");
    }

    #[test]
    fn first_name_keeps_numbers() {
        assert_eq!(first_name("Ana Beatriz"), "Ana");
        assert_eq!(first_name("  Mãe ❤️ "), "Mãe");
        assert_eq!(first_name("+5511988887777"), "+5511988887777");
    }

    #[test]
    fn same_user_ignores_device_and_server() {
        assert!(same_user("5511@s.whatsapp.net", "5511:3@s.whatsapp.net"));
        assert!(!same_user("5511@s.whatsapp.net", "5512@s.whatsapp.net"));
    }
}
