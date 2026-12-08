//! Painel de expressões: figurinhas e GIFs recentes, favoritas, pacotes e criação de figurinha.
//!
//! - Recentes: as que você enviou (pelo último uso) e depois as recebidas, sem repetir. O
//!   `id` é o SHA-256 do arquivo (hex): o `file_sha256` do proto guardado no `opaque` ou, sem
//!   ele, o hash do arquivo baixado.
//! - Favoritas: a `whatsapp-rust` não entrega as favoritas que vêm do celular (a ação
//!   `favoriteSticker` do app state é descartada ao chegar), então a lista mora em
//!   `<pasta de mídia>/stickers/favorites.json`; marcar/desmarcar também envia a ação ao
//!   app state, para o celular ver.
//! - Pacotes: a biblioteca só busca um pacote do WhatsApp pelo id (não lista os instalados nem
//!   o catálogo), então `list_sticker_packs` devolve vazio e `{ pack }` também.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use emberzap_core::{
    Command, MediaCommand, MediaKind, Message, MessageContent, MessageKey, Reply, ReplyReceiver,
};
use image::{DynamicImage, ImageReader, RgbaImage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager};

use crate::convert::{self, Resolver};
use crate::dto;
use crate::state::{AppState, lock};

type Res<T> = Result<T, String>;

/// Mensagens lidas do banco por lista (antes de juntar as repetidas).
const SCAN_LIMIT: usize = 2000;
/// Itens devolvidos por aba.
const LIST_LIMIT: usize = 80;
const STICKER_SIDE: u32 = 512;
const REPLY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PickerKind {
    Sticker,
    Gif,
}

/// `PickerMediaItem` do `types.ts`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickerMediaItem {
    pub id: String,
    pub kind: PickerKind,
    pub media: dto::Media,
    pub favorite: bool,
    pub last_used: Option<i64>,
    pub emojis: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NamedSource {
    RecentStickers,
    FavoriteStickers,
    RecentGifs,
}

/// `PickerSource` do `types.ts`: um dos nomes ou `{ pack: string }`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum PickerSource {
    Named(NamedSource),
    Pack { pack: String },
}

/// `StickerPack` do `types.ts`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StickerPack {
    pub id: String,
    pub name: String,
    pub tray: Option<String>,
    pub item_count: u32,
}

/// Uma figurinha/GIF distinto, com a mensagem que o representa.
#[derive(Clone, Debug)]
struct Entry {
    id: String,
    message: Message,
    last_used: Option<i64>,
    emojis: Vec<String>,
    label: Option<String>,
}

fn media_of(message: &Message) -> Option<&emberzap_core::Media> {
    match &message.content {
        MessageContent::Media(media) => Some(media),
        _ => None,
    }
}

fn has_file(message: &Message) -> bool {
    media_of(message)
        .and_then(|m| m.local_path.as_deref())
        .is_some_and(Path::is_file)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Hash do arquivo pelo proto; sem ele, do arquivo baixado; sem nenhum, da chave.
fn item_id(message: &Message, info: &emberzap_wa::PickerInfo) -> String {
    if let Some(hash) = &info.file_sha256 {
        return hex(hash);
    }
    if let Some(path) = media_of(message).and_then(|m| m.local_path.as_deref())
        && let Ok(bytes) = std::fs::read(path)
    {
        return hex(&Sha256::digest(&bytes));
    }
    let key = &message.key;
    hex(&Sha256::digest(
        format!("{}|{}|{}", key.chat, key.id, key.from_me).as_bytes(),
    ))
}

/// Junta as repetidas: enviadas por você primeiro (pelo último uso), depois as recebidas, as
/// duas da mais recente para a mais antiga. A mensagem que representa o item é a mais
/// recente, trocada por uma com arquivo baixado se ela não tiver.
fn collect(messages: Vec<Message>) -> Vec<Entry> {
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut sent: Vec<Entry> = Vec::new();
    let mut received: Vec<Entry> = Vec::new();
    let (mine, theirs): (Vec<Message>, Vec<Message>) =
        messages.into_iter().partition(|m| m.key.from_me);
    for (from_me, list) in [(true, mine), (false, theirs)] {
        for message in list {
            let Some(media) = media_of(&message) else {
                continue;
            };
            let info = emberzap_wa::picker_info(media);
            let id = item_id(&message, &info);
            if let Some(&at) = index.get(&id) {
                let entry = if at < sent.len() {
                    &mut sent[at]
                } else {
                    &mut received[at - sent.len()]
                };
                if !has_file(&entry.message) && has_file(&message) {
                    entry.message = message;
                }
                continue;
            }
            let entry = Entry {
                id: id.clone(),
                last_used: from_me.then_some(message.timestamp),
                emojis: info.emojis,
                label: info.label,
                message,
            };
            if from_me {
                index.insert(id, sent.len());
                sent.push(entry);
            } else {
                index.insert(id, sent.len() + received.len());
                received.push(entry);
            }
        }
    }
    sent.extend(received);
    sent
}

/// Busca local pelos emojis (e pela descrição de acessibilidade, quando houver).
fn matches_search(entry: &Entry, search: &str) -> bool {
    let needle = search.trim().to_lowercase();
    needle.is_empty()
        || entry
            .emojis
            .iter()
            .any(|e| e.contains(needle.as_str()) || needle.contains(e.as_str()))
        || entry
            .label
            .as_deref()
            .is_some_and(|l| l.to_lowercase().contains(&needle))
}

// ───────────────────────────── Favoritas ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Favorites {
    /// Mais recente primeiro.
    favorites: Vec<Favorite>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Favorite {
    id: String,
    added_at: i64,
}

/// Teto da lista (o WhatsApp guarda bem menos).
const MAX_FAVORITES: usize = 500;

/// Serializa leitura+gravação do arquivo entre comandos simultâneos.
static FAVORITES_LOCK: Mutex<()> = Mutex::new(());

fn stickers_dir(state: &AppState) -> PathBuf {
    let root = if state.demo {
        state.data_dir.join("demo")
    } else {
        state.data_dir.clone()
    };
    root.join("stickers")
}

fn favorites_path(state: &AppState) -> PathBuf {
    stickers_dir(state).join("favorites.json")
}

fn load_favorites(path: &Path) -> Favorites {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            log::warn!("favorites.json inválido, começando vazio: {e}");
            Favorites::default()
        }),
        Err(_) => Favorites::default(),
    }
}

fn save_favorites(path: &Path, favorites: &Favorites) -> Res<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Não deu para criar a pasta: {e}"))?;
    }
    let json = serde_json::to_vec_pretty(favorites).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("Não deu para gravar as favoritas: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Não deu para gravar as favoritas: {e}"))
}

/// Aplica a mudança; `false` se já estava assim.
fn toggle(favorites: &mut Favorites, id: &str, favorite: bool, now: i64) -> bool {
    let present = favorites.favorites.iter().any(|f| f.id == id);
    match (present, favorite) {
        (false, true) => {
            favorites.favorites.insert(
                0,
                Favorite {
                    id: id.to_owned(),
                    added_at: now,
                },
            );
            favorites.favorites.truncate(MAX_FAVORITES);
            true
        }
        (true, false) => {
            favorites.favorites.retain(|f| f.id != id);
            true
        }
        _ => false,
    }
}

fn is_valid_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

// ───────────────────────────── Comandos ─────────────────────────────

fn entries(state: &AppState, kind: MediaKind) -> Res<Vec<Entry>> {
    let messages = state
        .store
        .list_media_by_kind(kind, SCAN_LIMIT)
        .map_err(|e| format!("{e:#}"))?;
    Ok(collect(messages))
}

#[tauri::command]
pub async fn list_picker_media(
    app: AppHandle,
    source: PickerSource,
    search: Option<String>,
) -> Res<Vec<PickerMediaItem>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let search = search.unwrap_or_default();
        let favorites = {
            let _guard = lock(&FAVORITES_LOCK);
            load_favorites(&favorites_path(&state))
        };
        let favorite_ids: Vec<&str> = favorites.favorites.iter().map(|f| f.id.as_str()).collect();
        let (kind, list) = match source {
            PickerSource::Pack { .. } => return Ok(Vec::new()),
            PickerSource::Named(NamedSource::RecentGifs) => {
                // GIFs não têm emojis: a busca não encontra nada.
                if !search.trim().is_empty() {
                    return Ok(Vec::new());
                }
                (PickerKind::Gif, entries(&state, MediaKind::Gif)?)
            }
            PickerSource::Named(NamedSource::RecentStickers) => {
                (PickerKind::Sticker, entries(&state, MediaKind::Sticker)?)
            }
            PickerSource::Named(NamedSource::FavoriteStickers) => {
                let mut list: Vec<Entry> = entries(&state, MediaKind::Sticker)?
                    .into_iter()
                    .filter(|e| favorite_ids.contains(&e.id.as_str()))
                    .collect();
                list.sort_by_key(|e| favorite_ids.iter().position(|id| *id == e.id));
                (PickerKind::Sticker, list)
            }
        };
        let list: Vec<Entry> = list
            .into_iter()
            .filter(|e| matches_search(e, &search))
            .take(LIST_LIMIT)
            .collect();
        let resolver = Resolver::new(&app, &state);
        let mut items = Vec::with_capacity(list.len());
        for entry in list {
            let from_me = entry.message.key.from_me;
            let key = entry.message.key.clone();
            let Some(media) = media_of(&entry.message).cloned() else {
                continue;
            };
            // Figurinhas são pequenas: as que faltam entram na fila de download (que não
            // repete as que já estão nela). A interface não conhece a mensagem de origem:
            // ao terminar, `on_media_downloaded` repete o aviso com o id do item.
            if kind == PickerKind::Sticker && !has_file(&entry.message) {
                let mut pending = lock(&PENDING_DOWNLOADS);
                let pending = pending.get_or_insert_with(HashMap::new);
                // Downloads que falharam nunca saem do mapa; o teto o mantém pequeno.
                if pending.len() > 2000 {
                    pending.clear();
                }
                pending.insert(key.clone(), entry.id.clone());
                let _ = state.send(Command::DownloadMedia { key });
            }
            items.push(PickerMediaItem {
                favorite: favorite_ids.contains(&entry.id.as_str()),
                id: entry.id,
                kind,
                media: resolver.media(media, from_me),
                last_used: entry.last_used,
                emojis: entry.emojis,
            });
        }
        Ok(items)
    })
    .await
}

/// Download pedido pelo painel: mensagem de origem → id do item.
static PENDING_DOWNLOADS: Mutex<Option<HashMap<MessageKey, String>>> = Mutex::new(None);

/// Chave do evento que a interface do painel espera: `chat` vazio e `id` = id do item.
fn picker_key(item_id: &str) -> dto::MessageKey {
    dto::MessageKey {
        chat: String::new(),
        id: item_id.to_owned(),
        from_me: false,
    }
}

/// Chamado por `events.rs` a cada `MediaDownloaded`: se a mensagem foi pedida pelo painel,
/// devolve o mesmo evento com a chave do item (o original continua sendo emitido).
pub fn on_media_downloaded(
    key: &MessageKey,
    local_path: &str,
    local_url: &str,
) -> Option<dto::BackendEvent> {
    let item_id = lock(&PENDING_DOWNLOADS).as_mut()?.remove(key)?;
    Some(dto::BackendEvent::MediaDownloaded {
        key: picker_key(&item_id),
        local_path: local_path.to_owned(),
        local_url: local_url.to_owned(),
    })
}

#[tauri::command]
pub async fn list_sticker_packs() -> Res<Vec<StickerPack>> {
    Ok(Vec::new())
}

/// Mensagem que representa o item `id` (figurinha ou GIF).
fn find_source(state: &AppState, id: &str) -> Res<MessageKey> {
    for kind in [MediaKind::Sticker, MediaKind::Gif] {
        if let Some(entry) = entries(state, kind)?.into_iter().find(|e| e.id == id) {
            return Ok(entry.message.key);
        }
    }
    Err("Essa figurinha não está mais no histórico deste computador.".into())
}

#[tauri::command]
pub async fn send_picker_media(
    app: AppHandle,
    chat: String,
    id: String,
    quoted: Option<dto::MessageKey>,
) -> Res<()> {
    let handle = app.clone();
    let source = blocking(move || find_source(&handle.state::<AppState>(), &id)).await?;
    let quoted = quoted.map(convert::core_key);
    ask(&app, |reply| {
        Command::Media(MediaCommand::SendExisting {
            chat,
            source,
            quoted,
            reply,
        })
    })
    .await
}

/// Arquivo do som da figurinha (baixado na primeira vez), para tocar no player de áudio.
#[tauri::command]
pub async fn sticker_audio(app: AppHandle, key: dto::MessageKey) -> Res<String> {
    fetch_sticker_audio(&app, convert::core_key(key)).await
}

/// Como [`sticker_audio`], para um item do painel de figurinhas (ouvir antes de enviar).
#[tauri::command]
pub async fn picker_sticker_audio(app: AppHandle, id: String) -> Res<String> {
    let handle = app.clone();
    let key = blocking(move || find_source(&handle.state::<AppState>(), &id)).await?;
    fetch_sticker_audio(&app, key).await
}

async fn fetch_sticker_audio(app: &AppHandle, key: MessageKey) -> Res<String> {
    let path = ask(app, |reply| {
        Command::Media(MediaCommand::FetchStickerAudio { key, reply })
    })
    .await?;
    Ok(path.to_string_lossy().into_owned())
}

/// Som para uma figurinha nova a partir de um arquivo de áudio ou de vídeo (o som original),
/// já no formato do WhatsApp e cortado em 10 s. Grava em `data_dir/tmp`.
#[tauri::command]
pub async fn prepare_sticker_sound(app: AppHandle, source_path: String) -> Res<dto::VoiceNote> {
    blocking(move || {
        let state = app.state::<AppState>();
        std::fs::create_dir_all(&state.tmp_dir).map_err(|e| e.to_string())?;
        let out = state
            .tmp_dir
            .join(format!("sticker-sound-{}.ogg", unix_millis()));
        let note = emberzap_media::sticker_sound(
            std::path::Path::new(&source_path),
            &out,
            emberzap_media::STICKER_SOUND_MAX,
        )
        .map_err(|e| format!("Não deu para usar esse som: {e:#}"))?;
        Ok(dto::VoiceNote {
            path: note.path.to_string_lossy().into_owned(),
            duration_secs: note.duration_secs,
            waveform: note.waveform.to_vec(),
        })
    })
    .await
}

/// Envia a figurinha `sticker_path` com o som `sound_path` (de `prepare_sticker_sound`).
#[tauri::command]
pub fn send_sound_sticker(
    app: AppHandle,
    chat: String,
    sticker_path: String,
    sound_path: String,
) -> Res<()> {
    app.state::<AppState>().send(Command::SendSoundSticker {
        chat,
        sticker: sticker_path.into(),
        sound: sound_path.into(),
    })
}

#[tauri::command]
pub async fn set_sticker_favorite(app: AppHandle, id: String, favorite: bool) -> Res<()> {
    set_favorite(app, id, favorite).await
}

/// Figurinha de uma mensagem da conversa, para o menu dela: o id no painel de figurinhas e se
/// já está nas favoritas. `None` quando a mensagem não é figurinha.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StickerFavoriteState {
    pub id: String,
    pub favorite: bool,
}

#[tauri::command]
pub async fn message_sticker_favorite(
    app: AppHandle,
    key: crate::dto::MessageKey,
) -> Res<Option<StickerFavoriteState>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let Some(message) = state
            .store
            .get_message(&crate::convert::core_key(key))
            .map_err(|e| format!("{e:#}"))?
        else {
            return Ok(None);
        };
        let Some(media) = media_of(&message).filter(|m| m.kind == MediaKind::Sticker) else {
            return Ok(None);
        };
        let id = item_id(&message, &emberzap_wa::picker_info(media));
        let favorite = {
            let _guard = lock(&FAVORITES_LOCK);
            load_favorites(&favorites_path(&state))
                .favorites
                .iter()
                .any(|f| f.id == id)
        };
        Ok(Some(StickerFavoriteState { id, favorite }))
    })
    .await
}

async fn set_favorite(app: AppHandle, id: String, favorite: bool) -> Res<()> {
    if !is_valid_id(&id) {
        return Err("Figurinha inválida.".into());
    }
    let handle = app.clone();
    let lookup = id.clone();
    let (changed, source) = blocking(move || {
        let state = handle.state::<AppState>();
        let path = favorites_path(&state);
        let changed = {
            let _guard = lock(&FAVORITES_LOCK);
            let mut favorites = load_favorites(&path);
            let changed = toggle(&mut favorites, &lookup, favorite, unix_secs());
            if changed {
                save_favorites(&path, &favorites)?;
            }
            changed
        };
        Ok((changed, find_source(&state, &lookup).ok()))
    })
    .await?;
    // Gravada aqui de qualquer jeito; o celular só fica sabendo se o envio der certo.
    if changed && let Some(source) = source {
        let result = ask(&app, |reply| {
            Command::Media(MediaCommand::SetStickerFavorite {
                source,
                favorite,
                reply,
            })
        })
        .await;
        if let Err(e) = result {
            log::warn!("favorita não sincronizada com o celular: {e}");
        }
    }
    Ok(())
}

/// Converte uma imagem em figurinha WebP 512×512 (centralizada, fundo transparente) em
/// `data_dir/tmp`; devolve o caminho para `send_media(.., "sticker", ..)`.
#[tauri::command]
pub async fn create_sticker(app: AppHandle, source_path: String) -> Res<String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let bytes =
            std::fs::read(&source_path).map_err(|e| format!("Não deu para ler a imagem: {e}"))?;
        let webp = sticker_webp(&bytes)?;
        std::fs::create_dir_all(&state.tmp_dir).map_err(|e| e.to_string())?;
        let path = state
            .tmp_dir
            .join(format!("sticker-{}.webp", unix_millis()));
        std::fs::write(&path, webp).map_err(|e| format!("Não deu para gravar a figurinha: {e}"))?;
        Ok(path.to_string_lossy().into_owned())
    })
    .await
}

/// Figurinha animada a partir de um vídeo (os primeiros 10 s; `video_sticker.rs`), em
/// `data_dir/tmp`. O som do vídeo vai à parte, por `prepare_sticker_sound`.
#[tauri::command]
pub async fn create_video_sticker(app: AppHandle, source_path: String) -> Res<String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let frames = crate::video_sticker::read_frames(std::path::Path::new(&source_path))?;
        let webp = crate::video_sticker::encode(&frames)?;
        std::fs::create_dir_all(&state.tmp_dir).map_err(|e| e.to_string())?;
        let path = state
            .tmp_dir
            .join(format!("sticker-{}.webp", unix_millis()));
        std::fs::write(&path, webp).map_err(|e| format!("Não deu para gravar a figurinha: {e}"))?;
        Ok(path.to_string_lossy().into_owned())
    })
    .await
}

/// Reduz para caber em 512×512 sem distorcer e centraliza num quadro transparente (o
/// WhatsApp exige figurinha quadrada de 512 px). WebP sem perdas, preservando o alfa.
fn sticker_webp(bytes: &[u8]) -> Res<Vec<u8>> {
    let image = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("Formato de imagem não reconhecido: {e}"))?
        .decode()
        .map_err(|e| format!("Imagem inválida: {e}"))?;
    let fitted = if image.width() > STICKER_SIDE || image.height() > STICKER_SIDE {
        image.resize(
            STICKER_SIDE,
            STICKER_SIDE,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        image.resize(
            STICKER_SIDE,
            STICKER_SIDE,
            image::imageops::FilterType::CatmullRom,
        )
    };
    let fitted = fitted.to_rgba8();
    let mut canvas = RgbaImage::new(STICKER_SIDE, STICKER_SIDE);
    let x = i64::from((STICKER_SIDE - fitted.width()) / 2);
    let y = i64::from((STICKER_SIDE - fitted.height()) / 2);
    image::imageops::overlay(&mut canvas, &fitted, x, y);
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(canvas)
        .write_with_encoder(image::codecs::webp::WebPEncoder::new_lossless(&mut out))
        .map_err(|e| format!("Não deu para gerar a figurinha: {e}"))?;
    Ok(out)
}

// ───────────────────────────── Utilitários ─────────────────────────────

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|err| format!("Tarefa interrompida: {err}"))?
}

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
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn unix_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

#[cfg(test)]
mod tests {
    use super::*;
    use emberzap_core::{Media, MessageStatus};

    fn sticker(id: &str, from_me: bool, ts: i64, opaque: Vec<u8>) -> Message {
        Message {
            key: MessageKey {
                chat: "c@g.us".into(),
                id: id.into(),
                from_me,
            },
            sender: "s@s.whatsapp.net".into(),
            sender_name: None,
            timestamp: ts,
            content: MessageContent::Media(Media {
                kind: MediaKind::Sticker,
                mime: "image/webp".into(),
                file_name: None,
                size: None,
                caption: None,
                duration_secs: None,
                width: None,
                height: None,
                thumbnail: None,
                local_path: None,
                opaque,
            }),
            status: MessageStatus::Delivered,
            quoted: None,
            reactions: Vec::new(),
            edited: false,
        }
    }

    #[test]
    fn sent_first_by_last_use_then_received_without_duplicates() {
        // Sem `opaque` válido o id vem da chave: cada mensagem é um item.
        let list = collect(vec![
            sticker("R2", false, 50, Vec::new()),
            sticker("S2", true, 40, Vec::new()),
            sticker("R1", false, 30, Vec::new()),
            sticker("S1", true, 10, Vec::new()),
        ]);
        let ids: Vec<_> = list.iter().map(|e| e.message.key.id.as_str()).collect();
        assert_eq!(ids, ["S2", "S1", "R2", "R1"]);
        assert_eq!(list[0].last_used, Some(40));
        assert_eq!(list[2].last_used, None);
        assert!(list.iter().all(|e| is_valid_id(&e.id)));
    }

    #[test]
    fn picker_download_is_echoed_with_the_item_id_once() {
        let key = sticker("ECO", false, 1, Vec::new()).key;
        lock(&PENDING_DOWNLOADS)
            .get_or_insert_with(HashMap::new)
            .insert(key.clone(), "f".repeat(64));
        let Some(dto::BackendEvent::MediaDownloaded {
            key: echoed,
            local_path,
            ..
        }) = on_media_downloaded(&key, "C:\\m\\ECO.webp", "http://asset.localhost/x")
        else {
            panic!("esperava o aviso do painel");
        };
        assert_eq!(echoed, picker_key(&"f".repeat(64)));
        assert!(echoed.chat.is_empty() && !echoed.from_me);
        assert_eq!(local_path, "C:\\m\\ECO.webp");
        assert!(on_media_downloaded(&key, "", "").is_none(), "só uma vez");
    }

    #[test]
    fn source_parses_like_types_ts() {
        let named: PickerSource = serde_json::from_str(r#""recentGifs""#).unwrap();
        assert_eq!(named, PickerSource::Named(NamedSource::RecentGifs));
        let pack: PickerSource = serde_json::from_str(r#"{ "pack": "abc" }"#).unwrap();
        assert_eq!(pack, PickerSource::Pack { pack: "abc".into() });
        assert!(serde_json::from_str::<PickerSource>(r#""outra""#).is_err());
    }

    #[test]
    fn favorites_toggle_and_roundtrip() {
        let id = "a".repeat(64);
        let mut favorites = Favorites::default();
        assert!(toggle(&mut favorites, &id, true, 5));
        assert!(!toggle(&mut favorites, &id, true, 6), "já era favorita");
        assert!(toggle(&mut favorites, &"b".repeat(64), true, 7));
        assert_eq!(
            favorites.favorites[0].id,
            "b".repeat(64),
            "mais recente primeiro"
        );
        let dir = std::env::temp_dir().join(format!("emberzap-fav-{}", std::process::id()));
        let path = dir.join("favorites.json");
        save_favorites(&path, &favorites).unwrap();
        assert_eq!(load_favorites(&path), favorites);
        assert!(toggle(&mut favorites, &id, false, 8));
        assert_eq!(favorites.favorites.len(), 1);
        std::fs::write(&path, b"{ quebrado").unwrap();
        assert_eq!(load_favorites(&path), Favorites::default());
        let _ = std::fs::remove_dir_all(dir);
        assert!(!is_valid_id("xyz"));
    }

    #[test]
    fn sticker_is_square_512_with_transparent_border() {
        let wide = RgbaImage::from_pixel(1000, 500, image::Rgba([255, 0, 0, 255]));
        let mut png = Vec::new();
        DynamicImage::ImageRgba8(wide)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let webp = sticker_webp(&png).unwrap();
        assert_eq!(
            image::guess_format(&webp).unwrap(),
            image::ImageFormat::WebP
        );
        let decoded = image::load_from_memory(&webp).unwrap().to_rgba8();
        assert_eq!(decoded.dimensions(), (512, 512));
        assert_eq!(decoded.get_pixel(0, 0)[3], 0, "faixa de cima transparente");
        assert_eq!(decoded.get_pixel(256, 256)[3], 255);
        assert!(sticker_webp(b"nada").is_err());
    }
}
