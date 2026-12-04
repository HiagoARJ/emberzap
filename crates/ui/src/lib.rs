//! Interface gráfica do ferrozap (egui/eframe).

mod app;
pub mod avatar;
mod chat_list;
pub mod conversation;
pub mod demo;
pub mod env;
mod fonts;
mod format;
mod pairing;
pub mod theme;
mod toasts;
mod visuals;

use std::sync::{Arc, Mutex};

use ferrozap_core::{ChatStore, Command, CommandSender, EventSink, NotifySink};

pub struct UiOptions {
    pub title: String,
    pub dark: bool,
    /// Chamado para mensagem recebida quando a janela não está em foco ou o
    /// chat não é o aberto.
    pub notify: Option<NotifySink>,
}

/// Bloqueia até a janela fechar. `make_backend` é chamado uma vez, já com o
/// `EventSink` (que enfileira o evento e chama `ctx.request_repaint()`), e
/// devolve o canal de comandos.
pub fn run(
    options: UiOptions,
    store: Arc<dyn ChatStore>,
    make_backend: Box<dyn FnOnce(EventSink) -> anyhow::Result<CommandSender>>,
) -> anyhow::Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(options.title.clone())
            .with_app_id("ferrozap")
            .with_inner_size([1040.0, 640.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };

    // O `CommandSender` só nasce dentro do criador do app; fica guardado aqui
    // para que o `Shutdown` saia mesmo se o app não chegar a ser criado.
    let commands: Arc<Mutex<Option<CommandSender>>> = Arc::new(Mutex::new(None));
    let commands_for_app = Arc::clone(&commands);
    let title = options.title.clone();

    let result = eframe::run_native(
        &title,
        native_options,
        Box::new(move |cc| {
            let app = app::FerrozapApp::new(cc, options, store, make_backend)?;
            if let Ok(mut slot) = commands_for_app.lock() {
                *slot = Some(app.command_sender());
            }
            Ok(Box::new(app))
        }),
    );

    let sender = commands.lock().ok().and_then(|mut slot| slot.take());
    if let Some(sender) = sender {
        sender.send(Command::Shutdown);
    }
    result.map_err(|err| anyhow::anyhow!("falha na janela: {err}"))
}
