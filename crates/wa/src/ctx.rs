//! Estado compartilhado entre o tratamento de entrada e o de saída.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use emberzap_core::{ChatStore, Contact, Event, EventSink};
use whatsapp_rust::Client;

use crate::jids::LidMap;

#[derive(Clone)]
pub(crate) struct Ctx {
    pub client: Arc<Client>,
    pub store: Arc<dyn ChatStore>,
    pub sink: EventSink,
    /// Onde ficam os arquivos de mídia baixados ou enviados.
    pub media_dir: PathBuf,
    pub avatar_dir: PathBuf,
    /// Desligado quando a sessão termina. Trabalho em `spawn_blocking` não é
    /// cancelado pelo `abort` da task que o esperava; ele consulta isto para
    /// não gravar depois do fim (ex.: histórico chegando por cima da limpeza
    /// do logout).
    pub alive: Arc<AtomicBool>,
    /// LIDs cuja conversa já foi conferida para junção nesta sessão.
    pub merged_lids: Arc<Mutex<HashSet<String>>>,
    /// Importações de histórico em andamento (ver [`ImportGuard`]).
    pub imports: Arc<AtomicUsize>,
    /// Fila de downloads de mídia e regras do download automático.
    pub downloads: Arc<crate::autodownload::Downloads>,
    /// Ligação em andamento (ver `calls.rs`).
    pub calls: Arc<crate::calls::Calls>,
}

/// Conta uma importação em andamento enquanto vive; criado dentro do
/// `spawn_blocking`, para valer até o trabalho bloqueante acabar de fato.
pub(crate) struct ImportGuard(Arc<AtomicUsize>);

impl ImportGuard {
    pub fn new(counter: &Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self(counter.clone())
    }
}

impl Drop for ImportGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Ctx {
    pub fn emit(&self, event: Event) {
        (self.sink)(event);
    }

    pub fn error(&self, context: &str, error: impl std::fmt::Display) {
        log::warn!("{context}: {error}");
        self.emit(Event::Error {
            context: context.to_owned(),
            message: error.to_string(),
        });
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Junta conversas `…@lid` gravadas antes de o número ser conhecido na
    /// conversa do telefone. Síncrono (SQLite); cada LID é conferido uma vez
    /// por sessão. Retorna as conversas de destino que mudaram.
    pub fn merge_lid_chats(&self, lids: &LidMap) -> Vec<String> {
        let fresh: Vec<(String, String)> = {
            let mut checked = self
                .merged_lids
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            lids.chat_pairs()
                .filter(|(lid, _)| checked.insert(lid.clone()))
                .collect()
        };
        let mut merged = Vec::new();
        for (lid, pn) in fresh {
            match self.store.get_chat(&lid) {
                Ok(Some(_)) => {}
                Ok(None) => continue,
                Err(e) => {
                    log::warn!("falha ao consultar conversa LID: {e}");
                    continue;
                }
            }
            if let Err(e) = self.store.merge_chat(&lid, &pn) {
                log::warn!("falha ao juntar conversa LID: {e}");
                continue;
            }
            // Nome e foto que só a entrada LID conhecia passam para o número.
            if let Ok(Some(from_lid)) = self.store.get_contact(&lid) {
                let existing = self.store.get_contact(&pn).ok().flatten();
                let missing = |field: fn(&Contact) -> bool| !existing.as_ref().is_some_and(field);
                let contact = Contact {
                    jid: pn.clone(),
                    name: from_lid.name.filter(|_| missing(|c| c.name.is_some())),
                    push_name: from_lid
                        .push_name
                        .filter(|_| missing(|c| c.push_name.is_some())),
                    avatar_path: from_lid
                        .avatar_path
                        .filter(|_| missing(|c| c.avatar_path.is_some())),
                };
                if let Err(e) = self.store.upsert_contact(&contact) {
                    log::warn!("falha ao copiar contato LID: {e}");
                }
            }
            log::info!("conversa LID juntada à do número");
            merged.push(pn);
        }
        merged
    }
}
