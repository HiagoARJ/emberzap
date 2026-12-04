//! Lógica do `ferrozap-cli`.
//!
//! Tudo aqui depende só de `ferrozap-core`: os comandos leem de um
//! [`ChatStore`] e falam com o backend por [`CommandSender`] e pelo fluxo de
//! [`Event`]s. A montagem real (SQLite + WhatsApp) fica em `wiring`, atrás da
//! feature `full`.

use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use ferrozap_core::{ChatStore, CommandSender, EventSink};

pub mod args;
pub mod commands;
pub mod export;
pub mod qr;
pub mod render;
pub mod resolve;
pub mod session;
#[cfg(feature = "full")]
pub mod wiring;

#[cfg(test)]
mod testkit;

/// Fonte do armazenamento e do backend de protocolo.
pub trait Backend {
    fn data_dir(&self) -> &Path;
    /// Com `create = false`, falha se ainda não existe banco local; serve para
    /// os comandos só-leitura não criarem um banco vazio por engano.
    fn open_store(&self, create: bool) -> Result<Arc<dyn ChatStore>>;
    /// Inicia o backend; ele passa a gravar em `store` e avisar por `sink`.
    fn connect(&self, store: Arc<dyn ChatStore>, sink: EventSink) -> Result<CommandSender>;
}

pub use args::Cli;
pub use commands::{Context, run};
pub use session::{BackendGone, Interrupted};
