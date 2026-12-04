//! Mídia em disco, organizada por pastas dentro de `media\` (cada conta tem a própria pasta
//! de dados, então cada perfil tem as suas pastas):
//!
//! - `stickers\<sha256>.<ext>`: figurinhas, um arquivo por figurinha, por mais que ela se
//!   repita; `stickers\som\<id>.ogg` é o som das figurinhas com som.
//! - `chats\<contato>\` e `groups\<grupo>\`: conversas e grupos.
//! - `community\<nome>\`: canais e grupos de comunidade. O arquivo é esquecido
//!   [`AutoDownloadPolicy::community_ttl_minutes`] depois de baixado; a mensagem volta a
//!   mostrar a miniatura e baixa de novo se for aberta.
//! - `status\<pessoa>\`: status, apagados junto com ele (24 h); `status\salvos\<pessoa>\`
//!   guarda os que o usuário salvou.
//! - `links\`: imagem grande das prévias de link.
//!
//! A mesma foto ou vídeo em outra conversa vira um hard link para o arquivo já baixado (pelo
//! SHA-256 do proto), sem ocupar espaço de novo. Um arquivo só sai do disco quando nada no
//! banco aponta mais para ele ([`sweep`]), então apagar uma mensagem nunca quebra outra.
//!
//! [`AutoDownloadPolicy::community_ttl_minutes`]: crate::AutoDownloadPolicy::community_ttl_minutes

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use emberzap_core::{
    ChatKind, ChatStore, Event, EventSink, MediaKind, STATUS_TTL_SECS, StatusItem, jid_user,
};
use sha2::{Digest, Sha256};

use crate::ctx::Ctx;
use crate::outbound::{blocking, with_store};

/// Grava-se na primeira organização; sem ele, a pasta ainda está no formato antigo (tudo
/// solto em `media\`).
const LAYOUT_MARKER: &str = ".organizado-v1";
const SWEEP_EVERY: Duration = Duration::from_secs(15 * 60);
/// Arquivo recém-gravado que o banco ainda não registrou (download terminando) não é órfão.
const FRESH: Duration = Duration::from_secs(10 * 60);
/// Download parcial (`.part`) parado há tanto tempo não vai mais terminar.
const STALE_PART: Duration = Duration::from_secs(6 * 60 * 60);

const STICKERS: &str = "stickers";
const STICKER_SOUNDS: &str = "som";
const CHATS: &str = "chats";
const GROUPS: &str = "groups";
const COMMUNITY: &str = "community";
const STATUS: &str = "status";
const SAVED_STATUS: &str = "salvos";
const LINKS: &str = "links";

// ---------------------------------------------------------------------------
// Onde cada arquivo fica

/// Nome de pasta seguro no Windows a partir do nome da conversa (ou do número, sem nome).
pub(crate) fn folder_name(name: Option<&str>, jid: &str) -> String {
    let cleaned: String = name
        .unwrap_or_default()
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned: String = cleaned.chars().take(60).collect();
    // O Windows não aceita nome terminado em ponto ou espaço.
    let cleaned = cleaned.trim_end_matches(['.', ' ']).trim_start().to_owned();
    let cleaned = if cleaned.is_empty() {
        crate::media::sanitize_file_stem(jid_user(jid))
    } else {
        cleaned
    };
    let stem = cleaned
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        format!("{cleaned}_")
    } else {
        cleaned
    }
}

/// Canais e grupos de comunidade: a mídia é passageira.
pub(crate) fn is_community(store: &dyn ChatStore, chat: &str) -> bool {
    match ChatKind::from_jid(chat) {
        ChatKind::Newsletter => true,
        ChatKind::Group => store
            .community_chats()
            .is_ok_and(|chats| chats.iter().any(|c| c == chat)),
        ChatKind::Direct | ChatKind::Broadcast => false,
    }
}

/// Nome que a pessoa vê: o da agenda, o de perfil ou o da conversa.
fn display_name(store: &dyn ChatStore, jid: &str) -> Option<String> {
    let contact = store.get_contact(jid).ok().flatten();
    let chat = store.get_chat(jid).ok().flatten();
    contact
        .as_ref()
        .and_then(|c| c.name.clone())
        .or_else(|| chat.and_then(|c| c.name))
        .or_else(|| contact.and_then(|c| c.push_name))
        .filter(|name| !name.trim().is_empty())
}

/// Pasta da mídia de uma conversa (fora as figurinhas, que ficam juntas).
pub(crate) fn chat_dir(store: &dyn ChatStore, media_dir: &Path, chat: &str) -> PathBuf {
    let section = if is_community(store, chat) {
        COMMUNITY
    } else if ChatKind::from_jid(chat) == ChatKind::Group {
        GROUPS
    } else {
        CHATS
    };
    let name = folder_name(display_name(store, chat).as_deref(), chat);
    media_dir.join(section).join(name)
}

/// O arquivo de uma figurinha é o mesmo para todas as mensagens que a usam.
pub(crate) fn sticker_path(media_dir: &Path, sha256: &[u8], ext: &str) -> PathBuf {
    media_dir
        .join(STICKERS)
        .join(format!("{}.{ext}", hex(sha256)))
}

pub(crate) fn sticker_sound_path(media_dir: &Path, message_id: &str) -> PathBuf {
    media_dir
        .join(STICKERS)
        .join(STICKER_SOUNDS)
        .join(format!("{}.ogg", crate::outbound::safe_file_id(message_id)))
}

pub(crate) fn status_dir(store: &dyn ChatStore, media_dir: &Path, sender: &str) -> PathBuf {
    media_dir
        .join(STATUS)
        .join(folder_name(display_name(store, sender).as_deref(), sender))
}

pub(crate) fn saved_status_dir(store: &dyn ChatStore, media_dir: &Path, sender: &str) -> PathBuf {
    media_dir
        .join(STATUS)
        .join(SAVED_STATUS)
        .join(folder_name(display_name(store, sender).as_deref(), sender))
}

pub(crate) fn links_dir(media_dir: &Path) -> PathBuf {
    media_dir.join(LINKS)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

/// A extensão do nome que `media::media_file_name` daria (`webp` numa figurinha).
pub(crate) fn extension(file_name: &str) -> &str {
    Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin")
}

/// Onde baixar a mídia de uma mensagem, e se o arquivo já está lá (`true`, sem baixar): a
/// mesma figurinha, ou a mesma foto/vídeo baixada em outra conversa (vira um hard link).
pub(crate) fn place(
    store: &dyn ChatStore,
    media_dir: &Path,
    chat: &str,
    kind: MediaKind,
    file_name: &str,
    sha256: Option<&[u8]>,
) -> Result<(PathBuf, bool)> {
    if kind == MediaKind::Sticker
        && let Some(sha) = sha256
    {
        let path = sticker_path(media_dir, sha, extension(file_name));
        let exists = path.is_file();
        return Ok((path, exists));
    }
    let path = chat_dir(store, media_dir, chat).join(file_name);
    if let Some(sha) = sha256
        && let Some(existing) = store.media_by_sha256(&hex(sha))?
        && existing != path
        && existing.is_file()
    {
        link_or_copy(&existing, &path)?;
        return Ok((path, true));
    }
    Ok((path, false))
}

/// Hard link para `existing` em `target` (sem gastar espaço); se o disco não deixar, copia.
pub(crate) fn link_or_copy(existing: &Path, target: &Path) -> Result<()> {
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("não foi possível criar {}", dir.display()))?;
    }
    if target.exists() {
        return Ok(());
    }
    if std::fs::hard_link(existing, target).is_ok() {
        return Ok(());
    }
    std::fs::copy(existing, target)
        .map(|_| ())
        .with_context(|| format!("não foi possível copiar para {}", target.display()))
}

/// Move o arquivo, criando a pasta; entre volumes diferentes, copia e apaga.
fn move_file(from: &Path, to: &Path) -> Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("não foi possível criar {}", dir.display()))?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to)
        .with_context(|| format!("não foi possível mover para {}", to.display()))?;
    let _ = std::fs::remove_file(from);
    Ok(())
}

fn file_sha256(path: &Path) -> Result<Vec<u8>> {
    let mut file =
        std::fs::File::open(path).with_context(|| format!("não abriu {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_vec())
}

/// Comparação de caminhos como o Windows faz (sem diferenciar maiúsculas).
fn path_key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

/// SHA-256 (hex) das figurinhas favoritas (`<pasta de dados>\stickers\favorites.json`, mantido
/// pelo app): nunca saem do disco.
fn favorite_stickers(media_dir: &Path) -> HashSet<String> {
    let Some(file) = media_dir
        .parent()
        .map(|d| d.join("stickers").join("favorites.json"))
    else {
        return HashSet::new();
    };
    let Ok(bytes) = std::fs::read(file) else {
        return HashSet::new();
    };
    // `{ "favorites": [{ "id": "<sha256>", "addedAt": … }] }`
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return HashSet::new();
    };
    json["favorites"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["id"].as_str())
        .map(str::to_lowercase)
        .collect()
}

fn sticker_sha(path: &Path) -> Option<String> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_lowercase)
}

// ---------------------------------------------------------------------------
// Limpeza

#[derive(Debug, Default, PartialEq)]
pub(crate) struct SweepReport {
    /// Conversas com mídia esquecida pelo prazo de comunidade.
    pub expired_chats: Vec<String>,
    pub statuses_removed: usize,
    pub files_removed: usize,
    pub bytes_removed: u64,
}

/// Uma volta de limpeza: mídia de comunidade vencida, status expirados não salvos e
/// arquivos que nada no banco usa mais.
pub(crate) fn sweep(
    store: &dyn ChatStore,
    media_dir: &Path,
    community_ttl: Option<Duration>,
    now: SystemTime,
) -> Result<SweepReport> {
    let mut report = SweepReport::default();
    let favorites = favorite_stickers(media_dir);

    if let Some(ttl) = community_ttl {
        let mut chats: Vec<String> = store
            .list_chats()?
            .into_iter()
            .filter(|c| c.kind == ChatKind::Newsletter)
            .map(|c| c.jid)
            .collect();
        chats.extend(store.community_chats()?);
        for chat in chats {
            let mut expired = false;
            for (key, kind, path) in store.downloaded_media(Some(&chat))? {
                // As próprias figurinhas e as favoritas ficam.
                if kind == MediaKind::Sticker
                    && (key.from_me || sticker_sha(&path).is_some_and(|s| favorites.contains(&s)))
                {
                    continue;
                }
                let downloaded = std::fs::metadata(&path).and_then(|m| m.modified());
                let old = match downloaded {
                    Ok(at) => now.duration_since(at).is_ok_and(|age| age >= ttl),
                    // O arquivo já sumiu: esquece também.
                    Err(_) => true,
                };
                if old {
                    store.clear_media_path(&key)?;
                    expired = true;
                }
            }
            if expired {
                report.expired_chats.push(chat);
            }
        }
    }

    let now_secs = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    report.statuses_removed = store.purge_statuses(now_secs - STATUS_TTL_SECS)?.len();

    let used = UsedFiles::new(&store.media_paths()?);
    remove_orphans(media_dir, media_dir, &used, &favorites, now, &mut report);
    Ok(report)
}

/// O que o banco usa. Além do caminho inteiro, o nome do arquivo: se o banco apontar para
/// outra pasta (pasta de dados movida, migração pela metade), um arquivo com o mesmo nome
/// não é tratado como sobra.
struct UsedFiles {
    paths: HashSet<String>,
    names: HashSet<String>,
}

impl UsedFiles {
    fn new(paths: &[PathBuf]) -> Self {
        Self {
            paths: paths.iter().map(|p| path_key(p)).collect(),
            names: paths
                .iter()
                .filter_map(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_lowercase())
                .collect(),
        }
    }

    fn contains(&self, path: &Path) -> bool {
        self.paths.contains(&path_key(path))
            || path
                .file_name()
                .is_some_and(|n| self.names.contains(&n.to_string_lossy().to_lowercase()))
    }
}

fn remove_orphans(
    root: &Path,
    dir: &Path,
    used: &UsedFiles,
    favorites: &HashSet<String>,
    now: SystemTime,
    report: &mut SweepReport,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            remove_orphans(root, &path, used, favorites, now, report);
            // Pasta de conversa que ficou vazia sai; as de primeiro nível ficam.
            if path.parent() != Some(root) {
                let _ = std::fs::remove_dir(&path);
            }
            continue;
        }
        if path.parent() == Some(root) && path.file_name() == Some(LAYOUT_MARKER.as_ref()) {
            continue;
        }
        let age = meta
            .modified()
            .ok()
            .and_then(|at| now.duration_since(at).ok())
            .unwrap_or_default();
        let partial = path.extension().is_some_and(|e| e == "part");
        if age < if partial { STALE_PART } else { FRESH } {
            continue;
        }
        if used.contains(&path) {
            continue;
        }
        let in_stickers = path
            .strip_prefix(root)
            .is_ok_and(|rel| rel.starts_with(STICKERS));
        if in_stickers {
            // O som de uma figurinha não fica no banco: vale enquanto a figurinha existir.
            if path.parent().is_some_and(|p| p.ends_with(STICKER_SOUNDS)) {
                continue;
            }
            if sticker_sha(&path).is_some_and(|s| favorites.contains(&s)) {
                continue;
            }
        }
        if std::fs::remove_file(&path).is_ok() {
            report.files_removed += 1;
            report.bytes_removed += meta.len();
        }
    }
}

static SWEEP_SESSION: Mutex<Option<Weak<AtomicBool>>> = Mutex::new(None);

/// Chamado a cada `Connected`: na primeira vez da sessão, sobe a limpeza periódica.
pub(crate) fn on_connected(ctx: &Ctx) {
    if !crate::status::first_for_session(&SWEEP_SESSION, &ctx.alive) {
        return;
    }
    let ctx = ctx.clone();
    tokio::spawn(async move {
        while ctx.is_alive() {
            let ttl = ctx.downloads.policy.get().community_ttl();
            let media_dir = ctx.media_dir.clone();
            let now = SystemTime::now();
            match with_store(&ctx, move |store| sweep(store, &media_dir, ttl, now)).await {
                Ok(report) => announce(&ctx.sink, &report),
                Err(e) => log::warn!("limpeza da mídia falhou: {e:#}"),
            }
            tokio::time::sleep(SWEEP_EVERY).await;
        }
    });
}

fn announce(sink: &EventSink, report: &SweepReport) {
    if report.files_removed > 0 || report.statuses_removed > 0 || !report.expired_chats.is_empty() {
        log::info!(
            "limpeza da mídia: {} arquivo(s), {:.1} MB; {} status expirado(s); prazo de comunidade em {} conversa(s)",
            report.files_removed,
            report.bytes_removed as f64 / 1_048_576.0,
            report.statuses_removed,
            report.expired_chats.len()
        );
    }
    for chat in &report.expired_chats {
        sink(Event::MessagesChanged { chat: chat.clone() });
    }
    if report.statuses_removed > 0 {
        sink(Event::StatusChanged);
    }
}

// ---------------------------------------------------------------------------
// Organização da pasta antiga (tudo solto em `media\`)

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Reorganized {
    pub moved: usize,
    pub deduplicated: usize,
}

/// Uma vez por pasta de dados: espalha os arquivos soltos de `media\` nas pastas novas, junta
/// os repetidos e grava o hash de cada um. Roda antes de a sessão começar, sem downloads em
/// andamento.
pub(crate) fn reorganize(store: &dyn ChatStore, media_dir: &Path) -> Result<Option<Reorganized>> {
    if media_dir.join(LAYOUT_MARKER).exists() {
        return Ok(None);
    }
    organize(store, media_dir).map(Some)
}

/// O trabalho de [`reorganize`], sem olhar a marca: só mexe no que ainda está solto em
/// `media\`, então repetir não estraga nada.
fn organize(store: &dyn ChatStore, media_dir: &Path) -> Result<Reorganized> {
    let marker = media_dir.join(LAYOUT_MARKER);
    std::fs::create_dir_all(media_dir)?;
    let mut done = Reorganized::default();
    let loose = |path: &Path| path.parent() == Some(media_dir) && path.is_file();

    // Mensagens.
    let mut placed: HashMap<Vec<u8>, PathBuf> = HashMap::new();
    let mut targets: HashMap<String, PathBuf> = HashMap::new();
    for (key, kind, path) in store.downloaded_media(None)? {
        let source_key = path_key(&path);
        if let Some(target) = targets.get(&source_key) {
            // Outra mensagem já levou este arquivo: só registra o hash.
            if let Ok(sha) = file_sha256(target) {
                store.set_media_sha256(&key, &hex(&sha))?;
            }
            continue;
        }
        if !loose(&path) {
            continue;
        }
        let sha = match file_sha256(&path) {
            Ok(sha) => sha,
            Err(e) => {
                log::debug!("{e:#}");
                continue;
            }
        };
        let name = path.file_name().unwrap_or_default();
        let target = if kind == MediaKind::Sticker {
            sticker_path(media_dir, &sha, extension(&name.to_string_lossy()))
        } else {
            chat_dir(store, media_dir, &key.chat).join(name)
        };
        if target.exists() {
            // A mesma figurinha (ou o arquivo já foi organizado antes): fica uma cópia só.
            std::fs::remove_file(&path)?;
            done.deduplicated += 1;
        } else if let Some(existing) = placed.get(&sha).filter(|p| p.exists()) {
            link_or_copy(existing, &target)?;
            std::fs::remove_file(&path)?;
            done.deduplicated += 1;
        } else {
            move_file(&path, &target)?;
            done.moved += 1;
        }
        placed.entry(sha.clone()).or_insert_with(|| target.clone());
        store.move_media_path(&path, &target)?;
        store.set_media_sha256(&key, &hex(&sha))?;
        targets.insert(source_key, target);
    }

    // Status.
    for item in store.list_statuses(0)? {
        let Some(path) = item.media().and_then(|m| m.local_path.clone()) else {
            continue;
        };
        if !loose(&path) {
            continue;
        }
        let target =
            status_dir(store, media_dir, &item.sender).join(path.file_name().unwrap_or_default());
        move_file(&path, &target)?;
        store.move_media_path(&path, &target)?;
        done.moved += 1;
    }

    // Prévias de link e o som das figurinhas.
    let used: HashSet<String> = store.media_paths()?.iter().map(|p| path_key(p)).collect();
    for entry in std::fs::read_dir(media_dir)?.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if name.starts_with("link-") && used.contains(&path_key(&path)) {
            let target = links_dir(media_dir).join(&name);
            move_file(&path, &target)?;
            store.move_media_path(&path, &target)?;
            done.moved += 1;
        } else if let Some(id) = name
            .strip_prefix("stkaudio-")
            .and_then(|n| n.strip_suffix(".ogg"))
        {
            let target = media_dir
                .join(STICKERS)
                .join(STICKER_SOUNDS)
                .join(format!("{id}.ogg"));
            move_file(&path, &target)?;
            done.moved += 1;
        }
    }

    std::fs::write(&marker, b"")?;
    Ok(done)
}

/// Resultado de "Organizar e limpar agora".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TidyReport {
    pub moved: usize,
    pub deduplicated: usize,
    pub files_removed: usize,
    pub bytes_removed: u64,
    pub statuses_removed: usize,
}

/// "Organizar e limpar agora" (configurações do app): organiza o que estiver solto em
/// `media\` (pasta de uma versão antiga, ou de outro perfil) e faz uma volta de limpeza.
/// Pode rodar com a sessão aberta: downloads novos já vão para as pastas certas e arquivos
/// recém-gravados não contam como sobra.
pub fn tidy_media(
    store: &dyn ChatStore,
    media_dir: &Path,
    community_ttl: Option<Duration>,
) -> Result<TidyReport> {
    let organized = organize(store, media_dir)?;
    let swept = sweep(store, media_dir, community_ttl, SystemTime::now())?;
    Ok(TidyReport {
        moved: organized.moved,
        deduplicated: organized.deduplicated,
        files_removed: swept.files_removed,
        bytes_removed: swept.bytes_removed,
        statuses_removed: swept.statuses_removed,
    })
}

/// Espaço ocupado por uma das pastas de `media\`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaUsage {
    /// `stickers`, `chats`, `groups`, `community`, `status`, `status-saved`, `links` ou
    /// `other` (arquivos soltos, de antes da organização).
    pub folder: &'static str,
    pub files: usize,
    pub bytes: u64,
}

/// Uso por pasta. Um hard link conta o tamanho de novo, então o total pode passar um pouco
/// do espaço de fato ocupado.
pub fn media_usage(media_dir: &Path) -> Vec<MediaUsage> {
    let folders: [(&'static str, PathBuf); 7] = [
        ("stickers", media_dir.join(STICKERS)),
        ("chats", media_dir.join(CHATS)),
        ("groups", media_dir.join(GROUPS)),
        ("community", media_dir.join(COMMUNITY)),
        ("status", media_dir.join(STATUS)),
        ("status-saved", media_dir.join(STATUS).join(SAVED_STATUS)),
        ("links", links_dir(media_dir)),
    ];
    let mut out: Vec<MediaUsage> = folders
        .iter()
        .map(|(folder, dir)| {
            let mut usage = MediaUsage {
                folder,
                ..MediaUsage::default()
            };
            // Os salvos ficam dentro de `status\`, mas contam à parte.
            let skip = (*folder == "status").then(|| media_dir.join(STATUS).join(SAVED_STATUS));
            add_usage(dir, skip.as_deref(), &mut usage);
            usage
        })
        .collect();
    let mut other = MediaUsage {
        folder: "other",
        ..MediaUsage::default()
    };
    if let Ok(entries) = std::fs::read_dir(media_dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata()
                && meta.is_file()
                && entry.file_name() != LAYOUT_MARKER
            {
                other.files += 1;
                other.bytes += meta.len();
            }
        }
    }
    out.push(other);
    out
}

fn add_usage(dir: &Path, skip: Option<&Path>, usage: &mut MediaUsage) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            if skip != Some(path.as_path()) {
                add_usage(&path, skip, usage);
            }
        } else {
            usage.files += 1;
            usage.bytes += meta.len();
        }
    }
}

/// Antes da sessão: organiza a pasta antiga, se ainda não foi, e faz a primeira limpeza.
pub(crate) async fn prepare(
    store: &Arc<dyn ChatStore>,
    media_dir: &Path,
    community_ttl: Option<Duration>,
    sink: &EventSink,
) {
    let (store, media_dir) = (store.clone(), media_dir.to_owned());
    let result = blocking(move || {
        let reorganized = reorganize(&*store, &media_dir)?;
        let report = sweep(&*store, &media_dir, community_ttl, SystemTime::now())?;
        Ok((reorganized, report))
    })
    .await;
    match result {
        Ok((reorganized, report)) => {
            if let Some(done) = reorganized {
                log::info!(
                    "mídia organizada em pastas: {} arquivo(s) movidos, {} repetido(s) juntados",
                    done.moved,
                    done.deduplicated
                );
                sink(Event::ChatsChanged);
                sink(Event::StatusChanged);
            }
            announce(sink, &report);
        }
        Err(e) => log::warn!("organização da mídia falhou: {e:#}"),
    }
}

/// Apaga o arquivo de uma mensagem ou status que saiu do banco, se nada mais o usa (a mesma
/// figurinha ou foto em outra conversa aponta para o mesmo arquivo).
pub(crate) async fn release(ctx: &Ctx, path: PathBuf) {
    if !path.starts_with(&ctx.media_dir) {
        return;
    }
    let target = path_key(&path);
    let in_use = with_store(ctx, move |store| {
        Ok(store.media_paths()?.iter().any(|p| path_key(p) == target))
    })
    .await
    .unwrap_or(true);
    if in_use {
        return;
    }
    let result = blocking(move || Ok(std::fs::remove_file(path))).await;
    if let Ok(Err(e)) = result
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::debug!("mídia não apagada: {e}");
    }
}

/// Status salvo: vai para `status\salvos\<pessoa>\` e fica depois das 24 h.
pub(crate) fn save_status(
    store: &dyn ChatStore,
    media_dir: &Path,
    item: &StatusItem,
    saved: bool,
) -> Result<()> {
    if saved && let Some(path) = item.media().and_then(|m| m.local_path.clone()) {
        let target = saved_status_dir(store, media_dir, &item.sender)
            .join(path.file_name().unwrap_or_default());
        if path != target {
            if path.starts_with(media_dir) {
                move_file(&path, &target)?;
            } else {
                // Status próprio: o arquivo é o original do usuário, que fica onde está.
                link_or_copy(&path, &target)?;
            }
            store.set_status_media_path(&item.key, &target)?;
        }
    }
    store.set_status_saved(&item.key, saved)?;
    Ok(())
}

#[cfg(test)]
mod tests;
