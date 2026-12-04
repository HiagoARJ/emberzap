//! Texturas de mídia decodificadas fora da thread da interface, escolha do
//! tipo de anexo pela extensão e abertura de arquivos no app do sistema.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use emberzap_core::MediaKind;

pub enum Source {
    Bytes(Arc<Vec<u8>>),
    File(PathBuf),
}

pub enum Texture {
    Loading,
    Ready(TextureHandle),
    Failed,
}

struct Job {
    key: String,
    source: Source,
    max_side: u32,
    ctx: Context,
}

struct Done {
    key: String,
    image: Result<ColorImage, String>,
}

struct Entry {
    texture: Texture,
    last_used: u64,
}

/// Cache de texturas por chave. As decodificações vão para duas threads de
/// trabalho; o resultado vira textura no próximo `poll`.
pub struct TextureCache {
    entries: HashMap<String, Entry>,
    jobs: Option<Sender<Job>>,
    done_tx: Sender<Done>,
    done_rx: Receiver<Done>,
    frame: u64,
}

const MAX_ENTRIES: usize = 240;
const WORKERS: usize = 2;

impl Default for TextureCache {
    fn default() -> Self {
        Self::new()
    }
}

impl TextureCache {
    pub fn new() -> Self {
        let (done_tx, done_rx) = mpsc::channel();
        Self {
            entries: HashMap::new(),
            jobs: None,
            done_tx,
            done_rx,
            frame: 0,
        }
    }

    /// Recolhe o que as threads terminaram e libera texturas esquecidas.
    pub fn poll(&mut self, ctx: &Context) {
        self.frame += 1;
        while let Ok(done) = self.done_rx.try_recv() {
            let texture = match done.image {
                Ok(image) => Texture::Ready(ctx.load_texture(
                    format!("emberzap-media:{}", done.key),
                    image,
                    TextureOptions::LINEAR,
                )),
                Err(err) => {
                    log::debug!("falha ao decodificar {}: {err}", done.key);
                    Texture::Failed
                }
            };
            if let Some(entry) = self.entries.get_mut(&done.key) {
                entry.texture = texture;
            }
        }
        if self.entries.len() > MAX_ENTRIES {
            let mut by_age: Vec<(u64, String)> = self
                .entries
                .iter()
                .filter(|(_, entry)| !matches!(entry.texture, Texture::Loading))
                .map(|(key, entry)| (entry.last_used, key.clone()))
                .collect();
            by_age.sort();
            let excess = self.entries.len() - MAX_ENTRIES * 3 / 4;
            for (_, key) in by_age.into_iter().take(excess) {
                self.entries.remove(&key);
            }
        }
    }

    /// Textura da chave, pedindo a decodificação na primeira vez.
    pub fn get(
        &mut self,
        ctx: &Context,
        key: &str,
        max_side: u32,
        source: impl FnOnce() -> Option<Source>,
    ) -> &Texture {
        let frame = self.frame;
        if !self.entries.contains_key(key) {
            let texture = match source() {
                Some(source) => {
                    self.submit(Job {
                        key: key.to_owned(),
                        source,
                        max_side,
                        ctx: ctx.clone(),
                    });
                    Texture::Loading
                }
                None => Texture::Failed,
            };
            self.entries.insert(
                key.to_owned(),
                Entry {
                    texture,
                    last_used: frame,
                },
            );
        }
        match self.entries.get_mut(key) {
            Some(entry) => {
                entry.last_used = frame;
                &entry.texture
            }
            None => &Texture::Failed,
        }
    }

    pub fn forget(&mut self, key: &str) {
        self.entries.remove(key);
    }

    fn submit(&mut self, job: Job) {
        if self.jobs.is_none() {
            self.jobs = Some(spawn_workers(self.done_tx.clone()));
        }
        let failed = match &self.jobs {
            Some(jobs) => jobs.send(job).err().map(|err| err.0),
            None => Some(job),
        };
        if let Some(job) = failed {
            let _ = self.done_tx.send(Done {
                key: job.key,
                image: Err("threads de decodificação encerradas".to_owned()),
            });
        }
    }
}

fn spawn_workers(done: Sender<Done>) -> Sender<Job> {
    let (tx, rx) = mpsc::channel::<Job>();
    let rx = Arc::new(Mutex::new(rx));
    for n in 0..WORKERS {
        let rx = Arc::clone(&rx);
        let done = done.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("emberzap-media-{n}"))
            .spawn(move || {
                loop {
                    let job = match rx.lock() {
                        Ok(rx) => rx.recv(),
                        Err(_) => break,
                    };
                    let Ok(job) = job else { break };
                    let image = decode(&job.source, job.max_side);
                    if done
                        .send(Done {
                            key: job.key,
                            image,
                        })
                        .is_err()
                    {
                        break;
                    }
                    job.ctx.request_repaint();
                }
            });
        if let Err(err) = spawned {
            log::warn!("não foi possível criar thread de mídia: {err}");
        }
    }
    tx
}

fn decode(source: &Source, max_side: u32) -> Result<ColorImage, String> {
    let image = match source {
        Source::Bytes(bytes) => image::load_from_memory(bytes).map_err(|e| e.to_string())?,
        Source::File(path) => image::ImageReader::open(path)
            .map_err(|e| e.to_string())?
            .with_guessed_format()
            .map_err(|e| e.to_string())?
            .decode()
            .map_err(|e| e.to_string())?,
    };
    let image = if image.width() > max_side || image.height() > max_side {
        image.resize(max_side, max_side, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

/// Tipo de mídia para enviar um arquivo, pela extensão.
pub fn kind_for_path(path: &Path) -> MediaKind {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" => MediaKind::Image,
        "mp4" | "mov" | "m4v" | "3gp" | "mkv" | "webm" | "avi" => MediaKind::Video,
        "mp3" | "m4a" | "aac" | "wav" | "flac" | "ogg" | "oga" | "opus" | "amr" | "wma" => {
            MediaKind::Audio
        }
        _ => MediaKind::Document,
    }
}

/// Decodificável pelo `image` com as features habilitadas.
pub fn can_preview(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp")
}

/// Abre no aplicativo padrão sem travar a interface.
pub fn open_external(path: PathBuf) {
    let spawned = std::thread::Builder::new()
        .name("emberzap-open".into())
        .spawn(move || {
            if let Err(err) = open::that_detached(&path) {
                log::warn!("não foi possível abrir {}: {err}", path.display());
            }
        });
    if let Err(err) = spawned {
        log::warn!("não foi possível abrir arquivo: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_by_extension() {
        assert_eq!(kind_for_path(Path::new("a/foto.JPG")), MediaKind::Image);
        assert_eq!(kind_for_path(Path::new("clip.mp4")), MediaKind::Video);
        assert_eq!(kind_for_path(Path::new("voz.opus")), MediaKind::Audio);
        assert_eq!(kind_for_path(Path::new("nota.pdf")), MediaKind::Document);
        assert_eq!(
            kind_for_path(Path::new("sem_extensao")),
            MediaKind::Document
        );
    }
}
