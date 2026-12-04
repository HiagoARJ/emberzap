//! O que toda tela precisa para ler dados e falar com o backend.

use std::sync::Arc;

use emberzap_core::{ChatStore, Command, CommandSender};

use crate::theme::Theme;

#[derive(Clone)]
pub struct Env {
    pub store: Arc<dyn ChatStore>,
    pub commands: CommandSender,
    pub theme: Theme,
}

impl Env {
    pub fn send(&self, command: Command) {
        if !self.commands.send(command) {
            log::warn!("backend encerrado; comando descartado");
        }
    }
}
