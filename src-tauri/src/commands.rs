//! Comandos IPC (`invoke`) de `ui/src/lib/ipc.ts`. Os argumentos chegam em camelCase do JS e
//! o Tauri os entrega nos parâmetros snake_case daqui. Erros vão para o JS como string.
//!
//! Leituras do store rodam em `spawn_blocking` (padrão `blocking()` do Cleaner): o SQLite e a
//! resolução de nomes não podem travar a thread principal nem o runtime assíncrono.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use emberzap_core::{Command, MAX_PINNED, MediaKind, PIN_LIMIT_MESSAGE, Reply, ReplyReceiver};
use tauri::{AppHandle, Manager, State};

use crate::convert::{self, Resolver};
use crate::dto::{
    Account, AudioDevice, AudioDevices, Chat, ConnectionState, Contact, GalleryItem, GalleryQuery,
    ImportedFile, LaunchInfo, MAX_SAFE_INTEGER, MediaKind as DtoMediaKind, Message, MessageKey,
    PlaybackState, PrivacyKey, PrivacySettings, PrivacyValue, Profile, Settings, VoiceNote,
};
use crate::state::{AppState, lock};

type Res<T> = Result<T, String>;

/// Trabalho bloqueante fora da thread da interface.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|err| format!("Tarefa interrompida: {err}"))?
}

fn err(error: anyhow::Error) -> String {
    format!("{error:#}")
}

/// Espera máxima por uma resposta do backend (consultas ao servidor do WhatsApp).
const REPLY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Manda um comando com [`Reply`] e espera a resposta.
async fn ask<T: Send + 'static>(
    app: &AppHandle,
    command: impl FnOnce(Reply<T>) -> Command,
) -> Res<T> {
    let (reply, rx): (Reply<T>, ReplyReceiver<T>) = Reply::channel();
    app.state::<AppState>().send(command(reply))?;
    match tokio::time::timeout(REPLY_TIMEOUT, rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err("O backend do WhatsApp não respondeu (sem conexão?).".into()),
        Err(_) => Err("O WhatsApp demorou demais para responder. Tente de novo.".into()),
    }
}

fn unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

// ───────────────────────────── App e conexão ─────────────────────────────

#[tauri::command]
pub fn launch_info(state: State<'_, AppState>) -> LaunchInfo {
    LaunchInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        demo: state.demo,
        effect: *lock(&state.effect),
    }
}

#[tauri::command]
pub fn get_connection(state: State<'_, AppState>) -> ConnectionState {
    lock(&state.connection).clone()
}

#[tauri::command]
pub fn get_account(state: State<'_, AppState>) -> Option<Account> {
    lock(&state.account).clone()
}

// ───────────────────────────── Leituras ─────────────────────────────

/// Conversa ou grupo sem nenhuma mensagem: o WhatsApp não lista. O histórico do celular traz
/// centenas assim (contatos com quem a conta nunca conversou). Fixadas e com não lidas ficam.
fn is_empty_chat(overview: &emberzap_core::ChatOverview) -> bool {
    use emberzap_core::ChatKind;
    let chat = &overview.chat;
    overview.last.is_none()
        && matches!(chat.kind, ChatKind::Direct | ChatKind::Group)
        && !chat.pinned
        && chat.unread == 0
}

/// Duas consultas no total (conversas com a última mensagem, e a agenda), qualquer que seja
/// o número de conversas: nomes, fotos e remetentes saem da agenda já carregada.
#[tauri::command]
pub async fn list_chats(app: AppHandle) -> Res<Vec<Chat>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let started = std::time::Instant::now();
        let chats = state.store.list_chats_with_last().map_err(err)?;
        let contacts = state.store.list_contacts().map_err(err)?;
        let avatars: std::collections::HashMap<String, PathBuf> = contacts
            .iter()
            .filter_map(|c| Some((c.jid.clone(), c.avatar_path.clone()?)))
            .collect();
        let mut resolver = Resolver::with_contacts(&app, &state, contacts);
        let out: Vec<Chat> = chats
            .into_iter()
            .filter(|o| !is_empty_chat(o))
            .map(|overview| {
                let avatar = avatars.get(&overview.chat.jid).cloned();
                resolver.chat(overview, avatar.as_deref())
            })
            .collect();
        log::debug!(
            "list_chats: {} conversas em {:?}",
            out.len(),
            started.elapsed()
        );
        if log::log_enabled!(log::Level::Trace)
            && let Some(first) = out.first()
        {
            log::trace!(
                "list_chats[0]: {}",
                serde_json::to_string(first).unwrap_or_default()
            );
        }
        Ok(out)
    })
    .await
}

#[tauri::command]
pub async fn get_chat(app: AppHandle, jid: String) -> Res<Option<Chat>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let chat = state.store.get_chat(&jid).map_err(err)?;
        let mut resolver = Resolver::new(&app, &state);
        Ok(chat.map(|c| resolver.chat_with_avatar(c)))
    })
    .await
}

#[tauri::command]
pub async fn list_gallery(app: AppHandle, query: GalleryQuery) -> Res<Vec<GalleryItem>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let query = convert::gallery_query(query);
        let messages = state.store.list_gallery(&query).map_err(err)?;
        crate::thumbnails::request_missing(&state, &messages);
        let mut resolver = Resolver::new(&app, &state);
        Ok(messages
            .into_iter()
            .map(|m| resolver.gallery_item(m))
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn list_messages(
    app: AppHandle,
    chat: String,
    before: Option<MessageKey>,
    limit: u32,
) -> Res<Vec<Message>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let before = before.map(convert::core_key);
        let limit = limit.clamp(1, 500) as usize;
        let messages = state
            .store
            .list_messages(&chat, before.as_ref(), limit)
            .map_err(err)?;
        crate::thumbnails::request_missing(&state, &messages);
        crate::thumbnails::request_missing_links(&state, &messages);
        let mut resolver = Resolver::new(&app, &state);
        Ok(messages.into_iter().map(|m| resolver.message(m)).collect())
    })
    .await
}

#[tauri::command]
pub async fn get_message(app: AppHandle, key: MessageKey) -> Res<Option<Message>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let message = state
            .store
            .get_message(&convert::core_key(key))
            .map_err(err)?;
        let mut resolver = Resolver::new(&app, &state);
        Ok(message.map(|m| resolver.message(m)))
    })
    .await
}

#[tauri::command]
pub async fn list_contacts(app: AppHandle) -> Res<Vec<Contact>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let contacts = state.store.list_contacts().map_err(err)?;
        let resolver = Resolver::new(&app, &state);
        Ok(contacts.into_iter().map(|c| resolver.contact(c)).collect())
    })
    .await
}

// ───────────────────────────── Ações no WhatsApp ─────────────────────────────

#[tauri::command]
pub fn send_text(
    state: State<'_, AppState>,
    chat: String,
    text: String,
    quoted: Option<MessageKey>,
) -> Res<()> {
    if text.trim().is_empty() {
        return Err("Mensagem vazia.".into());
    }
    state.send(Command::SendText {
        chat,
        text,
        quoted: quoted.map(convert::core_key),
    })
}

#[tauri::command]
pub fn send_media(
    state: State<'_, AppState>,
    chat: String,
    path: String,
    kind: DtoMediaKind,
    caption: Option<String>,
) -> Res<()> {
    let path = PathBuf::from(path);
    if !path.is_file() {
        return Err(format!("Arquivo não encontrado: {}", path.display()));
    }
    state.send(Command::SendMedia {
        chat,
        path,
        kind: convert::core_media_kind(kind),
        caption: caption.filter(|c| !c.trim().is_empty()),
    })
}

#[tauri::command]
pub fn mark_read(state: State<'_, AppState>, chat: String) -> Res<()> {
    state.send(Command::MarkRead { chat })
}

/// Áudio de voz recebido foi ouvido (grava e manda o recibo).
#[tauri::command]
pub fn mark_played(state: State<'_, AppState>, key: MessageKey) -> Res<()> {
    state.send(Command::MarkPlayed {
        key: convert::core_key(key),
    })
}

// ───────────────────────────── Ações de conversa ─────────────────────────────

#[tauri::command]
pub fn mark_unread(state: State<'_, AppState>, chat: String) -> Res<()> {
    state.send(Command::MarkUnread { chat })
}

/// A 4ª fixada é recusada aqui, na hora, com o erro do WhatsApp; o backend confere de novo.
#[tauri::command]
pub async fn set_pinned(app: AppHandle, chat: String, pinned: bool) -> Res<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        if pinned {
            let others = state
                .store
                .list_chats()
                .map_err(err)?
                .iter()
                .filter(|c| c.pinned && c.jid != chat)
                .count();
            if others >= MAX_PINNED {
                return Err(PIN_LIMIT_MESSAGE.into());
            }
        }
        state.send(Command::SetPinned { chat, pinned })
    })
    .await
}

#[tauri::command]
pub fn set_archived(state: State<'_, AppState>, chat: String, archived: bool) -> Res<()> {
    state.send(Command::SetArchived { chat, archived })
}

/// `until_secs`: Unix em segundos; `Number.MAX_SAFE_INTEGER` (ou mais) = para sempre.
#[tauri::command]
pub fn set_muted(state: State<'_, AppState>, chat: String, until_secs: Option<i64>) -> Res<()> {
    let until = match until_secs {
        None => None,
        Some(secs) if secs >= MAX_SAFE_INTEGER => Some(i64::MAX),
        Some(secs) if secs <= unix_secs() => {
            return Err("O fim do silêncio precisa estar no futuro.".into());
        }
        Some(secs) => Some(secs),
    };
    state.send(Command::SetMuted { chat, until })
}

#[tauri::command]
pub fn delete_chat(state: State<'_, AppState>, chat: String) -> Res<()> {
    state.send(Command::DeleteChat { chat })
}

#[tauri::command]
pub fn clear_chat(state: State<'_, AppState>, chat: String) -> Res<()> {
    state.send(Command::ClearChat { chat })
}

/// Teto por chamada: a seleção da galeria não passa disso na prática, e cada uma vira uma
/// mutação de app state.
const MAX_DELETE_FOR_ME: usize = 500;

#[tauri::command]
pub fn delete_for_me(state: State<'_, AppState>, keys: Vec<MessageKey>) -> Res<()> {
    if keys.is_empty() {
        return Ok(());
    }
    if keys.len() > MAX_DELETE_FOR_ME {
        return Err(format!(
            "Selecione no máximo {MAX_DELETE_FOR_ME} mensagens de cada vez."
        ));
    }
    state.send(Command::DeleteForMe {
        keys: keys.into_iter().map(convert::core_key).collect(),
    })
}

/// Prazos que o WhatsApp oferece: 24 horas, 7 dias e 90 dias.
const DISAPPEARING_CHOICES: [u32; 3] = [86_400, 604_800, 7_776_000];

fn disappearing(secs: Option<u32>) -> Res<Option<u32>> {
    match secs.filter(|&s| s > 0) {
        None => Ok(None),
        Some(s) if DISAPPEARING_CHOICES.contains(&s) => Ok(Some(s)),
        Some(_) => Err("Escolha 24 horas, 7 dias ou 90 dias.".into()),
    }
}

#[tauri::command]
pub async fn set_chat_disappearing(app: AppHandle, chat: String, secs: Option<u32>) -> Res<()> {
    let secs = disappearing(secs)?;
    ask(&app, |reply| Command::SetChatDisappearing {
        chat,
        secs,
        reply,
    })
    .await
}

// ───────────────────────────── Perfil, privacidade e bloqueios ─────────────────────────────

#[tauri::command]
pub async fn get_profile(app: AppHandle) -> Res<Profile> {
    let profile = ask(&app, |reply| Command::GetProfile { reply }).await?;
    let state = app.state::<AppState>();
    let resolver = Resolver::new(&app, &state);
    Ok(resolver.profile(profile))
}

/// Limite do WhatsApp para o nome de perfil.
const MAX_PUSH_NAME: usize = 25;
/// Limite do WhatsApp para o recado.
const MAX_ABOUT: usize = 139;

#[tauri::command]
pub async fn set_push_name(app: AppHandle, name: String) -> Res<()> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err("O nome não pode ficar vazio.".into());
    }
    if name.chars().count() > MAX_PUSH_NAME {
        return Err(format!("O nome pode ter até {MAX_PUSH_NAME} caracteres."));
    }
    ask(&app, |reply| Command::SetPushName { name, reply }).await
}

#[tauri::command]
pub async fn set_about(app: AppHandle, text: String) -> Res<()> {
    let text = text.trim().to_owned();
    if text.chars().count() > MAX_ABOUT {
        return Err(format!("O recado pode ter até {MAX_ABOUT} caracteres."));
    }
    ask(&app, |reply| Command::SetAbout { text, reply }).await
}

/// Lado da foto de perfil que o WhatsApp usa.
const PROFILE_PICTURE_SIDE: u32 = 640;

/// Recorta o quadrado central, reduz para 640 px e codifica em JPEG.
pub(crate) fn profile_jpeg(path: &Path) -> Res<Vec<u8>> {
    let image = image::ImageReader::open(path)
        .map_err(|e| format!("Não deu para abrir a imagem: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("Não deu para ler a imagem: {e}"))?
        .decode()
        .map_err(|e| format!("Imagem inválida ou formato não suportado: {e}"))?;
    let side = image.width().min(image.height());
    if side == 0 {
        return Err("A imagem está vazia.".into());
    }
    let x = (image.width() - side) / 2;
    let y = (image.height() - side) / 2;
    let square = image.crop_imm(x, y, side, side);
    let target = side.min(PROFILE_PICTURE_SIDE);
    let resized = square
        .resize_exact(target, target, image::imageops::FilterType::Lanczos3)
        .to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88)
        .encode_image(&resized)
        .map_err(|e| format!("Não deu para converter a imagem: {e}"))?;
    Ok(out)
}

#[tauri::command]
pub async fn set_profile_picture(app: AppHandle, source_path: String) -> Res<()> {
    let jpeg = blocking(move || profile_jpeg(Path::new(&source_path))).await?;
    ask(&app, |reply| Command::SetProfilePicture { jpeg, reply }).await
}

#[tauri::command]
pub async fn remove_profile_picture(app: AppHandle) -> Res<()> {
    ask(&app, |reply| Command::RemoveProfilePicture { reply }).await
}

#[tauri::command]
pub async fn get_privacy(app: AppHandle) -> Res<PrivacySettings> {
    let settings = ask(&app, |reply| Command::GetPrivacy { reply }).await?;
    Ok(convert::privacy(&settings))
}

#[tauri::command]
pub async fn set_privacy(app: AppHandle, key: PrivacyKey, value: PrivacyValue) -> Res<()> {
    let setting = convert::core_privacy_setting(key);
    let value = convert::core_privacy_value(value);
    if !setting.accepts(value) {
        return Err("Essa opção não vale para esta configuração.".into());
    }
    ask(&app, |reply| Command::SetPrivacy {
        setting,
        value,
        reply,
    })
    .await
}

#[tauri::command]
pub async fn set_default_disappearing(app: AppHandle, secs: Option<u32>) -> Res<()> {
    let secs = disappearing(secs)?;
    ask(&app, |reply| Command::SetDefaultDisappearing {
        secs,
        reply,
    })
    .await
}

#[tauri::command]
pub async fn get_blocklist(app: AppHandle) -> Res<Vec<Contact>> {
    let jids = ask(&app, |reply| Command::GetBlocklist { reply }).await?;
    blocking(move || {
        let state = app.state::<AppState>();
        let resolver = Resolver::new(&app, &state);
        Ok(jids
            .into_iter()
            .map(|jid| {
                let contact = state.store.get_contact(&jid).ok().flatten().unwrap_or(
                    emberzap_core::Contact {
                        jid,
                        name: None,
                        push_name: None,
                        avatar_path: None,
                    },
                );
                resolver.contact(contact)
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn block(app: AppHandle, jid: String) -> Res<()> {
    ask(&app, |reply| Command::Block { jid, reply }).await
}

#[tauri::command]
pub async fn unblock(app: AppHandle, jid: String) -> Res<()> {
    ask(&app, |reply| Command::Unblock { jid, reply }).await
}

#[tauri::command]
pub fn download_media(state: State<'_, AppState>, key: MessageKey) -> Res<()> {
    state.send(Command::DownloadMedia {
        key: convert::core_key(key),
    })
}

#[tauri::command]
pub fn react(state: State<'_, AppState>, key: MessageKey, emoji: String) -> Res<()> {
    state.send(Command::React {
        key: convert::core_key(key),
        emoji,
    })
}

#[tauri::command]
pub fn revoke(state: State<'_, AppState>, key: MessageKey) -> Res<()> {
    state.send(Command::Revoke {
        key: convert::core_key(key),
    })
}

/// Prazos que o WhatsApp oferece ao fixar: 24 horas, 7 dias e 30 dias.
const PIN_DURATIONS: [u32; 3] = [86_400, 7 * 86_400, 30 * 86_400];

#[tauri::command]
pub fn pin_message(
    state: State<'_, AppState>,
    key: MessageKey,
    pinned: bool,
    duration_secs: u32,
) -> Res<()> {
    if pinned && !PIN_DURATIONS.contains(&duration_secs) {
        return Err("Escolha 24 horas, 7 dias ou 30 dias.".into());
    }
    state.send(Command::Pin {
        key: convert::core_key(key),
        pinned,
        duration_secs,
    })
}

/// Mensagens fixadas da conversa (as que ainda valem), da mais recente para a mais antiga.
#[tauri::command]
pub async fn list_pinned(app: AppHandle, chat: String) -> Res<Vec<crate::dto::PinnedMessage>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let pins = state.store.pinned_messages(&chat, now).map_err(err)?;
        let mut resolver = Resolver::new(&app, &state);
        let mut out = Vec::with_capacity(pins.len());
        for (key, expires_at) in pins {
            // Fixada que ainda não chegou ao armazenamento (histórico parcial) fica de fora.
            if let Some(message) = state.store.get_message(&key).map_err(err)? {
                out.push(crate::dto::PinnedMessage {
                    message: resolver.message(message),
                    expires_at,
                });
            }
        }
        Ok(out)
    })
    .await
}

#[tauri::command]
pub fn edit_message(state: State<'_, AppState>, key: MessageKey, text: String) -> Res<()> {
    if text.trim().is_empty() {
        return Err("Mensagem vazia.".into());
    }
    state.send(Command::Edit {
        key: convert::core_key(key),
        text,
    })
}

#[tauri::command]
pub fn set_typing(state: State<'_, AppState>, chat: String, typing: bool) -> Res<()> {
    state.send(Command::SetTyping { chat, typing })
}

#[tauri::command]
pub fn subscribe_presence(state: State<'_, AppState>, jid: String) -> Res<()> {
    state.send(Command::SubscribePresence { jid })
}

/// `group`: um grupo em comum, para a foto de quem não está na agenda.
#[tauri::command]
pub fn fetch_avatar(state: State<'_, AppState>, jid: String, group: Option<String>) -> Res<()> {
    state.send(Command::FetchAvatar { jid, group })
}

/// Foto de perfil (ou do grupo) em tamanho cheio, para ver ampliada; `None` = sem foto.
#[tauri::command]
pub async fn fetch_full_avatar(
    app: AppHandle,
    jid: String,
    group: Option<String>,
) -> Res<Option<String>> {
    let path = ask(&app, |reply| Command::FetchFullAvatar { jid, group, reply }).await?;
    Ok(path.and_then(|p| app.state::<AppState>().assets.url(&p)))
}

#[tauri::command]
pub fn request_pairing_code(state: State<'_, AppState>, phone: String) -> Res<()> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < 8 {
        return Err("Informe o número com DDI e DDD, só dígitos.".into());
    }
    state.send(Command::RequestPairingCode { phone: digits })
}

#[tauri::command]
pub fn reconnect(state: State<'_, AppState>) -> Res<()> {
    state.send(Command::Reconnect)
}

#[tauri::command]
pub fn logout(state: State<'_, AppState>) -> Res<()> {
    state.send(Command::Logout)
}

// ───────────────────────────── Arquivos ─────────────────────────────

/// Extensões que o Windows executa ao abrir: nunca abrimos direto (use "Mostrar na pasta").
const EXECUTABLE: &[&str] = &[
    "exe",
    "com",
    "bat",
    "cmd",
    "msi",
    "msix",
    "appx",
    "ps1",
    "psm1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "scr",
    "pif",
    "lnk",
    "url",
    "hta",
    "cpl",
    "jar",
    "reg",
    "inf",
    "scf",
    "msc",
    "application",
    "appref-ms",
    "gadget",
];

fn is_executable(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXECUTABLE.contains(&e.to_ascii_lowercase().as_str()))
}

/// Só arquivos que o app conhece: das pastas de mídia/avatares/temporária, ou anexos que o
/// usuário enviou (já liberados no escopo de assets).
fn known_file(app: &AppHandle, state: &AppState, path: &Path) -> Res<PathBuf> {
    let path = path
        .canonicalize()
        .map_err(|e| format!("Arquivo não encontrado ({e}): {}", path.display()))?;
    let path = strip_verbatim(&path);
    let in_dirs = state.assets.dirs().iter().any(|dir| {
        dir.canonicalize()
            .is_ok_and(|dir| path.starts_with(strip_verbatim(&dir)))
    });
    if in_dirs || app.asset_protocol_scope().is_allowed(&path) {
        Ok(path)
    } else {
        Err("Esse arquivo não pertence a uma conversa do EmberZap.".into())
    }
}

/// `canonicalize` no Windows devolve `\\?\C:\...`; o Explorer e o escopo querem `C:\...`.
fn strip_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path.to_owned(),
    }
}

#[tauri::command]
pub async fn open_path(app: AppHandle, path: String) -> Res<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let path = known_file(&app, &state, Path::new(&path))?;
        if is_executable(&path) {
            return Err(
                "Por segurança o EmberZap não abre programas. Use \"Mostrar na pasta\".".into(),
            );
        }
        // O Explorer abre o arquivo com o aplicativo padrão (sem passar pelo `cmd`).
        std::process::Command::new("explorer.exe")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Não deu para abrir o arquivo: {e}"))?;
        Ok(())
    })
    .await
}

/// "Salvar como…" de uma mídia: copia o arquivo da conversa para o destino escolhido no
/// diálogo do Windows (que já pergunta antes de substituir).
#[tauri::command]
pub async fn save_file_as(app: AppHandle, path: String, dest: String) -> Res<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let source = known_file(&app, &state, Path::new(&path))?;
        let dest = PathBuf::from(dest.trim());
        if dest.as_os_str().is_empty() || dest.parent().is_none() {
            return Err("Escolha onde salvar o arquivo.".into());
        }
        std::fs::copy(&source, &dest).map_err(|e| format!("Não deu para salvar o arquivo: {e}"))?;
        Ok(())
    })
    .await
}

/// Compartilha uma mídia pela janela "Compartilhar" do Windows (e-mail, Teams, Nearby…).
#[tauri::command]
pub async fn share_file(app: AppHandle, path: String) -> Res<()> {
    let file = blocking({
        let app = app.clone();
        move || known_file(&app, &app.state::<AppState>(), Path::new(&path))
    })
    .await?;
    crate::share::show(&app, file)
}

/// Abre um link no navegador padrão. Só `http(s)` e `mailto`: um `file:` ou outro esquema
/// vindo de mensagem poderia abrir programas.
#[tauri::command]
pub async fn open_url(url: String) -> Res<()> {
    blocking(move || {
        let url = url.trim().to_owned();
        let lower = url.to_ascii_lowercase();
        let allowed = ["http://", "https://", "mailto:"]
            .iter()
            .any(|p| lower.starts_with(p));
        if !allowed || url.chars().any(char::is_control) {
            return Err("Esse link não pode ser aberto.".into());
        }
        launch_url(&url)
    })
    .await
}

/// Entrega o endereço a quem o Windows associa ao esquema (o navegador padrão, o app de
/// e-mail). Pelo `explorer.exe <url>`, endereços com `?`/`=` às vezes abriam o próprio
/// Explorer numa pasta em vez do navegador; o `ShellExecuteW` com "open" é o caminho certo.
#[cfg(windows)]
fn launch_url(url: &str) -> Res<()> {
    use windows::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};

    let target = HSTRING::from(url);
    // SAFETY: a documentação pede COM iniciado na thread antes do ShellExecute (alguns
    // manipuladores de protocolo usam COM); "já iniciado" não é erro. `target` vive até o fim
    // da chamada.
    let result = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL)
    };
    // Mais de 32 = sucesso (o retorno é um código, não um identificador de verdade).
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "Não deu para abrir o link (erro {}).",
            result.0 as isize
        ))
    }
}

#[cfg(not(windows))]
fn launch_url(url: &str) -> Res<()> {
    std::process::Command::new("xdg-open")
        .arg(url)
        .spawn()
        .map_err(|e| format!("Não deu para abrir o link: {e}"))?;
    Ok(())
}

#[tauri::command]
pub async fn reveal_path(app: AppHandle, path: String) -> Res<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let path = known_file(&app, &state, Path::new(&path))?;
        reveal(&path)
    })
    .await
}

#[cfg(windows)]
fn reveal(path: &Path) -> Res<()> {
    use std::os::windows::process::CommandExt as _;
    // `/select,"C:\com espaço\x"`: o Explorer não aceita o argumento inteiro entre aspas.
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map_err(|e| format!("Não deu para abrir o Explorer: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
fn reveal(path: &Path) -> Res<()> {
    let dir = path.parent().unwrap_or(path);
    std::process::Command::new("xdg-open")
        .arg(dir)
        .spawn()
        .map_err(|e| format!("Não deu para abrir a pasta: {e}"))?;
    Ok(())
}

/// Nome de arquivo seguro: só o último componente, sem caracteres proibidos no Windows.
fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_owned();
    let cleaned: String = cleaned.chars().take(120).collect();
    if cleaned.is_empty() {
        "arquivo".to_owned()
    } else {
        cleaned
    }
}

/// Teto de `save_temp`, que recebe o arquivo em base64 (data URLs e o simulador do navegador).
/// Acima disso fica lento e pesado na memória.
const MAX_TEMP_BYTES: usize = 100 * 1024 * 1024;

/// Teto de `save_temp_raw` (arrastar e colar no app). O arquivo inteiro passa pela memória
/// do WebView, então arquivos maiores vão pelo botão de anexar (diálogo nativo, só o
/// caminho). A interface confere antes de ler o arquivo (`MAX_TEMP_RAW_BYTES` em `ipc.ts`).
const MAX_TEMP_RAW_BYTES: usize = 1024 * 1024 * 1024;

fn check_temp_size(file_name: &str, base64_len: usize) -> Res<()> {
    let estimated = base64_len / 4 * 3;
    if estimated > MAX_TEMP_BYTES {
        return Err(format!(
            "\"{}\" tem {} MB; arrastar ou colar aceita até {} MB. Use o botão de anexar para \
             arquivos maiores.",
            safe_file_name(file_name),
            estimated.div_ceil(1024 * 1024),
            MAX_TEMP_BYTES / (1024 * 1024)
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn save_temp(app: AppHandle, file_name: String, bytes_base64: String) -> Res<String> {
    blocking(move || {
        let state = app.state::<AppState>();
        // Aceita também um data URL inteiro (`data:image/png;base64,...`).
        let payload = bytes_base64
            .split_once(";base64,")
            .map_or(bytes_base64.as_str(), |(_, b)| b);
        check_temp_size(&file_name, payload.trim().len())?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(payload.trim())
            .map_err(|e| format!("Conteúdo inválido: {e}"))?;
        write_temp(&state.tmp_dir, &file_name, &bytes)
    })
    .await
}

/// Arrastar e colar no app: os bytes crus do arquivo no corpo do `invoke` (sem base64) e o
/// nome no cabeçalho `x-file-name`, codificado com `encodeURIComponent`.
#[tauri::command]
pub async fn save_temp_raw(app: AppHandle, request: tauri::ipc::Request<'_>) -> Res<String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Conteúdo inválido: esperava os bytes do arquivo.".into());
    };
    let file_name = request
        .headers()
        .get("x-file-name")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .unwrap_or_else(|| "arquivo".to_owned());
    if bytes.len() > MAX_TEMP_RAW_BYTES {
        return Err(format!(
            "\"{}\" tem {} MB; arrastar ou colar aceita até {} MB. Use o botão de anexar para \
             arquivos maiores.",
            safe_file_name(&file_name),
            bytes.len().div_ceil(1024 * 1024),
            MAX_TEMP_RAW_BYTES / (1024 * 1024)
        ));
    }
    let tmp_dir = app.state::<AppState>().tmp_dir.clone();
    // Grava direto do corpo emprestado, sem copiar o arquivo para outra tarefa; o runtime do
    // Tauri é multi-thread, então só esta thread fica ocupada.
    tokio::task::block_in_place(|| write_temp(&tmp_dir, &file_name, bytes))
}

/// Grava um anexo em temporário e devolve o caminho. Uma subpasta por arquivo, com o nome
/// original: o nome do arquivo vira o nome do documento enviado, e um prefixo de data nele
/// aparecia para quem recebe.
fn write_temp(tmp_dir: &std::path::Path, file_name: &str, bytes: &[u8]) -> Res<String> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = tmp_dir.join(format!("up-{}-{n}", unix_millis()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(safe_file_name(file_name));
    std::fs::write(&path, bytes).map_err(|e| format!("Não deu para gravar: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

/// Desfaz o `encodeURIComponent` (`%C3%A9` → `é`); sequências inválidas ficam como estão.
fn percent_decode(text: &str) -> String {
    let src = text.as_bytes();
    let mut out = Vec::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        let hex = src
            .get(i + 1..i + 3)
            .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (src[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ───────────────────────────── Áudio ─────────────────────────────

#[tauri::command]
pub async fn voice_start(app: AppHandle) -> Res<()> {
    // `Recorder::start` abre o microfone e demora ~0,1 s: nunca na thread principal.
    blocking(move || app.state::<AppState>().audio.start_recording(&app)).await
}

#[tauri::command]
pub async fn voice_stop(app: AppHandle, chat: Option<String>) -> Res<Option<VoiceNote>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let Some(chat) = chat else {
            state.audio.stop_recording(None)?;
            return Ok(None);
        };
        std::fs::create_dir_all(&state.tmp_dir).map_err(|e| e.to_string())?;
        let out = state.tmp_dir.join(format!("voice-{}.ogg", unix_millis()));
        let Some(note) = state.audio.stop_recording(Some(&out))? else {
            return Ok(None);
        };
        state.send(Command::SendMedia {
            chat,
            path: note.path.clone(),
            kind: MediaKind::Voice,
            caption: None,
        })?;
        Ok(Some(VoiceNote {
            path: note.path.to_string_lossy().into_owned(),
            duration_secs: note.duration_secs,
            waveform: note.waveform.to_vec(),
        }))
    })
    .await
}

/// Para a gravação e só guarda o arquivo (som de figurinha), sem enviar.
#[tauri::command]
pub async fn voice_stop_keep(app: AppHandle) -> Res<Option<VoiceNote>> {
    blocking(move || {
        let state = app.state::<AppState>();
        std::fs::create_dir_all(&state.tmp_dir).map_err(|e| e.to_string())?;
        let out = state.tmp_dir.join(format!("voice-{}.ogg", unix_millis()));
        Ok(state
            .audio
            .stop_recording(Some(&out))?
            .map(|note| VoiceNote {
                path: note.path.to_string_lossy().into_owned(),
                duration_secs: note.duration_secs,
                waveform: note.waveform.to_vec(),
            }))
    })
    .await
}

#[tauri::command]
pub async fn audio_play(app: AppHandle, path: String) -> Res<()> {
    let state = app.state::<AppState>();
    let path = known_file(&app, &state, Path::new(&path))?;
    state.audio.play(&app, &path)
}

#[tauri::command]
pub async fn audio_toggle(app: AppHandle) -> Res<()> {
    app.state::<AppState>().audio.toggle(&app)
}

#[tauri::command]
pub async fn audio_stop(app: AppHandle) -> Res<()> {
    app.state::<AppState>().audio.stop(&app)
}

#[tauri::command]
pub async fn audio_seek(app: AppHandle, position_ms: u64) -> Res<()> {
    app.state::<AppState>().audio.seek(&app, position_ms)
}

#[tauri::command]
pub async fn audio_speed(app: AppHandle, speed: f32) -> Res<()> {
    app.state::<AppState>().audio.set_speed(&app, speed)
}

#[tauri::command]
pub async fn audio_state(app: AppHandle) -> Res<PlaybackState> {
    app.state::<AppState>().audio.state()
}

fn audio_devices(devices: Vec<emberzap_media::AudioDevice>) -> Vec<AudioDevice> {
    devices
        .into_iter()
        .map(|d| AudioDevice {
            id: d.id,
            name: d.name,
            is_default: d.is_default,
        })
        .collect()
}

/// Consulta cada dispositivo (dezenas de ms): fora da thread principal.
#[tauri::command]
pub async fn list_audio_devices() -> Res<AudioDevices> {
    blocking(|| {
        let inputs = emberzap_media::input_devices()
            .map_err(|e| format!("Não deu para listar os microfones: {e:#}"))?;
        let outputs = emberzap_media::output_devices()
            .map_err(|e| format!("Não deu para listar as saídas de áudio: {e:#}"))?;
        Ok(AudioDevices {
            inputs: audio_devices(inputs),
            outputs: audio_devices(outputs),
        })
    })
    .await
}

#[tauri::command]
pub fn test_audio_output(state: State<'_, AppState>) -> Res<()> {
    let device = state.settings().output_device;
    emberzap_media::play_tone(device.as_deref(), emberzap_media::Tone::Test)
        .map_err(|e| format!("Não deu para tocar o som de teste: {e:#}"))
}

// ───────────────────────────── Configurações e janela ─────────────────────────────

/// Com `imageUrl` de cada fundo com imagem (padrões e por conversa) preenchida pelo protocolo
/// de assets (`data_dir/backgrounds` é liberado em `Assets::install`).
#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    let mut settings = state.settings();
    for background in settings.backgrounds_mut() {
        background.image_url = background
            .image_path
            .as_deref()
            .and_then(|path| state.assets.url(Path::new(path)));
    }
    settings.custom_emoji_font_url = settings
        .custom_emoji_font_path
        .as_deref()
        .map(Path::new)
        .filter(|p| p.is_file())
        .and_then(|p| state.assets.url(p));
    settings
}

/// Copia uma fonte de emoji (.ttf/.otf/.woff2) escolhida pelo usuário para `data_dir/fonts`.
/// Só passa a valer quando a interface gravar o caminho com `set_settings`.
#[tauri::command]
pub async fn import_emoji_font(app: AppHandle, source_path: String) -> Res<ImportedFile> {
    blocking(move || {
        let state = app.state::<AppState>();
        let path = crate::imports::import_emoji_font(
            Path::new(&source_path),
            &crate::settings::fonts_dir(&state.data_dir),
        )
        .map_err(err)?;
        let url = state
            .assets
            .url(&path)
            .ok_or("A pasta de fontes não está liberada para a interface.")?;
        log::info!("fonte de emoji importada: {}", path.display());
        Ok(ImportedFile {
            path: path.to_string_lossy().into_owned(),
            url,
        })
    })
    .await
}

/// Valida, grava e aplica na hora: tema/efeito da janela, ícone do programa e limpeza dos
/// fundos que deixaram de ser usados.
#[tauri::command]
pub fn set_settings(app: AppHandle, settings: Settings) -> Res<()> {
    let state = app.state::<AppState>();
    let mut settings = settings;
    crate::settings::validate(&settings, &state.data_dir)?;
    crate::settings::clear_urls(&mut settings);
    let previous = state.settings();
    if previous.launch_at_startup != settings.launch_at_startup {
        crate::startup::set(settings.launch_at_startup)?;
    }
    if previous.output_device != settings.output_device {
        state.audio.set_output(&app, settings.output_device.clone());
    }
    if previous.input_device != settings.input_device
        || previous.output_device != settings.output_device
    {
        crate::calls::devices_changed(&app, &settings);
    }
    state
        .auto_download
        .set(crate::settings::auto_download_policy(&settings));
    let changed_look = {
        let mut current = lock(&state.settings);
        let changed = current.theme != settings.theme || current.effect != settings.effect;
        *current = settings.clone();
        // Ainda com as configurações travadas (mesma ordem de `clean_backgrounds`): o fundo
        // importado que agora é usado deixa de ser "pendente".
        let used = crate::imports::referenced_backgrounds(
            &current,
            &crate::settings::backgrounds_dir(&state.data_dir),
        );
        lock(&state.pending_backgrounds).retain(|name| !used.contains(name));
        changed
    };
    // Gravar pode falhar (disco cheio); a configuração vale nesta sessão mesmo assim.
    if let Err(e) = crate::settings::save(&state.data_dir, &settings) {
        log::warn!("não deu para salvar as configurações: {e:#}");
    }
    if changed_look {
        let effect = crate::window::reapply(&app);
        log::info!("efeito da janela: {effect:?}");
    }
    crate::app_icon::apply_if_changed(&app);
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::imports::clean_backgrounds(&handle.state::<AppState>());
    });
    Ok(())
}

/// Copia (reduzida) uma imagem para `data_dir/backgrounds`. Só vira fundo de fato quando a
/// interface gravar o caminho com `set_settings`.
#[tauri::command]
pub async fn import_background(app: AppHandle, source_path: String) -> Res<ImportedFile> {
    blocking(move || {
        let state = app.state::<AppState>();
        let prepared = crate::imports::prepare_background(Path::new(&source_path)).map_err(err)?;
        // Pendente antes de existir no disco: uma limpeza concorrente nunca o vê sem proteção.
        lock(&state.pending_backgrounds).insert(crate::imports::name_key(&prepared.file_name));
        let path = prepared
            .write_to(&crate::settings::backgrounds_dir(&state.data_dir))
            .map_err(err)?;
        let url = state
            .assets
            .url(&path)
            .ok_or("A pasta de fundos não está liberada para a interface.")?;
        log::info!("fundo importado: {}", path.display());
        Ok(ImportedFile {
            path: path.to_string_lossy().into_owned(),
            url,
        })
    })
    .await
}

/// Gera `data_dir/icon/custom.png` (256×256) e `custom-32.png`. A URL leva `?v=` porque o
/// arquivo é sempre o mesmo e o WebView guardaria a imagem anterior em cache.
#[tauri::command]
pub async fn import_app_icon(app: AppHandle, source_path: String) -> Res<ImportedFile> {
    blocking(move || {
        let state = app.state::<AppState>();
        let path = crate::imports::import_app_icon(
            Path::new(&source_path),
            &crate::settings::icon_dir(&state.data_dir),
        )
        .map_err(err)?;
        let url = state
            .assets
            .url(&path)
            .ok_or("A pasta do ícone não está liberada para a interface.")?;
        log::info!("ícone personalizado importado: {}", path.display());
        Ok(ImportedFile {
            path: path.to_string_lossy().into_owned(),
            url: format!("{url}?v={}", unix_millis()),
        })
    })
    .await
}

#[tauri::command]
pub fn set_unread_badge(app: AppHandle, count: u32) {
    let state = app.state::<AppState>();
    if state.unread_total.swap(count, Ordering::SeqCst) == count {
        return;
    }
    crate::window::set_taskbar_badge(&app, count);
    crate::tray::set_unread(&app, count);
}

#[tauri::command]
pub fn set_active_chat(state: State<'_, AppState>, jid: Option<String>) {
    *lock(&state.active_chat) = jid;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_sanitized() {
        assert_eq!(safe_file_name(r"..\..\Windows\evil.exe"), "evil.exe");
        assert_eq!(safe_file_name("a:b*c?.png"), "a_b_c_.png");
        assert_eq!(safe_file_name("..."), "arquivo");
        assert_eq!(safe_file_name(""), "arquivo");
    }

    #[test]
    fn temp_files_are_limited_to_100_mb() {
        assert_eq!(check_temp_size("a.png", 1024), Ok(()));
        // 100 MB exatos em base64 (4 caracteres a cada 3 bytes) passam.
        assert_eq!(check_temp_size("a.mp4", MAX_TEMP_BYTES / 3 * 4), Ok(()));
        let error = check_temp_size(r"C:\x\video.mp4", 200 * 1024 * 1024).unwrap_err();
        assert!(error.starts_with("\"video.mp4\" tem 150 MB"), "{error}");
        assert!(error.contains("até 100 MB"), "{error}");
    }

    #[test]
    fn file_name_header_is_percent_decoded() {
        assert_eq!(
            percent_decode("v%C3%ADdeo%20f%C3%A9rias.mp4"),
            "vídeo férias.mp4"
        );
        assert_eq!(percent_decode("plain.txt"), "plain.txt");
        // Sequências incompletas ou inválidas ficam como vieram.
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("a%zzb%+5"), "a%zzb%+5");
    }

    #[test]
    fn temp_file_keeps_the_original_name() {
        let dir = std::env::temp_dir().join(format!("emberzap-test-{}", unix_millis()));
        let path = write_temp(&dir, r"..\x\foto: praia?.jpg", b"jpeg").unwrap();
        assert!(path.ends_with("foto_ praia_.jpg"), "{path}");
        assert_eq!(std::fs::read(&path).unwrap(), b"jpeg");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn disappearing_accepts_only_whatsapp_choices() {
        assert_eq!(disappearing(None), Ok(None));
        assert_eq!(disappearing(Some(0)), Ok(None));
        assert_eq!(disappearing(Some(604_800)), Ok(Some(604_800)));
        assert!(disappearing(Some(60)).is_err());
    }

    #[test]
    fn profile_picture_is_square_jpeg() {
        let dir = std::env::temp_dir().join(format!("emberzap-pfp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("foto.png");
        image::RgbImage::new(1200, 800).save(&path).unwrap();
        let jpeg = profile_jpeg(&path).unwrap();
        let back = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((back.width(), back.height()), (640, 640));
        assert!(jpeg.starts_with(&[0xFF, 0xD8]));
        let small = dir.join("pequena.png");
        image::RgbImage::new(300, 100).save(&small).unwrap();
        let back = image::load_from_memory(&profile_jpeg(&small).unwrap()).unwrap();
        assert_eq!((back.width(), back.height()), (100, 100));
        std::fs::write(dir.join("ruim.png"), b"nada").unwrap();
        assert!(profile_jpeg(&dir.join("ruim.png")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn executables_are_detected() {
        assert!(is_executable(Path::new(r"C:\x\setup.EXE")));
        assert!(is_executable(Path::new("a.lnk")));
        assert!(!is_executable(Path::new("foto.jpg")));
        assert!(!is_executable(Path::new("sem_extensao")));
    }

    #[test]
    fn verbatim_prefix_is_removed() {
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\C:\a\b.txt")),
            PathBuf::from(r"C:\a\b.txt")
        );
        assert_eq!(strip_verbatim(Path::new(r"C:\a")), PathBuf::from(r"C:\a"));
    }
}
