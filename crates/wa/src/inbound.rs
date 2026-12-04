//! Eventos vindos do WhatsApp: mensagens, recibos, presença, app state e
//! grupos, gravados no armazenamento com aviso à interface.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use emberzap_core::{
    ChatActivity, ChatKind, ChatPatch, ConnectionState, Contact, Event, Message, MessageContent,
    MessageKey, MessageStatus,
};
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use whatsapp_rust::types::events::{
    DecryptFailMode, DeleteMessageForMeUpdate, Event as WaEvent, GroupUpdate, InboundMessage,
    Receipt, ServerAck, UnavailableType, UndecryptableMessage,
};
use whatsapp_rust::types::message::MessageInfo;
use whatsapp_rust::types::presence::{ChatPresence, ChatPresenceMedia, ReceiptType};
use whatsapp_rust::wacore::stanza::groups::GroupNotificationAction;
use whatsapp_rust::wacore_binary::JidExt as _;
use whatsapp_rust::{Jid, Server};

use crate::convert::{self, Converted, TargetKey};
use crate::ctx::Ctx;
use crate::history;
use crate::jids::{LidMap, OwnIds, parse_bare};
use crate::outbound;
use crate::session::SessionState;

/// Acima disto um lote de mensagens é gravado fora das threads assíncronas.
const LARGE_BATCH: usize = 20;

pub(crate) struct Inbound {
    ctx: Ctx,
    state: Arc<SessionState>,
}

/// O que um evento mudou, para avisar a interface uma vez só.
#[derive(Default)]
struct Changes {
    chats: BTreeSet<String>,
    chat_list: bool,
    contacts: bool,
    statuses: bool,
}

impl Changes {
    fn message(&mut self, chat: &str) {
        self.chats.insert(chat.to_owned());
        self.chat_list = true;
    }
}

impl Inbound {
    pub(crate) fn new(ctx: Ctx, state: Arc<SessionState>) -> Self {
        Self { ctx, state }
    }

    pub(crate) async fn run(self, mut events: mpsc::UnboundedReceiver<Arc<WaEvent>>) {
        while let Some(event) = events.recv().await {
            self.handle(&event).await;
        }
    }

    fn flush(&self, changes: Changes) {
        for chat in changes.chats {
            self.ctx.emit(Event::MessagesChanged { chat });
        }
        if changes.chat_list {
            self.ctx.emit(Event::ChatsChanged);
        }
        if changes.contacts {
            self.ctx.emit(Event::ContactsChanged);
        }
        if changes.statuses {
            self.ctx.emit(Event::StatusChanged);
        }
    }

    fn store_failed(&self, what: &str, error: impl std::fmt::Display) {
        self.ctx.error(&format!("armazenamento ({what})"), error);
    }

    async fn handle(&self, event: &WaEvent) {
        match event {
            WaEvent::PairingQrCode(qr) => self.state.set(ConnectionState::WaitingForQr {
                code: qr.code.clone(),
                expires_in_secs: qr.timeout.as_secs(),
            }),
            WaEvent::PairingCode(pc) => self.state.set(ConnectionState::PairingCode {
                code: pc.code.clone(),
                expires_in_secs: pc.timeout.as_secs(),
            }),
            WaEvent::PairingQrCodesExhausted(_) => self.state.set(ConnectionState::Offline {
                reason: "O QR code expirou".to_owned(),
            }),
            WaEvent::PairSuccess(_) => self.state.on_pair_success(),
            WaEvent::PairError(e) => self.ctx.error("pareamento", &e.error),
            WaEvent::Connected(_) => {
                self.state.on_connected();
                self.emit_account(None);
                self.refresh_group_names();
                crate::status::on_connected(&self.ctx);
                crate::storage::on_connected(&self.ctx);
                crate::channels::on_connected(&self.ctx);
            }
            WaEvent::SelfPushNameUpdated(update) => {
                self.emit_account(Some(update.new_name.clone()));
            }
            WaEvent::DeleteMessageForMeUpdate(u) => self.on_delete_for_me(u).await,
            WaEvent::ClearChatUpdate(u) => {
                let jid = self.normalize_one(&u.jid).await;
                if !matches!(self.ctx.store.get_chat(&jid), Ok(Some(_))) {
                    return;
                }
                let up_to = u
                    .action
                    .message_range
                    .as_option()
                    .and_then(|range| range.last_message_timestamp)
                    .map(convert::seconds_from_ts);
                match self.ctx.store.clear_chat(&jid, up_to) {
                    Ok(()) => {
                        self.ctx.emit(Event::MessagesChanged { chat: jid });
                        self.ctx.emit(Event::ChatsChanged);
                    }
                    Err(e) => self.store_failed("limpar conversa", e),
                }
            }
            WaEvent::PictureUpdate(u) => {
                let jid = self.normalize_one(&u.jid).await;
                let removed = u.removed;
                let ctx = self.ctx.clone();
                // Foto nova só é baixada para quem já aparece no app; o resto
                // fica para quando a interface pedir (`FetchAvatar`).
                let known = matches!(ctx.store.get_chat(&jid), Ok(Some(_)))
                    || matches!(ctx.store.get_contact(&jid), Ok(Some(c)) if c.avatar_path.is_some());
                tokio::spawn(async move {
                    let result = if removed {
                        outbound::forget_avatar(&ctx, &jid).await
                    } else if known {
                        outbound::fetch_avatar(&ctx, jid).await
                    } else {
                        Ok(())
                    };
                    if let Err(e) = result {
                        log::debug!("foto de perfil não atualizada: {e:#}");
                    }
                });
            }
            WaEvent::DisappearingModeChanged(change) => {
                let jid = self.normalize_one(&change.from).await;
                // É o padrão da pessoa para conversas NOVAS; numa conversa que
                // já tem mensagens vale o que foi combinado nela (chega como
                // mensagem de protocolo), então só a conversa vazia adota.
                if matches!(self.ctx.store.get_chat(&jid), Ok(Some(c)) if c.last_ts == 0) {
                    match self
                        .ctx
                        .store
                        .set_chat_ephemeral(&jid, Some(change.duration))
                    {
                        Ok(()) => self.ctx.emit(Event::ChatsChanged),
                        Err(e) => self.store_failed("mensagens temporárias", e),
                    }
                }
            }
            WaEvent::Disconnected(d) => {
                let state = if d.reason.is_clean_shutdown() {
                    ConnectionState::Connecting
                } else {
                    ConnectionState::Offline {
                        reason: format!("Conexão perdida: {}", d.reason),
                    }
                };
                self.state.on_disconnected(state);
            }
            // LoggedOut, StreamReplaced, banimento e afins já foram tratados
            // em linha pelo `Forwarder` da sessão.
            WaEvent::AppStateSyncFailed(failed) => {
                log::warn!(
                    "app state sem sincronizar: fatais={:?} recuperáveis={:?}",
                    failed.fatal,
                    failed.retryable
                );
            }
            WaEvent::OfflineSyncPreview(preview) => self.state.on_offline_preview(preview.total),
            WaEvent::OfflineSyncCompleted(_) => self.state.on_offline_completed(),
            WaEvent::Messages(batch) => {
                let mut changes = Changes::default();
                let process = async {
                    for message in batch {
                        self.on_message(message, &mut changes).await;
                    }
                };
                if batch.len() > LARGE_BATCH {
                    // Lote grande da fila offline: muitas gravações síncronas no
                    // SQLite; a thread sai do pool assíncrono enquanto isso.
                    tokio::task::block_in_place(|| Handle::current().block_on(process));
                } else {
                    process.await;
                }
                self.flush(changes);
            }
            WaEvent::UndecryptableMessage(u) => self.on_undecryptable(u).await,
            WaEvent::Receipt(receipt) => self.on_receipt(receipt).await,
            WaEvent::ServerAck(ack) => self.on_server_ack(ack).await,
            WaEvent::ChatPresence(p) => {
                let mut lids = self.lid_map();
                lids.resolve(&self.ctx.client, &[&p.source.chat, &p.source.sender])
                    .await;
                let activity = match (p.state, p.media) {
                    (ChatPresence::Composing, ChatPresenceMedia::Audio) => ChatActivity::Recording,
                    (ChatPresence::Composing, ChatPresenceMedia::Text) => ChatActivity::Typing,
                    (ChatPresence::Paused, _) => ChatActivity::Idle,
                };
                self.ctx.emit(Event::Activity {
                    chat: lids.normalize(&p.source.chat),
                    participant: lids.normalize(&p.source.sender),
                    activity,
                });
            }
            WaEvent::Presence(p) => {
                let mut lids = self.lid_map();
                lids.resolve(&self.ctx.client, &[&p.from]).await;
                self.ctx.emit(Event::Presence {
                    jid: lids.normalize(&p.from),
                    online: !p.unavailable,
                    last_seen: p.last_seen.map(|t| t.timestamp()),
                });
            }
            WaEvent::PushNameUpdate(update) => {
                let jid = self.normalize_one(&update.jid).await;
                let contact = Contact {
                    jid,
                    name: None,
                    push_name: Some(update.new_push_name.clone()),
                    avatar_path: None,
                };
                match self.ctx.store.upsert_contact(&contact) {
                    Ok(()) => self.ctx.emit(Event::ContactsChanged),
                    Err(e) => self.store_failed("contato", e),
                }
            }
            WaEvent::ContactUpdate(update) => {
                let mut lids = self.lid_map();
                let action = &update.action;
                if let Some(pn) = action.pn_jid.as_deref().and_then(parse_bare) {
                    lids.learn_pair(&update.jid, &pn);
                }
                if let Some(lid) = action.lid_jid.as_deref().and_then(parse_bare) {
                    lids.learn_pair(&update.jid, &lid);
                }
                lids.resolve(&self.ctx.client, &[&update.jid]).await;
                self.merge_lids(&lids, None);
                let name = action
                    .full_name
                    .clone()
                    .or_else(|| action.first_name.clone())
                    .filter(|n| !n.trim().is_empty());
                let contact = Contact {
                    jid: lids.normalize(&update.jid),
                    name,
                    push_name: None,
                    avatar_path: None,
                };
                match self.ctx.store.upsert_contact(&contact) {
                    Ok(()) => self.ctx.emit(Event::ContactsChanged),
                    Err(e) => self.store_failed("contato", e),
                }
            }
            WaEvent::PinUpdate(u) => {
                let patch = ChatPatch {
                    pinned: Some(u.action.pinned.unwrap_or(false)),
                    ..Default::default()
                };
                self.patch_existing(&u.jid, &patch).await;
            }
            WaEvent::MuteUpdate(u) => {
                let muted_until = if u.action.muted == Some(true) {
                    convert::mute_until(u.action.mute_end_timestamp.unwrap_or(-1))
                } else {
                    None
                };
                let patch = ChatPatch {
                    muted_until: Some(muted_until),
                    ..Default::default()
                };
                self.patch_existing(&u.jid, &patch).await;
            }
            WaEvent::ArchiveUpdate(u) => {
                let patch = ChatPatch {
                    archived: Some(u.action.archived.unwrap_or(false)),
                    ..Default::default()
                };
                self.patch_existing(&u.jid, &patch).await;
            }
            WaEvent::MarkChatAsReadUpdate(u) => {
                let jid = self.normalize_one(&u.jid).await;
                let unread = if u.action.read == Some(false) {
                    let current = self
                        .ctx
                        .store
                        .get_chat(&jid)
                        .ok()
                        .flatten()
                        .map_or(0, |c| c.unread);
                    current.max(1)
                } else {
                    0
                };
                let patch = ChatPatch {
                    unread: Some(unread),
                    ..Default::default()
                };
                self.patch_existing(&u.jid, &patch).await;
            }
            WaEvent::UserStatusMuteUpdate(u) => {
                let jid = self.normalize_one(&u.jid).await;
                crate::status::on_mute_update(&self.ctx, &jid, u.muted);
            }
            WaEvent::DeleteChatUpdate(u) => {
                let jid = self.normalize_one(&u.jid).await;
                match self.ctx.store.delete_chat(&jid) {
                    Ok(()) => self.ctx.emit(Event::ChatsChanged),
                    Err(e) => self.store_failed("apagar conversa", e),
                }
            }
            WaEvent::GroupUpdate(update) => self.on_group_update(update).await,
            WaEvent::IdentityChange(change) => {
                let mut lids = self.lid_map();
                if let Some(lid) = &change.lid_user {
                    lids.learn_pair(&change.user, lid);
                }
                lids.resolve(&self.ctx.client, &[&change.user]).await;
                let jid = lids.normalize(&change.user);
                // Grupos e a própria conta não têm aviso de código de segurança.
                if ChatKind::from_jid(&jid) == ChatKind::Direct
                    && !OwnIds::from_client(&self.ctx.client).is_me(&jid)
                {
                    self.ctx.emit(Event::IdentityChanged { jid });
                }
            }
            WaEvent::HistorySync(lazy) => {
                history::import(&self.ctx, lazy).await;
                self.state.on_history_chunk(lazy.progress());
                self.refresh_group_names();
            }
            WaEvent::IncomingCall(_) | WaEvent::MissedCall(_) | WaEvent::CallEndedElsewhere(_) => {
                crate::calls::on_event(&self.ctx, event).await;
            }
            WaEvent::StarUpdate(_)
            | WaEvent::LabelEditUpdate(_)
            | WaEvent::LabelAssociationUpdate(_) => {
                crate::chat_menu::on_event(&self.ctx, event).await;
            }
            _ => {}
        }
    }

    fn lid_map(&self) -> LidMap {
        let mut map = LidMap::default();
        OwnIds::from_client(&self.ctx.client).teach(&mut map);
        map
    }

    async fn normalize_one(&self, jid: &Jid) -> String {
        let mut lids = self.lid_map();
        lids.resolve(&self.ctx.client, &[jid]).await;
        self.merge_lids(&lids, None);
        lids.normalize(jid)
    }

    /// Junta conversas `@lid` cujo número o mapa acabou de revelar. Com
    /// `changes`, o aviso à interface vai junto com o resto do evento.
    fn merge_lids(&self, lids: &LidMap, changes: Option<&mut Changes>) {
        let merged = self.ctx.merge_lid_chats(lids);
        if merged.is_empty() {
            return;
        }
        match changes {
            Some(changes) => {
                for chat in &merged {
                    changes.message(chat);
                }
                changes.contacts = true;
            }
            None => {
                for chat in merged {
                    self.ctx.emit(Event::MessagesChanged { chat });
                }
                self.ctx.emit(Event::ChatsChanged);
                self.ctx.emit(Event::ContactsChanged);
            }
        }
    }

    /// Conta pareada para a interface; sem número conhecido não há o que dizer.
    fn emit_account(&self, push_name: Option<String>) {
        let Some(pn) = self.ctx.client.pn() else {
            return;
        };
        let push_name = push_name
            .unwrap_or_else(|| self.ctx.client.push_name())
            .trim()
            .to_owned();
        self.ctx.emit(Event::Account {
            jid: pn.to_non_ad_string(),
            push_name: Some(push_name).filter(|n| !n.is_empty()),
        });
    }

    async fn on_delete_for_me(&self, u: &DeleteMessageForMeUpdate) {
        let chat = self.normalize_one(&u.chat_jid).await;
        let key = MessageKey {
            chat: chat.clone(),
            id: u.message_id.clone(),
            from_me: u.from_me,
        };
        let local_path = match self.ctx.store.get_message(&key) {
            Ok(Some(message)) => match message.content {
                MessageContent::Media(media) => media.local_path,
                _ => None,
            },
            Ok(None) => return,
            Err(e) => {
                self.store_failed("buscar mensagem", e);
                return;
            }
        };
        match self.ctx.store.delete_message(&key) {
            Ok(()) => {
                if let Some(path) = local_path {
                    outbound::remove_media_file(&self.ctx, path).await;
                }
                self.ctx.emit(Event::MessagesChanged { chat });
                self.ctx.emit(Event::ChatsChanged);
            }
            Err(e) => self.store_failed("apagar mensagem", e),
        }
    }

    /// Aplica um patch vindo do app state. Um LID sem número conhecido só é
    /// aplicado se a conversa já existir, para não criar conversas fantasmas.
    async fn patch_existing(&self, jid: &Jid, patch: &ChatPatch) {
        let normalized = self.normalize_one(jid).await;
        if normalized.ends_with("@lid")
            && !matches!(self.ctx.store.get_chat(&normalized), Ok(Some(_)))
        {
            return;
        }
        match self.ctx.store.patch_chat(&normalized, patch) {
            Ok(()) => self.ctx.emit(Event::ChatsChanged),
            Err(e) => self.store_failed("conversa", e),
        }
    }

    /// Mapa LID → telefone com tudo que a mensagem já informa.
    async fn lids_for_info(&self, info: &MessageInfo, extra: &[String]) -> LidMap {
        let src = &info.source;
        let mut lids = self.lid_map();
        if let Some(alt) = &src.sender_alt {
            lids.learn_pair(&src.sender, alt);
            if !src.is_from_me && !src.chat.is_group() {
                lids.learn_pair(&src.chat, alt);
            }
        }
        if let Some(alt) = &src.recipient_alt {
            if let Some(recipient) = &src.recipient {
                lids.learn_pair(recipient, alt);
            }
            if src.is_from_me && !src.chat.is_group() {
                lids.learn_pair(&src.chat, alt);
            }
        }
        if let Some(pn) = &info.peer_recipient_pn {
            lids.learn_pair(&src.chat, pn);
        }
        lids.resolve(&self.ctx.client, &[&src.chat, &src.sender])
            .await;
        let extra: Vec<&str> = extra.iter().map(String::as_str).collect();
        lids.resolve_strs(&self.ctx.client, &extra).await;
        lids
    }

    async fn on_message(&self, inbound: &InboundMessage, changes: &mut Changes) {
        let info = &inbound.info;
        let src = &info.source;
        if src.chat.is_status_broadcast() {
            let lids = self.lids_for_info(info, &[]).await;
            let own = OwnIds::from_client(&self.ctx.client);
            if crate::status::on_message(&self.ctx, inbound, &lids, &own).await {
                changes.statuses = true;
            }
            return;
        }

        let converted = convert::convert_message(&inbound.message);
        let mut extra = Vec::new();
        match &converted {
            Converted::Content {
                quoted, mentions, ..
            } => {
                extra.extend(quoted.as_ref().map(|q| q.sender.clone()));
                extra.extend(mentions.iter().cloned());
            }
            Converted::Revoke(t) => extra.extend(t.participant.clone()),
            Converted::Edit {
                target: t,
                mentions,
                ..
            } => {
                extra.extend(t.participant.clone());
                extra.extend(mentions.iter().cloned());
            }
            Converted::Reaction { target, .. } | Converted::Pin { target, .. } => {
                extra.extend(target.participant.clone())
            }
            Converted::HdUpgrade { parent, .. } => extra.extend(parent.participant.clone()),
            _ => {}
        }
        let lids = self.lids_for_info(info, &extra).await;
        self.merge_lids(&lids, Some(changes));
        let own = OwnIds::from_client(&self.ctx.client);

        let chat = lids.normalize(&src.chat);
        let kind = ChatKind::from_jid(&chat);
        if kind == ChatKind::Newsletter {
            crate::channels::on_message(&self.ctx, &chat);
        }
        let from_me = src.is_from_me;
        let sender = if from_me {
            own.me_string()
        } else if matches!(kind, ChatKind::Direct | ChatKind::Newsletter) {
            chat.clone()
        } else {
            lids.normalize(&src.sender)
        };
        let timestamp = info.timestamp.timestamp();
        let is_group = kind == ChatKind::Group;

        // Versão HD de uma foto/vídeo: vai para a mensagem principal. Sem ela gravada (chegou
        // só a HD), entra como mensagem comum.
        let converted = match converted {
            Converted::HdUpgrade { parent, content } => {
                match self.target_key(&chat, &parent, from_me, is_group, &own) {
                    Some(key) => {
                        self.apply_hd(&key, content, changes);
                        return;
                    }
                    None => Converted::Content {
                        content,
                        quoted: None,
                        mentions: Vec::new(),
                        link: None,
                    },
                }
            }
            other => other,
        };

        match converted {
            Converted::Ignore | Converted::HdUpgrade { .. } => {}
            Converted::Ephemeral(seconds) => {
                // Em grupo o aviso vem pela notificação do grupo; repetir aqui
                // daria dois avisos iguais.
                if !is_group {
                    let message = Message {
                        key: MessageKey {
                            chat: chat.clone(),
                            id: info.id.clone(),
                            from_me,
                        },
                        sender: sender.clone(),
                        sender_name: None,
                        timestamp,
                        content: MessageContent::System(convert::ephemeral_notice(seconds)),
                        status: MessageStatus::Delivered,
                        quoted: None,
                        reactions: Vec::new(),
                        edited: false,
                    };
                    if let Err(e) = self.ctx.store.upsert_message(&message) {
                        self.store_failed("aviso de mensagens temporárias", e);
                    }
                }
                match self.ctx.store.set_chat_ephemeral(&chat, Some(seconds)) {
                    Ok(()) => changes.message(&chat),
                    Err(e) => self.store_failed("mensagens temporárias", e),
                }
            }
            Converted::Content {
                mut content,
                quoted,
                mentions,
                link,
            } => {
                convert::rewrite_mentions(&mut content, &mentions, &lids);
                if let Some(link) = &link {
                    let key = MessageKey {
                        chat: chat.clone(),
                        id: info.id.clone(),
                        from_me,
                    };
                    if let Err(e) = self.ctx.store.set_link_preview(&key, link) {
                        self.store_failed("prévia do link", e);
                    }
                }
                let quoted = quoted.map(|mut q| {
                    q.sender = if q.sender.is_empty() {
                        chat.clone()
                    } else {
                        lids.normalize_str(&q.sender)
                    };
                    q.chat = q
                        .chat
                        .map(|c| lids.normalize_str(&c))
                        .filter(|c| *c != chat);
                    q
                });
                let push_name = Some(info.push_name.trim().to_owned()).filter(|n| !n.is_empty());
                let message = Message {
                    key: MessageKey {
                        chat: chat.clone(),
                        id: info.id.clone(),
                        from_me,
                    },
                    sender: sender.clone(),
                    sender_name: if from_me { None } else { push_name.clone() },
                    timestamp,
                    content,
                    status: if from_me {
                        MessageStatus::Sent
                    } else {
                        MessageStatus::Delivered
                    },
                    quoted,
                    reactions: Vec::new(),
                    edited: false,
                };
                match self.ctx.store.upsert_message(&message) {
                    Ok(is_new) => {
                        // Mensagens do histórico entram por outro caminho; aqui
                        // é ao vivo ou fila offline, ambas ainda não vistas.
                        if is_new
                            && !from_me
                            && let Err(e) = self.ctx.store.add_unread(&chat, 1)
                        {
                            self.store_failed("não lidas", e);
                        }
                        if is_new {
                            crate::autodownload::on_new_message(&self.ctx, &message);
                        }
                        crate::chat_menu::record_forwarded(
                            &self.ctx,
                            &message.key,
                            &inbound.message,
                        );
                        changes.message(&chat);
                    }
                    Err(e) => self.store_failed("mensagem", e),
                }
                if !from_me
                    && let Some(push_name) = push_name
                    && self.remember_push_name(&sender, &push_name)
                {
                    changes.contacts = true;
                }
                if is_group {
                    self.ensure_group_name(&chat);
                }
            }
            Converted::Revoke(target) => {
                if let Some(key) = self.target_key(&chat, &target, from_me, is_group, &own) {
                    match self
                        .ctx
                        .store
                        .set_message_content(&key, &MessageContent::Revoked, false)
                    {
                        Ok(()) => changes.message(&chat),
                        Err(e) => self.store_failed("apagar mensagem", e),
                    }
                }
            }
            Converted::Edit {
                target,
                mut content,
                mentions,
            } => {
                convert::rewrite_mentions(&mut content, &mentions, &lids);
                if let Some(key) = self.target_key(&chat, &target, from_me, is_group, &own) {
                    match self.ctx.store.set_message_content(&key, &content, true) {
                        Ok(()) => changes.message(&chat),
                        Err(e) => self.store_failed("editar mensagem", e),
                    }
                }
            }
            Converted::Reaction {
                target,
                emoji,
                ts_ms,
            } => {
                if let Some(key) = self.target_key(&chat, &target, from_me, is_group, &own) {
                    let ts = ts_ms.map_or(timestamp, |ms| ms / 1000);
                    match self
                        .ctx
                        .store
                        .set_reaction(&key, &sender, emoji.as_deref(), ts)
                    {
                        Ok(()) => {
                            changes.message(&chat);
                            // Só reação nova de outra pessoa a uma mensagem da conta vira
                            // notificação (a interface decide se mostra).
                            if key.from_me
                                && !from_me
                                && let Some(emoji) = emoji.clone().filter(|e| !e.is_empty())
                            {
                                self.ctx.emit(Event::ReactionReceived {
                                    key: key.clone(),
                                    sender: sender.clone(),
                                    emoji,
                                });
                            }
                        }
                        Err(e) => self.store_failed("reação", e),
                    }
                }
            }
            Converted::Pin {
                target,
                pinned,
                duration_secs,
                ts_ms,
            } => {
                if let Some(key) = self.target_key(&chat, &target, from_me, is_group, &own) {
                    let at = ts_ms.map_or(timestamp, |ms| ms / 1000);
                    let until = pinned.then(|| convert::pin_until(at, duration_secs));
                    match self.ctx.store.set_pin(&key, at, until) {
                        Ok(()) => changes.message(&chat),
                        Err(e) => self.store_failed("mensagem fixada", e),
                    }
                }
            }
        }
    }

    /// Troca a mídia da mensagem principal pela versão HD e baixa a nova, se for o caso.
    fn apply_hd(&self, key: &MessageKey, content: MessageContent, changes: &mut Changes) {
        let MessageContent::Media(media) = content else {
            return;
        };
        match self.ctx.store.upgrade_media(key, &media) {
            Ok(true) => {
                if let Ok(Some(message)) = self.ctx.store.get_message(key) {
                    crate::autodownload::on_new_message(&self.ctx, &message);
                }
                changes.message(&key.chat);
            }
            Ok(false) => {}
            Err(e) => self.store_failed("mídia em HD", e),
        }
    }

    /// Chave da mensagem alvo já gravada; tenta as duas autorias porque o
    /// `from_me` do protocolo nem sempre é confiável em grupos LID.
    fn target_key(
        &self,
        chat: &str,
        target: &TargetKey,
        carrier_from_me: bool,
        is_group: bool,
        own: &OwnIds,
    ) -> Option<MessageKey> {
        let participant_is_me = target.participant.as_deref().is_some_and(|p| own.is_me(p));
        let from_me =
            convert::target_from_me(carrier_from_me, target.from_me, participant_is_me, is_group);
        for candidate in [from_me, !from_me] {
            let key = MessageKey {
                chat: chat.to_owned(),
                id: target.id.clone(),
                from_me: candidate,
            };
            match self.ctx.store.get_message(&key) {
                Ok(Some(_)) => return Some(key),
                Ok(None) => {}
                Err(e) => {
                    self.store_failed("buscar mensagem", e);
                    return None;
                }
            }
        }
        log::debug!("mensagem alvo {} não encontrada", target.id);
        None
    }

    /// Grava o push name se mudou; `true` quando gravou.
    fn remember_push_name(&self, jid: &str, push_name: &str) -> bool {
        if let Ok(Some(contact)) = self.ctx.store.get_contact(jid)
            && contact.push_name.as_deref() == Some(push_name)
        {
            return false;
        }
        let contact = Contact {
            jid: jid.to_owned(),
            name: None,
            push_name: Some(push_name.to_owned()),
            avatar_path: None,
        };
        match self.ctx.store.upsert_contact(&contact) {
            Ok(()) => true,
            Err(e) => {
                self.store_failed("contato", e);
                false
            }
        }
    }

    async fn on_undecryptable(&self, u: &UndecryptableMessage) {
        if u.decrypt_fail_mode == DecryptFailMode::Hide || u.info.source.chat.is_status_broadcast()
        {
            return;
        }
        let info = &u.info;
        let lids = self.lids_for_info(info, &[]).await;
        let chat = lids.normalize(&info.source.chat);
        let from_me = info.source.is_from_me;
        let key = MessageKey {
            chat: chat.clone(),
            id: info.id.clone(),
            from_me,
        };
        if matches!(self.ctx.store.get_message(&key), Ok(Some(_))) {
            return;
        }
        let text = if u.is_unavailable && u.unavailable_type == UnavailableType::ViewOnce {
            "Mensagem de visualização única: abra no celular"
        } else {
            "Aguardando mensagem. Isso pode levar alguns instantes."
        };
        let kind = ChatKind::from_jid(&chat);
        let sender = if from_me {
            OwnIds::from_client(&self.ctx.client).me_string()
        } else if kind == ChatKind::Group {
            lids.normalize(&info.source.sender)
        } else {
            chat.clone()
        };
        let message = Message {
            key,
            sender,
            sender_name: None,
            timestamp: info.timestamp.timestamp(),
            content: MessageContent::Unsupported(text.to_owned()),
            status: MessageStatus::Delivered,
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        };
        match self.ctx.store.upsert_message(&message) {
            Ok(is_new) => {
                if is_new
                    && !from_me
                    && let Err(e) = self.ctx.store.add_unread(&chat, 1)
                {
                    self.store_failed("não lidas", e);
                }
                self.ctx.emit(Event::MessagesChanged { chat });
                self.ctx.emit(Event::ChatsChanged);
            }
            Err(e) => self.store_failed("mensagem", e),
        }
    }

    async fn on_receipt(&self, receipt: &Receipt) {
        let src = &receipt.source;
        if src.chat.is_status_broadcast() {
            crate::status::on_receipt(&self.ctx, receipt);
            return;
        }
        let mut lids = self.lid_map();
        if let Some(alt) = &src.sender_alt {
            lids.learn_pair(&src.sender, alt);
            if !src.chat.is_group() {
                lids.learn_pair(&src.chat, alt);
            }
        }
        lids.resolve(&self.ctx.client, &[&src.chat, &src.sender])
            .await;
        self.merge_lids(&lids, None);
        let chat = lids.normalize(&src.chat);

        if receipt.r#type == ReceiptType::PlayedSelf {
            // Áudios recebidos ouvidos em outro aparelho da conta (ex.: no celular).
            let mut changed = false;
            for id in &receipt.message_ids {
                let key = MessageKey {
                    chat: chat.clone(),
                    id: id.clone(),
                    from_me: false,
                };
                match self
                    .ctx
                    .store
                    .set_message_status(&key, MessageStatus::Played)
                {
                    Ok(()) => changed = true,
                    Err(e) => self.store_failed("áudio ouvido", e),
                }
            }
            if changed {
                self.ctx.emit(Event::MessagesChanged { chat });
            }
            return;
        }
        if receipt.r#type == ReceiptType::ReadSelf {
            // Lidas em outro aparelho da conta.
            if matches!(self.ctx.store.get_chat(&chat), Ok(Some(_))) {
                let patch = ChatPatch {
                    unread: Some(0),
                    ..Default::default()
                };
                match self.ctx.store.patch_chat(&chat, &patch) {
                    Ok(()) => self.ctx.emit(Event::ChatsChanged),
                    Err(e) => self.store_failed("não lidas", e),
                }
            }
            return;
        }
        if src.is_from_me {
            return;
        }
        let Some(status) = convert::receipt_status(&receipt.r#type) else {
            return;
        };
        // Quem mandou o recibo: em grupo, o participante; em conversa direta, o contato.
        let participant = if src.chat.is_group() {
            lids.normalize(&src.sender)
        } else {
            chat.clone()
        };
        let at = receipt.timestamp.timestamp();
        // Em grupo o status só avança quando todos chegam lá (tiques azuis = todos leram).
        let members = if src.chat.is_group() {
            Some(self.group_member_count(&src.chat).await)
        } else {
            None
        };
        let mut changed = false;
        for id in &receipt.message_ids {
            let key = MessageKey {
                chat: chat.clone(),
                id: id.clone(),
                from_me: true,
            };
            if let Err(e) = self
                .ctx
                .store
                .record_receipt(&key, &participant, status, at)
            {
                self.store_failed("recibo", e);
            }
            let status = match members {
                None => Some(status),
                // Sem a lista do grupo: no máximo "entregue", nunca azul por um só.
                Some(None) => Some(status.min(MessageStatus::Delivered)),
                Some(Some(n)) => match self.ctx.store.message_receipts(&key) {
                    Ok(receipts) => emberzap_core::chat_menu::group_status(&receipts, n),
                    Err(e) => {
                        self.store_failed("recibos", e);
                        None
                    }
                },
            };
            let Some(status) = status else {
                continue;
            };
            match self.ctx.store.set_message_status(&key, status) {
                Ok(()) => changed = true,
                Err(e) => self.store_failed("status", e),
            }
        }
        if changed {
            self.ctx.emit(Event::MessagesChanged { chat });
        }
    }

    async fn on_server_ack(&self, ack: &ServerAck) {
        if ack.class.as_deref() != Some("message") {
            return;
        }
        let Some(from) = &ack.from else {
            return;
        };
        let chat = self.normalize_one(from).await;
        let status = if ack.error.is_some() {
            MessageStatus::Failed
        } else {
            MessageStatus::Sent
        };
        let key = MessageKey {
            chat: chat.clone(),
            id: ack.id.clone(),
            from_me: true,
        };
        // Só existe se a mensagem foi enviada por este aparelho.
        if !matches!(self.ctx.store.get_message(&key), Ok(Some(_))) {
            return;
        }
        match self.ctx.store.set_message_status(&key, status) {
            Ok(()) => self.ctx.emit(Event::MessagesChanged { chat }),
            Err(e) => self.store_failed("status", e),
        }
    }

    async fn on_group_update(&self, update: &GroupUpdate) {
        let chat = update.group_jid.to_non_ad_string();
        let mut lids = self.lid_map();
        let participants: Vec<Jid> = match &update.action {
            GroupNotificationAction::Add { participants, .. }
            | GroupNotificationAction::Remove { participants, .. } => {
                for p in participants {
                    if let Some(pn) = &p.phone_number {
                        lids.learn_pair(&p.jid, pn);
                    }
                }
                participants.iter().map(|p| p.jid.clone()).collect()
            }
            _ => Vec::new(),
        };
        if let (Some(participant), Some(pn)) = (&update.participant, &update.participant_pn) {
            lids.learn_pair(participant, pn);
        }
        let to_resolve: Vec<&Jid> = participants
            .iter()
            .chain(update.participant.iter())
            .collect();
        lids.resolve(&self.ctx.client, &to_resolve).await;
        let names = |jids: &[Jid]| -> String {
            let names: Vec<String> = jids
                .iter()
                .map(|j| self.ctx.store.display_name(&lids.normalize(j)))
                .collect();
            names.join(", ")
        };
        let actor_is = |jids: &[Jid]| {
            update
                .participant
                .as_ref()
                .is_some_and(|actor| jids.len() == 1 && jids[0].user == actor.user)
        };

        let text = match &update.action {
            GroupNotificationAction::Subject { subject, .. } => {
                let patch = ChatPatch {
                    name: Some(subject.clone()),
                    ..Default::default()
                };
                if let Err(e) = self.ctx.store.patch_chat(&chat, &patch) {
                    self.store_failed("nome do grupo", e);
                }
                Some(format!("Nome do grupo alterado para \"{subject}\""))
            }
            GroupNotificationAction::Create { .. } => {
                self.ensure_group_name(&chat);
                Some("Grupo criado".to_owned())
            }
            GroupNotificationAction::Add { .. } if actor_is(&participants) => {
                Some(format!("{} entrou no grupo", names(&participants)))
            }
            GroupNotificationAction::Add { .. } => {
                Some(format!("{} foi adicionado", names(&participants)))
            }
            GroupNotificationAction::Remove { .. } if actor_is(&participants) => {
                Some(format!("{} saiu do grupo", names(&participants)))
            }
            GroupNotificationAction::Remove { .. } => {
                Some(format!("{} foi removido", names(&participants)))
            }
            GroupNotificationAction::Delete { .. } => Some("O grupo foi apagado".to_owned()),
            GroupNotificationAction::Ephemeral { expiration, .. } => {
                // `set_chat_ephemeral` não cria a conversa; o aviso abaixo criaria
                // só depois.
                let result = self
                    .ctx
                    .store
                    .patch_chat(&chat, &ChatPatch::default())
                    .and_then(|()| self.ctx.store.set_chat_ephemeral(&chat, Some(*expiration)));
                if let Err(e) = result {
                    self.store_failed("mensagens temporárias", e);
                }
                Some(convert::ephemeral_notice(*expiration))
            }
            _ => None,
        };

        if let Some(text) = text {
            let id = format!(
                "emberzap-sys-{}-{}",
                update
                    .notification_id
                    .clone()
                    .unwrap_or_else(|| update.timestamp.timestamp().to_string()),
                update.action_index
            );
            let message = Message {
                key: MessageKey {
                    chat: chat.clone(),
                    id,
                    from_me: false,
                },
                sender: chat.clone(),
                sender_name: None,
                timestamp: update.timestamp.timestamp(),
                content: MessageContent::System(text),
                status: MessageStatus::Delivered,
                quoted: None,
                reactions: Vec::new(),
                edited: false,
            };
            match self.ctx.store.upsert_message(&message) {
                Ok(_) => self.ctx.emit(Event::MessagesChanged { chat }),
                Err(e) => self.store_failed("aviso do grupo", e),
            }
        }
        self.ctx.emit(Event::ChatsChanged);
    }

    /// Participantes do grupo sem a conta, da lista em cache da biblioteca (a mesma usada para
    /// enviar); `None` se o grupo não pôde ser consultado.
    async fn group_member_count(&self, group: &Jid) -> Option<usize> {
        match self.ctx.client.groups().query_info(group).await {
            Ok(info) => {
                let own = OwnIds::from_client(&self.ctx.client);
                Some(
                    info.participants
                        .iter()
                        .filter(|p| !own.is_me(&p.to_non_ad_string()))
                        .count(),
                )
            }
            Err(e) => {
                log::debug!("participantes do grupo indisponíveis: {e}");
                None
            }
        }
    }

    /// Busca o assunto de um grupo que ainda está sem nome no armazenamento.
    fn ensure_group_name(&self, chat: &str) {
        if matches!(self.ctx.store.get_chat(chat), Ok(Some(c)) if c.name.is_some()) {
            return;
        }
        if let Some(subject) = self.state.cached_group_subject(chat) {
            set_group_name(&self.ctx, chat, subject);
            return;
        }
        let Some(jid) = parse_bare(chat).filter(|j| j.server == Server::Group) else {
            return;
        };
        if !self.state.begin_group_fetch(chat) {
            return;
        }
        let ctx = self.ctx.clone();
        let chat = chat.to_owned();
        tokio::spawn(async move {
            match ctx.client.groups().get_metadata(&jid).await {
                Ok(meta) => {
                    set_group_ephemeral(
                        &ctx,
                        &chat,
                        meta.ephemeral.as_ref().and_then(|e| e.expiration),
                    );
                    set_group_name(&ctx, &chat, meta.subject);
                }
                Err(e) => log::warn!("falha ao buscar metadados do grupo: {e}"),
            }
        });
    }

    /// Preenche o nome dos grupos gravados sem assunto. A primeira vez na
    /// sessão faz uma consulta em lote; depois usa o resultado guardado.
    fn refresh_group_names(&self) {
        let unnamed: Vec<String> = match self.ctx.store.list_chats() {
            Ok(chats) => chats
                .into_iter()
                .filter(|c| c.kind == ChatKind::Group && c.name.is_none())
                .map(|c| c.jid)
                .collect(),
            Err(e) => {
                self.store_failed("listar conversas", e);
                return;
            }
        };
        // A consulta em lote roda uma vez por sessão mesmo sem grupos sem
        // nome: ela também traz o prazo das mensagens temporárias de cada grupo.
        if !self.state.begin_groups_bulk() {
            for chat in unnamed {
                self.ensure_group_name(&chat);
            }
            return;
        }
        let ctx = self.ctx.clone();
        let state = self.state.clone();
        tokio::spawn(async move {
            let groups = match ctx.client.groups().get_participating().await {
                Ok(groups) => groups,
                Err(e) => {
                    log::warn!("falha ao listar grupos: {e}");
                    return;
                }
            };
            for (jid, meta) in &groups {
                set_group_ephemeral(
                    &ctx,
                    &jid.to_non_ad_string(),
                    meta.ephemeral.as_ref().and_then(|e| e.expiration),
                );
            }
            // Grupos de comunidade (e o próprio grupo de avisos dela): mídia passageira.
            for (jid, meta) in &groups {
                let community = meta
                    .parent_group_jid
                    .as_ref()
                    .map(|parent| parent.to_non_ad_string())
                    .or_else(|| meta.is_parent_group.then(|| jid.to_non_ad_string()));
                if let Err(e) = ctx
                    .store
                    .set_chat_community(&jid.to_non_ad_string(), community.as_deref())
                {
                    log::warn!("falha ao gravar a comunidade do grupo: {e}");
                }
            }
            let subjects: HashMap<String, String> = groups
                .into_iter()
                .filter(|(_, meta)| !meta.subject.trim().is_empty())
                .map(|(jid, meta)| (jid.to_non_ad_string(), meta.subject))
                .collect();
            state.cache_group_subjects(subjects.clone());
            let mut changed = false;
            for chat in unnamed {
                if let Some(subject) = subjects.get(&chat) {
                    let patch = ChatPatch {
                        name: Some(subject.clone()),
                        ..Default::default()
                    };
                    match ctx.store.patch_chat(&chat, &patch) {
                        Ok(()) => changed = true,
                        Err(e) => log::warn!("falha ao gravar nome do grupo: {e}"),
                    }
                }
            }
            if changed {
                ctx.emit(Event::ChatsChanged);
            }
        });
    }
}

/// O servidor só manda o nó `<ephemeral>` quando o grupo tem prazo; ausente
/// é desligado. Só grava em conversas que já existem.
fn set_group_ephemeral(ctx: &Ctx, chat: &str, expiration: Option<u32>) {
    let seconds = expiration.filter(|&s| s > 0);
    if let Err(e) = ctx.store.set_chat_ephemeral(chat, seconds) {
        log::warn!("falha ao gravar mensagens temporárias do grupo: {e}");
    }
}

fn set_group_name(ctx: &Ctx, chat: &str, subject: String) {
    if subject.trim().is_empty() {
        return;
    }
    let patch = ChatPatch {
        name: Some(subject),
        ..Default::default()
    };
    match ctx.store.patch_chat(chat, &patch) {
        Ok(()) => ctx.emit(Event::ChatsChanged),
        Err(e) => log::warn!("falha ao gravar nome do grupo: {e}"),
    }
}
