//! Importação do history sync: conversas, mensagens antigas e push names.

use std::collections::BTreeSet;

use anyhow::Result;
use emberzap_core::{
    ChatKind, ChatPatch, Contact, Event, Message, MessageContent, MessageKey, MessageStatus,
    Reaction,
};
use tokio::runtime::Handle;
use whatsapp_rust::types::events::LazyHistorySync;
use whatsapp_rust::wacore::history_sync::HistorySyncStream;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::convert::{self, Converted, TargetKey};
use crate::ctx::{Ctx, ImportGuard};
use crate::jids::{LidMap, OwnIds, parse_bare};

/// A cada quantas conversas a interface é avisada durante um lote grande.
const NOTIFY_EVERY: usize = 25;

#[derive(Default)]
struct Summary {
    conversations: usize,
    new_messages: usize,
    contacts: usize,
    chats: BTreeSet<String>,
}

pub(crate) async fn import(ctx: &Ctx, lazy: &LazyHistorySync) {
    let bytes = lazy.compressed_bytes().clone();
    let max = lazy.decompressed_size() as u64;
    let sync_type = lazy.sync_type();
    let worker_ctx = ctx.clone();
    let runtime = Handle::current();
    // Descompactar e gravar milhares de mensagens no SQLite é trabalho
    // bloqueante; fica fora das threads do runtime.
    let guard_counter = ctx.imports.clone();
    let result = tokio::task::spawn_blocking(move || {
        let _guard = ImportGuard::new(&guard_counter);
        import_blocking(&worker_ctx, &runtime, &bytes, max, sync_type)
    })
    .await;
    match result {
        Ok(Ok(summary)) => {
            log::info!(
                "histórico (tipo {sync_type}): {} conversas, {} mensagens novas, {} contatos",
                summary.conversations,
                summary.new_messages,
                summary.contacts
            );
            for chat in summary.chats {
                ctx.emit(Event::MessagesChanged { chat });
            }
            ctx.emit(Event::ChatsChanged);
            if summary.contacts > 0 {
                ctx.emit(Event::ContactsChanged);
            }
        }
        Ok(Err(e)) => ctx.error("histórico", format!("{e:#}")),
        Err(e) => ctx.error("histórico", e),
    }
}

fn import_blocking(
    ctx: &Ctx,
    runtime: &Handle,
    bytes: &[u8],
    max: u64,
    sync_type: i32,
) -> Result<Summary> {
    let own = OwnIds::from_client(&ctx.client);
    // O número de não lidas (e o prazo das temporárias, que vem omitido quando
    // desligado) só vale no histórico inicial/recente; lotes completos chegam
    // depois e trazem valores antigos.
    let apply_unread = sync_type == wa::history_sync::HistorySyncType::INITIAL_BOOTSTRAP as i32
        || sync_type == wa::history_sync::HistorySyncType::RECENT as i32;

    let mut summary = Summary::default();
    let mut stream = HistorySyncStream::new(bytes, max);
    let mut conversation = wa::Conversation::default();
    while stream.next_conversation_into(&mut conversation)? {
        if !ctx.is_alive() {
            log::info!("histórico interrompido: a sessão terminou");
            return Ok(summary);
        }
        import_conversation(
            ctx,
            runtime,
            &own,
            &conversation,
            apply_unread,
            &mut summary,
        );
        summary.conversations += 1;
        if summary.conversations.is_multiple_of(NOTIFY_EVERY) {
            ctx.emit(Event::ChatsChanged);
        }
    }
    if stream.skipped_conversations() > 0 {
        log::warn!(
            "histórico: {} conversas ilegíveis ignoradas",
            stream.skipped_conversations()
        );
    }

    if !ctx.is_alive() {
        return Ok(summary);
    }
    let rest = stream.remainder()?;
    if !rest.status_v3_messages.is_empty() {
        let statuses: Vec<&wa::WebMessageInfo> = rest.status_v3_messages.iter().collect();
        crate::status::import_history(ctx, runtime, &own, &statuses);
    }
    let mut lids = LidMap::default();
    own.teach(&mut lids);
    let ids: Vec<&str> = rest
        .pushnames
        .iter()
        .filter_map(|p| p.id.as_deref())
        .collect();
    runtime.block_on(lids.resolve_strs(&ctx.client, &ids));
    for pushname in &rest.pushnames {
        let (Some(id), Some(name)) = (pushname.id.as_deref(), pushname.pushname.as_deref()) else {
            continue;
        };
        if name.trim().is_empty() || own.is_me(id) {
            continue;
        }
        let contact = Contact {
            jid: lids.normalize_str(id),
            name: None,
            push_name: Some(name.to_owned()),
            avatar_path: None,
        };
        match ctx.store.upsert_contact(&contact) {
            Ok(()) => summary.contacts += 1,
            Err(e) => log::warn!("histórico: falha ao gravar contato: {e}"),
        }
    }
    Ok(summary)
}

/// Mensagem de protocolo do histórico, aplicada depois das mensagens do lote.
enum Deferred {
    Revoke(TargetKey, bool),
    Edit(TargetKey, bool, MessageContent),
    /// Versão HD de uma foto/vídeo do lote: troca a mídia da mensagem principal.
    Hd(TargetKey, bool, MessageContent),
    Reaction {
        target: TargetKey,
        carrier_from_me: bool,
        sender: String,
        emoji: Option<String>,
        ts: i64,
    },
    /// Fixação (`until` = até quando) ou desafixação (`None`) de uma mensagem do lote.
    Pin {
        target: TargetKey,
        carrier_from_me: bool,
        at: i64,
        until: Option<i64>,
    },
}

fn import_conversation(
    ctx: &Ctx,
    runtime: &Handle,
    own: &OwnIds,
    conv: &wa::Conversation,
    apply_unread: bool,
    summary: &mut Summary,
) {
    let Some(raw_chat) = parse_bare(&conv.id) else {
        return;
    };
    let mut lids = LidMap::default();
    own.teach(&mut lids);
    for alt in [conv.pn_jid.as_deref(), conv.lid_jid.as_deref()]
        .into_iter()
        .flatten()
        .filter_map(parse_bare)
    {
        lids.learn_pair(&raw_chat, &alt);
    }

    let converted: Vec<(&wa::WebMessageInfo, Option<Converted>)> = conv
        .messages
        .iter()
        .filter_map(|m| m.message.as_option())
        .map(|wmi| (wmi, wmi.message.as_option().map(convert::convert_message)))
        .collect();

    // Todos os JIDs que podem precisar de LID → telefone, resolvidos de uma vez.
    let mut raws: Vec<&str> = vec![conv.id.as_str()];
    for (wmi, conv_msg) in &converted {
        if let Some(key) = wmi.key.as_option() {
            raws.extend(key.participant.as_deref());
        }
        raws.extend(wmi.participant.as_deref());
        raws.extend(wmi.message_stub_parameters.iter().map(String::as_str));
        for reaction in &wmi.reactions {
            if let Some(key) = reaction.key.as_option() {
                raws.extend(key.participant.as_deref());
            }
        }
        match conv_msg {
            Some(Converted::Content {
                quoted, mentions, ..
            }) => {
                raws.extend(quoted.as_ref().map(|q| q.sender.as_str()));
                raws.extend(mentions.iter().map(String::as_str));
            }
            Some(Converted::Edit {
                target: t,
                mentions,
                ..
            }) => {
                raws.extend(t.participant.as_deref());
                raws.extend(mentions.iter().map(String::as_str));
            }
            Some(Converted::Revoke(t))
            | Some(Converted::Reaction { target: t, .. })
            | Some(Converted::Pin { target: t, .. })
            | Some(Converted::HdUpgrade { parent: t, .. }) => {
                raws.extend(t.participant.as_deref());
            }
            _ => {}
        }
    }
    runtime.block_on(lids.resolve_strs(&ctx.client, &raws));

    let chat = lids.normalize(&raw_chat);
    if chat == "status@broadcast" {
        let statuses: Vec<&wa::WebMessageInfo> = converted.iter().map(|(wmi, _)| *wmi).collect();
        crate::status::import_history(ctx, runtime, own, &statuses);
        return;
    }
    let kind = ChatKind::from_jid(&chat);
    let is_group = kind == ChatKind::Group;

    let name = [conv.name.as_deref(), conv.display_name.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|n| !n.is_empty())
        .map(str::to_owned);
    let unread = if apply_unread {
        let count = conv.unread_count.unwrap_or(0);
        Some(if conv.marked_as_unread == Some(true) {
            count.max(1)
        } else {
            count
        })
    } else {
        None
    };
    let patch = ChatPatch {
        name,
        unread,
        archived: conv.archived,
        pinned: conv.pinned.map(|p| p > 0),
        muted_until: conv
            .mute_end_time
            .map(|t| convert::mute_until(i64::try_from(t).unwrap_or(-1))),
    };

    let me = own.me_string();
    let mut messages = Vec::with_capacity(converted.len());
    let mut deferred = Vec::new();
    // Estrela e encaminhamento (`chat_menu.rs`), gravados depois das mensagens.
    let mut marks = Vec::new();
    // Prévias de link, gravadas à parte.
    let mut links = Vec::new();
    for (wmi, conv_msg) in converted {
        let Some(key) = wmi.key.as_option() else {
            continue;
        };
        let Some(id) = key.id.clone().filter(|id| !id.is_empty()) else {
            continue;
        };
        let from_me = key.from_me.unwrap_or(false);
        let timestamp = wmi.message_timestamp.map_or(0, |t| t as i64);
        let sender = if from_me {
            me.clone()
        } else if is_group {
            key.participant
                .as_deref()
                .or(wmi.participant.as_deref())
                .map(|p| lids.normalize_str(p))
                .unwrap_or_else(|| chat.clone())
        } else {
            chat.clone()
        };

        let stub = wmi
            .message_stub_type
            .filter(|s| *s != wa::web_message_info::StubType::UNKNOWN);
        let (content, quoted) = match (stub, conv_msg) {
            (Some(wa::web_message_info::StubType::REVOKE), _) => (MessageContent::Revoked, None),
            (
                _,
                Some(Converted::Content {
                    mut content,
                    quoted,
                    mentions,
                    link,
                }),
            ) => {
                convert::rewrite_mentions(&mut content, &mentions, &lids);
                if let Some(link) = link {
                    let key = MessageKey {
                        chat: chat.clone(),
                        id: id.clone(),
                        from_me,
                    };
                    links.push((key, link));
                }
                (content, quoted)
            }
            (_, Some(Converted::Revoke(target))) => {
                deferred.push(Deferred::Revoke(target, from_me));
                continue;
            }
            (_, Some(Converted::HdUpgrade { parent, content })) => {
                deferred.push(Deferred::Hd(parent, from_me, content));
                continue;
            }
            (
                _,
                Some(Converted::Edit {
                    target,
                    mut content,
                    mentions,
                }),
            ) => {
                convert::rewrite_mentions(&mut content, &mentions, &lids);
                deferred.push(Deferred::Edit(target, from_me, content));
                continue;
            }
            (
                _,
                Some(Converted::Reaction {
                    target,
                    emoji,
                    ts_ms,
                }),
            ) => {
                deferred.push(Deferred::Reaction {
                    target,
                    carrier_from_me: from_me,
                    sender: sender.clone(),
                    emoji,
                    ts: ts_ms.map_or(timestamp, |ms| ms / 1000),
                });
                continue;
            }
            (
                _,
                Some(Converted::Pin {
                    target,
                    pinned,
                    duration_secs,
                    ts_ms,
                }),
            ) => {
                let at = ts_ms.map_or(timestamp, |ms| ms / 1000);
                deferred.push(Deferred::Pin {
                    target,
                    carrier_from_me: from_me,
                    at,
                    until: pinned.then(|| convert::pin_until(at, duration_secs)),
                });
                continue;
            }
            (Some(stub), _) => {
                let name_of = |raw: &str| ctx.store.display_name(&lids.normalize_str(raw));
                match convert::stub_content(stub, &wmi.message_stub_parameters, &name_of) {
                    Some(content) => (content, None),
                    None => continue,
                }
            }
            // O prazo atual vem em `conv.ephemeral_expiration`; o aviso, no stub.
            (None, Some(Converted::Ignore | Converted::Ephemeral(_)) | None) => continue,
        };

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
        let reactions = wmi
            .reactions
            .iter()
            .filter_map(|r| {
                let emoji = r.text.clone().filter(|t| !t.is_empty())?;
                let rkey = r.key.as_option();
                let sender = if rkey.and_then(|k| k.from_me) == Some(true) {
                    me.clone()
                } else {
                    rkey.and_then(|k| k.participant.as_deref())
                        .map(|p| lids.normalize_str(p))
                        .unwrap_or_else(|| chat.clone())
                };
                Some(Reaction {
                    sender,
                    emoji,
                    ts: r.sender_timestamp_ms.map_or(timestamp, |ms| ms / 1000),
                })
            })
            .collect();

        let push_name = wmi
            .push_name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty() && !from_me)
            .map(str::to_owned);
        let starred = wmi.starred == Some(true);
        let forward = wmi
            .message
            .as_option()
            .and_then(crate::chat_menu::forward_score_of);
        if starred || forward.is_some() {
            let key = MessageKey {
                chat: chat.clone(),
                id: id.clone(),
                from_me,
            };
            marks.push((key, starred, forward));
        }
        messages.push(Message {
            key: MessageKey {
                chat: chat.clone(),
                id,
                from_me,
            },
            sender,
            sender_name: push_name,
            timestamp,
            content,
            // Recebida: só importa se o áudio já foi ouvido (o microfone fica azul).
            status: match (from_me, convert::status_from_history(wmi.status)) {
                (true, status) => status,
                (false, MessageStatus::Played) => MessageStatus::Played,
                (false, _) => MessageStatus::Delivered,
            },
            quoted,
            reactions,
            edited: false,
        });
    }

    for merged in ctx.merge_lid_chats(&lids) {
        summary.chats.insert(merged);
    }
    // O histórico traz também conversas sem nenhuma mensagem (contatos com quem a conta nunca
    // falou); essas só atualizam a conversa se ela já existir, sem criar uma vazia.
    let exists = matches!(ctx.store.get_chat(&chat), Ok(Some(_)));
    if (exists || !messages.is_empty())
        && let Err(e) = ctx.store.patch_chat(&chat, &patch)
    {
        log::warn!("histórico: falha ao gravar conversa: {e}");
    }
    let ephemeral = match conv.ephemeral_expiration {
        Some(seconds) => Some(Some(seconds)),
        None if apply_unread => Some(None),
        None => None,
    };
    if let Some(seconds) = ephemeral
        && let Err(e) = ctx.store.set_chat_ephemeral(&chat, seconds)
    {
        log::warn!("histórico: falha ao gravar mensagens temporárias: {e}");
    }
    match ctx.store.upsert_messages(&messages) {
        Ok(new) => summary.new_messages += new,
        Err(e) => log::warn!("histórico: falha ao gravar mensagens: {e}"),
    }
    crate::chat_menu::record_history_marks(ctx, &marks);
    for (key, link) in &links {
        if let Err(e) = ctx.store.set_link_preview(key, link) {
            log::warn!("histórico: falha ao gravar prévia de link: {e}");
        }
    }
    for item in deferred {
        apply_deferred(ctx, &chat, is_group, own, item);
    }
    summary.chats.insert(chat);
}

fn apply_deferred(ctx: &Ctx, chat: &str, is_group: bool, own: &OwnIds, item: Deferred) {
    let find = |target: &TargetKey, carrier_from_me: bool| -> Option<MessageKey> {
        let participant_is_me = target.participant.as_deref().is_some_and(|p| own.is_me(p));
        let from_me =
            convert::target_from_me(carrier_from_me, target.from_me, participant_is_me, is_group);
        [from_me, !from_me].into_iter().find_map(|candidate| {
            let key = MessageKey {
                chat: chat.to_owned(),
                id: target.id.clone(),
                from_me: candidate,
            };
            matches!(ctx.store.get_message(&key), Ok(Some(_))).then_some(key)
        })
    };
    let result = match item {
        Deferred::Revoke(target, carrier) => find(&target, carrier).map(|key| {
            ctx.store
                .set_message_content(&key, &MessageContent::Revoked, false)
        }),
        Deferred::Edit(target, carrier, content) => {
            find(&target, carrier).map(|key| ctx.store.set_message_content(&key, &content, true))
        }
        // Sem a principal no armazenamento, a HD é descartada (fica a versão normal, se vier).
        Deferred::Hd(target, carrier, MessageContent::Media(media)) => {
            find(&target, carrier).map(|key| ctx.store.upgrade_media(&key, &media).map(|_| ()))
        }
        Deferred::Hd(..) => None,
        Deferred::Reaction {
            target,
            carrier_from_me,
            sender,
            emoji,
            ts,
        } => find(&target, carrier_from_me)
            .map(|key| ctx.store.set_reaction(&key, &sender, emoji.as_deref(), ts)),
        Deferred::Pin {
            target,
            carrier_from_me,
            at,
            until,
        } => find(&target, carrier_from_me).map(|key| ctx.store.set_pin(&key, at, until)),
    };
    if let Some(Err(e)) = result {
        log::warn!("histórico: falha ao aplicar mensagem de protocolo: {e}");
    }
}
