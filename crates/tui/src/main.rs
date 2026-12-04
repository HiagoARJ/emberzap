//! ferrozap no terminal.

mod app;
mod demo;
mod input;
mod list;
mod qr;
mod terminal;
mod text;
mod ui;
#[cfg(feature = "full")]
mod wiring;

use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use anyhow::Result;
use ferrozap_core::{Event, EventSink};
use ratatui::crossterm::event::{self, Event as TermEvent, KeyCode, KeyEventKind};

use crate::app::{App, Backend};

/// Curto o bastante para eventos da rede aparecerem sem atraso perceptível.
const POLL: Duration = Duration::from_millis(50);

const USAGE: &str = "\
uso: ferrozap-tui [--demo [--pair]]

  --demo   conversas de demonstração, sem rede e sem gravar nada em disco
  --pair   (com --demo) começa pela tela de pareamento

Sem opções usa a mesma sessão e o mesmo banco do ferrozap gráfico;
não rode os dois ao mesmo tempo.";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return Ok(());
    }
    if let Some(unknown) = args
        .iter()
        .find(|a| !matches!(a.as_str(), "--demo" | "--pair"))
    {
        eprintln!("opção desconhecida: {unknown}\n\n{USAGE}");
        std::process::exit(2);
    }
    let demo = args.iter().any(|a| a == "--demo");
    let pair = args.iter().any(|a| a == "--pair");

    let (events_tx, events_rx) = mpsc::channel::<Event>();
    // Só empurra para o canal: o backend nunca espera pela interface.
    let sink: EventSink = Arc::new(move |event| {
        let _ = events_tx.send(event);
    });
    let backend = if demo {
        let (store, commands) = demo::spawn(sink, pair)?;
        Backend {
            store,
            commands,
            title: "ferrozap (demonstração)".into(),
        }
    } else {
        real_backend(sink)?
    };

    let mut guard = terminal::enter()?;
    let mut app = App::new(backend);
    let result = run(&mut guard.terminal, &mut app, &events_rx);
    drop(guard);
    result
}

#[cfg(feature = "full")]
fn real_backend(sink: EventSink) -> Result<Backend> {
    wiring::start(sink)
}

#[cfg(not(feature = "full"))]
fn real_backend(_sink: EventSink) -> Result<Backend> {
    anyhow::bail!("compilado sem a feature `full`; use --demo")
}

fn run(terminal: &mut terminal::Tui, app: &mut App, events: &mpsc::Receiver<Event>) -> Result<()> {
    let mut backend_gone = false;
    loop {
        if app.dirty {
            app.dirty = false;
            let now = chrono::Local::now().fixed_offset();
            terminal.draw(|frame| ui::draw(frame, app, &now))?;
        }
        if event::poll(POLL)? {
            let mut batch = vec![event::read()?];
            while event::poll(Duration::ZERO)? {
                batch.push(event::read()?);
            }
            for (i, ev) in batch.iter().enumerate() {
                let burst = is_text_key(ev) && batch[i + 1..].iter().any(is_text_key);
                app.handle_terminal_event(ev.clone(), burst);
                if app.quit {
                    return Ok(());
                }
            }
        }
        while !backend_gone {
            match events.try_recv() {
                Ok(event) => app.handle_event(event),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    backend_gone = true;
                    app.flash_error("o backend encerrou");
                }
            }
        }
        app.tick(Instant::now());
        if app.quit {
            return Ok(());
        }
    }
}

/// Teclas que uma colagem produz quando o terminal não manda `Event::Paste`.
fn is_text_key(event: &TermEvent) -> bool {
    matches!(
        event,
        TermEvent::Key(key)
            if key.kind == KeyEventKind::Press
                && matches!(key.code, KeyCode::Char(_) | KeyCode::Enter)
                && key.modifiers.difference(ratatui::crossterm::event::KeyModifiers::SHIFT).is_empty()
    )
}
