//! Menu ⋮ da conversa: exportar, denunciar, encaminhar, favoritar e listas de conversas.
//! A exportação usa a mesma lógica da CLI (`emberzap-export`); o resto passa pelo backend
//! (`ChatMenuCommand`) e a interface relê pelo `ChatsChanged`/`MessagesChanged`.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use emberzap_core::chat_menu::MAX_FORWARD_CHATS;
use emberzap_core::{
    self as core, ChatMenuCommand, ChatStore, Command, Forwarded, MessageMarks, Reply,
    ReplyReceiver,
};
use tauri::{AppHandle, Manager};

use crate::convert::{self, Resolver};
use crate::dto::{self, ChatList, ExportFormat, Message, MessageKey};
use crate::state::AppState;

type Res<T> = Result<T, String>;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|err| format!("Tarefa interrompida: {err}"))?
}

fn err(error: anyhow::Error) -> String {
    format!("{error:#}")
}

/// Ações rápidas no servidor (denunciar, estrela, listas).
const REPLY_TIMEOUT: Duration = Duration::from_secs(30);
/// Encaminhar pode reenviar mídia para várias conversas.
const FORWARD_TIMEOUT: Duration = Duration::from_secs(180);
/// Baixar as mídias que faltam antes de exportar.
const FETCH_TIMEOUT: Duration = Duration::from_secs(600);
/// Mensagens por encaminhamento (o WhatsApp deixa selecionar até 100).
const MAX_FORWARD_MESSAGES: usize = 100;
const MAX_STAR_MESSAGES: usize = 500;

async fn ask<T: Send + 'static>(
    app: &AppHandle,
    timeout: Duration,
    command: impl FnOnce(Reply<T>) -> ChatMenuCommand,
) -> Res<T> {
    let (reply, rx): (Reply<T>, ReplyReceiver<T>) = Reply::channel();
    app.state::<AppState>()
        .send(Command::ChatMenu(command(reply)))?;
    match tokio::time::timeout(timeout, rx).await {
        Ok(Ok(result)) => result.map_err(capitalize),
        Ok(Err(_)) => Err("O backend do WhatsApp não respondeu (sem conexão?).".into()),
        Err(_) => Err("O WhatsApp demorou demais para responder. Tente de novo.".into()),
    }
}

/// Os erros do backend vêm em minúscula (encadeados com `:`); na tela, a frase começa maiúscula.
fn capitalize(text: String) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => text,
    }
}

fn unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

// ───────────────────────────── Cache do Resolver ─────────────────────────────

/// Marcas de mensagem e listas lidas uma vez por conversa durante uma conversão.
#[derive(Default)]
pub struct MenuCache {
    marks: HashMap<String, HashMap<(String, bool), MessageMarks>>,
    lists: Option<HashMap<String, Vec<String>>>,
}

impl MenuCache {
    pub fn marks_of(
        &mut self,
        store: &dyn ChatStore,
        key: &core::MessageKey,
    ) -> (bool, dto::Forwarded) {
        let chat = self.marks.entry(key.chat.clone()).or_insert_with(|| {
            store
                .message_marks(&key.chat)
                .unwrap_or_else(|e| {
                    log::warn!("marcas das mensagens indisponíveis: {e:#}");
                    Vec::new()
                })
                .into_iter()
                .map(|(k, m)| ((k.id, k.from_me), m))
                .collect()
        });
        let marks = chat
            .get(&(key.id.clone(), key.from_me))
            .copied()
            .unwrap_or_default();
        let forwarded = match marks.forwarded() {
            Forwarded::No => dto::Forwarded::No,
            Forwarded::Once => dto::Forwarded::Once,
            Forwarded::Many => dto::Forwarded::Many,
        };
        (marks.starred, forwarded)
    }

    pub fn lists_of(&mut self, store: &dyn ChatStore, chat: &str) -> Vec<String> {
        let lists = self.lists.get_or_insert_with(|| {
            memberships(store).unwrap_or_else(|e| {
                log::warn!("listas de conversas indisponíveis: {e:#}");
                HashMap::new()
            })
        });
        lists.get(chat).cloned().unwrap_or_default()
    }
}

/// Conversa → listas (só as do usuário).
fn memberships(store: &dyn ChatStore) -> anyhow::Result<HashMap<String, Vec<String>>> {
    let shown: HashSet<String> = store
        .list_chat_lists()?
        .into_iter()
        .filter(core::ChatListRecord::is_user_list)
        .map(|l| l.id)
        .collect();
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for (list, chat) in store.chat_list_members()? {
        if shown.contains(&list) {
            out.entry(chat).or_default().push(list);
        }
    }
    Ok(out)
}

fn dto_list(list: core::ChatList) -> ChatList {
    ChatList {
        id: list.id,
        name: list.name,
        color: list.color,
        chat_count: list.chat_count,
    }
}

// ───────────────────────────── Exportar ─────────────────────────────

fn export_format(format: ExportFormat) -> emberzap_export::Format {
    match format {
        ExportFormat::Txt => emberzap_export::Format::Txt,
        ExportFormat::Html => emberzap_export::Format::Html,
        ExportFormat::Json => emberzap_export::Format::Json,
    }
}

/// Grava a exportação; `path` é o arquivo escolhido ou uma pasta (aí vai o nome do WhatsApp,
/// "Conversa do WhatsApp com X"). Com mídia, baixa antes as que faltam (dentro dos tetos de
/// `emberzap-export`) e gera um `.zip`. Devolve o caminho final.
#[tauri::command]
pub async fn export_chat(
    app: AppHandle,
    chat: String,
    format: ExportFormat,
    path: String,
    include_media: bool,
) -> Res<String> {
    if path.trim().is_empty() {
        return Err("Escolha onde salvar a conversa.".into());
    }
    let format = export_format(format);
    let lookup = chat.clone();
    let handle = app.clone();
    let missing = blocking(move || {
        let state = handle.state::<AppState>();
        if state.store.get_chat(&lookup).map_err(err)?.is_none() {
            return Err("Conversa não encontrada.".into());
        }
        if !include_media {
            return Ok(Vec::new());
        }
        let messages =
            emberzap_export::load_all_messages(state.store.as_ref(), &lookup).map_err(err)?;
        Ok(emberzap_export::missing_media(&messages))
    })
    .await?;
    if !missing.is_empty() {
        let count = missing.len();
        match ask(&app, FETCH_TIMEOUT, |reply| ChatMenuCommand::FetchMedia {
            keys: missing,
            reply,
        })
        .await
        {
            Ok(report) => log::info!(
                "exportação: {} de {count} mídias baixadas, {} com falha",
                report.downloaded.len(),
                report.failed
            ),
            // Sem conexão a exportação sai com o que já está no disco ("<Mídia oculta>" no resto).
            Err(e) => log::warn!("exportação sem baixar as mídias que faltam: {e}"),
        }
    }

    blocking(move || {
        let state = app.state::<AppState>();
        let store = state.store.as_ref();
        let name = store.display_name(&chat);
        let messages = emberzap_export::load_all_messages(store, &chat).map_err(err)?;
        let target =
            emberzap_export::target_path(Path::new(path.trim()), &name, format, include_media);
        let zone = emberzap_export::Zone::Local;
        let request = emberzap_export::Request {
            store,
            jid: &chat,
            name: &name,
            messages: &messages,
            zone: &zone,
            exported_at: unix_secs(),
            format,
            with_media: include_media,
        };
        emberzap_export::write(&request, &target)
            .map_err(|e| format!("Não deu para exportar a conversa: {e:#}"))?;
        // O usuário escolheu o lugar: libera o arquivo para "Mostrar na pasta".
        let _ = state.assets.url_for_sent(&app, &target);
        log::info!("conversa exportada ({} mensagens)", messages.len());
        Ok(path_text(&target))
    })
    .await
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

// ───────────────────────────── Denunciar, encaminhar, estrela ─────────────────────────────

#[tauri::command]
pub async fn report_chat(app: AppHandle, chat: String, block: bool) -> Res<()> {
    ask(&app, REPLY_TIMEOUT, |reply| ChatMenuCommand::Report {
        chat,
        block,
        reply,
    })
    .await
}

/// Mesmas regras do WhatsApp: até 5 conversas de uma vez, e mensagem "encaminhada com
/// frequência" só para uma.
fn check_forward(store: &dyn ChatStore, keys: &[core::MessageKey], to: &[String]) -> Res<()> {
    if keys.len() > MAX_FORWARD_MESSAGES {
        return Err(format!(
            "Selecione no máximo {MAX_FORWARD_MESSAGES} mensagens para encaminhar."
        ));
    }
    let distinct: HashSet<&String> = to.iter().collect();
    if distinct.len() != to.len() {
        return Err("A mesma conversa foi escolhida duas vezes.".into());
    }
    if to.len() > MAX_FORWARD_CHATS {
        return Err(format!(
            "Você pode encaminhar para até {MAX_FORWARD_CHATS} conversas de cada vez."
        ));
    }
    if to.len() > 1 {
        let mut cache = MenuCache::default();
        let many = keys
            .iter()
            .any(|key| cache.marks_of(store, key).1 == dto::Forwarded::Many);
        if many {
            return Err(
                "Mensagens encaminhadas com frequência só podem ser encaminhadas para uma \
                 conversa de cada vez."
                    .into(),
            );
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn forward_messages(
    app: AppHandle,
    keys: Vec<MessageKey>,
    to_chats: Vec<String>,
) -> Res<()> {
    if keys.is_empty() || to_chats.is_empty() {
        return Ok(());
    }
    let keys: Vec<core::MessageKey> = keys.into_iter().map(convert::core_key).collect();
    let handle = app.clone();
    let (keys, to_chats) = blocking(move || {
        let state = handle.state::<AppState>();
        check_forward(state.store.as_ref(), &keys, &to_chats)?;
        Ok((keys, to_chats))
    })
    .await?;
    ask(&app, FORWARD_TIMEOUT, |reply| ChatMenuCommand::Forward {
        keys,
        to: to_chats,
        reply,
    })
    .await
}

#[tauri::command]
pub async fn star_messages(app: AppHandle, keys: Vec<MessageKey>, starred: bool) -> Res<()> {
    if keys.is_empty() {
        return Ok(());
    }
    if keys.len() > MAX_STAR_MESSAGES {
        return Err(format!(
            "Selecione no máximo {MAX_STAR_MESSAGES} mensagens de cada vez."
        ));
    }
    let keys = keys.into_iter().map(convert::core_key).collect();
    ask(&app, REPLY_TIMEOUT, |reply| ChatMenuCommand::Star {
        keys,
        starred,
        reply,
    })
    .await
}

/// Consulta de participantes: uma ida ao servidor.
const MEMBERS_TIMEOUT: Duration = Duration::from_secs(10);
/// Nomes por grupo na legenda do "Encaminhar" (a linha corta bem antes disso).
const MAX_MEMBER_NAMES: usize = 30;

/// "Dados da mensagem": quem recebeu, leu e ouviu, e quantos faltam.
#[tauri::command]
pub async fn get_message_info(app: AppHandle, key: MessageKey) -> Res<dto::MessageInfo> {
    let key = convert::core_key(key);
    let group = core::ChatKind::from_jid(&key.chat) == core::ChatKind::Group;
    let expected = if group {
        let chat = key.chat.clone();
        ask(&app, MEMBERS_TIMEOUT, |reply| {
            ChatMenuCommand::GroupMembers {
                chat: Some(chat),
                reply,
            }
        })
        .await
        .inspect_err(|e| log::warn!("participantes do grupo: {e}"))
        .ok()
        .and_then(|groups| groups.into_iter().next())
        .map(|(_, members)| u32::try_from(members.len()).unwrap_or(u32::MAX))
    } else {
        Some(1)
    };
    blocking(move || {
        let state = app.state::<AppState>();
        let receipts = state.store.message_receipts(&key).map_err(err)?;
        let mut resolver = Resolver::new(&app, &state);
        Ok(dto::MessageInfo {
            group,
            recipients: receipts
                .into_iter()
                .map(|r| resolver.recipient(r))
                .collect(),
            expected,
        })
    })
    .await
}

/// Participantes de todos os grupos, por nome: contatos salvos primeiro, depois nomes de
/// perfil ("~Nome") e por fim números.
#[tauri::command]
pub async fn list_group_members(app: AppHandle) -> Res<Vec<dto::GroupMembers>> {
    let groups = ask(&app, MEMBERS_TIMEOUT, |reply| {
        ChatMenuCommand::GroupMembers { chat: None, reply }
    })
    .await?;
    blocking(move || {
        let state = app.state::<AppState>();
        let contacts = state.store.list_contacts().map_err(err)?;
        let mut resolver = Resolver::with_contacts(&app, &state, contacts);
        Ok(groups
            .into_iter()
            .map(|(chat, members)| {
                let mut labeled: Vec<(u8, String)> = members
                    .iter()
                    .map(|jid| {
                        let (name, saved) = resolver.sender_label(jid, false, None);
                        match (saved, name.starts_with('+')) {
                            (true, false) => (0, name),
                            (false, _) => (1, format!("~{name}")),
                            (true, true) => (2, name),
                        }
                    })
                    .collect();
                labeled.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
                labeled.dedup();
                let names = labeled
                    .into_iter()
                    .take(MAX_MEMBER_NAMES)
                    .map(|(_, name)| name)
                    .collect();
                dto::GroupMembers { chat, names }
            })
            .collect())
    })
    .await
}

/// Participantes de um grupo para a lista de menções ("@tiag"): nome salvo nos contatos, nome
/// de perfil e número, para a busca casar com qualquer um; contatos salvos primeiro.
#[tauri::command]
pub async fn group_participants(app: AppHandle, chat: String) -> Res<Vec<dto::Participant>> {
    let groups = ask(&app, MEMBERS_TIMEOUT, |reply| {
        ChatMenuCommand::GroupMembers {
            chat: Some(chat),
            reply,
        }
    })
    .await?;
    blocking(move || {
        let state = app.state::<AppState>();
        let contacts = state.store.list_contacts().map_err(err)?;
        let push_names: std::collections::HashMap<String, String> = contacts
            .iter()
            .filter_map(|c| Some((c.jid.clone(), c.push_name.clone()?)))
            .collect();
        let mut resolver = Resolver::with_contacts(&app, &state, contacts);
        let mut out: Vec<dto::Participant> = groups
            .into_iter()
            .flat_map(|(_, members)| members)
            .map(|jid| {
                let (name, saved) = resolver.sender_label(&jid, false, None);
                let push_name = push_names
                    .get(&jid)
                    .filter(|p| !p.trim().is_empty() && **p != name)
                    .cloned();
                dto::Participant {
                    jid,
                    name,
                    push_name,
                    saved,
                }
            })
            .collect();
        out.sort_by(|a, b| {
            let rank = |p: &dto::Participant| (!p.saved || p.name.starts_with('+')) as u8;
            rank(a)
                .cmp(&rank(b))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        out.dedup_by(|a, b| a.jid == b.jid);
        Ok(out)
    })
    .await
}

#[tauri::command]
pub async fn list_starred(app: AppHandle, chat: Option<String>) -> Res<Vec<Message>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let messages = state.store.list_starred(chat.as_deref()).map_err(err)?;
        let mut resolver = Resolver::new(&app, &state);
        Ok(messages.into_iter().map(|m| resolver.message(m)).collect())
    })
    .await
}

// ───────────────────────────── Listas ─────────────────────────────

#[tauri::command]
pub async fn list_chat_lists(app: AppHandle) -> Res<Vec<ChatList>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let store = state.store.as_ref();
        let mut counts: HashMap<String, u32> = HashMap::new();
        for (list, _) in store.chat_list_members().map_err(err)? {
            *counts.entry(list).or_default() += 1;
        }
        Ok(store
            .list_chat_lists()
            .map_err(err)?
            .iter()
            .filter(|l| l.is_user_list())
            .map(|l| {
                dto_list(core::ChatList::from_record(
                    l,
                    counts.get(&l.id).copied().unwrap_or(0),
                ))
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn create_chat_list(
    app: AppHandle,
    name: String,
    color: Option<String>,
) -> Res<ChatList> {
    let list = ask(&app, REPLY_TIMEOUT, |reply| ChatMenuCommand::CreateList {
        name,
        color,
        reply,
    })
    .await?;
    Ok(dto_list(list))
}

#[tauri::command]
pub async fn rename_chat_list(app: AppHandle, id: String, name: String) -> Res<()> {
    ask(&app, REPLY_TIMEOUT, |reply| ChatMenuCommand::RenameList {
        id,
        name,
        reply,
    })
    .await
}

#[tauri::command]
pub async fn delete_chat_list(app: AppHandle, id: String) -> Res<()> {
    ask(&app, REPLY_TIMEOUT, |reply| ChatMenuCommand::DeleteList {
        id,
        reply,
    })
    .await
}

#[tauri::command]
pub async fn set_chat_in_list(
    app: AppHandle,
    chat: String,
    list_id: String,
    in_list: bool,
) -> Res<()> {
    ask(&app, REPLY_TIMEOUT, |reply| {
        ChatMenuCommand::SetChatInList {
            chat,
            list_id,
            in_list,
            reply,
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(id: &str) -> core::MessageKey {
        core::MessageKey {
            chat: "5511@s.whatsapp.net".into(),
            id: id.into(),
            from_me: false,
        }
    }

    #[test]
    fn forward_follows_whatsapp_limits() {
        let store = emberzap_store::SqliteChatStore::open_in_memory().unwrap();
        let chats = |n: usize| {
            (0..n)
                .map(|i| format!("{i}@s.whatsapp.net"))
                .collect::<Vec<_>>()
        };
        assert!(check_forward(&store, &[key("a")], &chats(5)).is_ok());
        assert!(check_forward(&store, &[key("a")], &chats(6)).is_err());
        let twice = vec!["a@s.whatsapp.net".to_owned(), "a@s.whatsapp.net".to_owned()];
        assert!(check_forward(&store, &[key("a")], &twice).is_err());

        store.set_message_forwarded(&key("b"), Some(127)).unwrap();
        let err = check_forward(&store, &[key("a"), key("b")], &chats(2)).unwrap_err();
        assert!(err.contains("com frequência"), "{err}");
        assert!(check_forward(&store, &[key("b")], &chats(1)).is_ok());
    }

    #[test]
    fn cache_reads_marks_and_user_lists() {
        let store = emberzap_store::SqliteChatStore::open_in_memory().unwrap();
        store.set_message_starred(&key("s"), true).unwrap();
        store.set_message_forwarded(&key("f"), Some(1)).unwrap();
        let list = |id: &str, list_type| core::ChatListRecord {
            id: id.into(),
            name: id.into(),
            color: None,
            list_type,
            deleted: false,
        };
        store.upsert_chat_list(&list("1", 5)).unwrap();
        // Lista predefinida ("Não lidas") não aparece como lista do usuário.
        store.upsert_chat_list(&list("2", 1)).unwrap();
        store
            .set_chat_in_list("1", "5511@s.whatsapp.net", true)
            .unwrap();
        store
            .set_chat_in_list("2", "5511@s.whatsapp.net", true)
            .unwrap();

        let mut cache = MenuCache::default();
        assert_eq!(
            cache.marks_of(&store, &key("s")),
            (true, dto::Forwarded::No)
        );
        assert_eq!(
            cache.marks_of(&store, &key("f")),
            (false, dto::Forwarded::Once)
        );
        assert_eq!(
            cache.marks_of(&store, &key("x")),
            (false, dto::Forwarded::No)
        );
        assert_eq!(cache.lists_of(&store, "5511@s.whatsapp.net"), ["1"]);
        assert!(cache.lists_of(&store, "outra@s.whatsapp.net").is_empty());
    }

    #[test]
    fn errors_start_capitalized() {
        assert_eq!(capitalize("não deu".into()), "Não deu");
        assert_eq!(capitalize(String::new()), "");
    }
}
