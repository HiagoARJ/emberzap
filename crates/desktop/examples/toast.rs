//! Dispara notificações de teste.
//!
//! `cargo run -p emberzap-desktop --example toast [-- --burst]`
//! Com `--burst`, manda 3 mensagens seguidas da mesma conversa: a primeira aparece
//! na hora e só a última aparece ~3 s depois, substituindo a anterior.

use std::time::Duration;

use emberzap_core::Notification;

fn main() -> anyhow::Result<()> {
    init_stderr_logger();
    let burst = std::env::args().any(|a| a == "--burst");

    println!("data_dir = {}", emberzap_desktop::data_dir()?.display());
    println!(
        "AUMID    = {}",
        emberzap_desktop::app_user_model_id("emberzap")
    );

    let notify = emberzap_desktop::notifier("emberzap");
    let count = if burst { 3 } else { 1 };
    for i in 1..=count {
        notify(Notification {
            chat: "5511999999999@s.whatsapp.net".into(),
            title: "Maria Silva".into(),
            body: format!("Mensagem de teste {i} do EmberZap & <cia> ✓"),
        });
        println!("enfileirada a notificação {i}");
    }

    // O envio é assíncrono; espera a thread registrar o app e exibir (inclusive a
    // pendente do modo --burst) antes de o processo terminar.
    std::thread::sleep(Duration::from_secs(if burst { 5 } else { 2 }));
    println!("fim");
    Ok(())
}

/// Logger mínimo para ver os `log::warn!` da crate sem depender de env_logger.
fn init_stderr_logger() {
    struct Stderr;
    impl log::Log for Stderr {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }
        fn log(&self, record: &log::Record) {
            eprintln!("[{}] {}", record.level(), record.args());
        }
        fn flush(&self) {}
    }
    static LOGGER: Stderr = Stderr;
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
}
