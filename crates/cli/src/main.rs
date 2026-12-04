use std::io::{ErrorKind, Write as _};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use clap::Parser;
use emberzap_cli::render::Zone;
use emberzap_cli::{Backend, Cli, Context, Interrupted};

fn main() -> ExitCode {
    let cli = Cli::parse();

    let level = match cli.global.verbose {
        0 => "warn",
        1 => "info",
        _ => "debug",
    };
    // Logs sempre na saída de erro, para não sujar o NDJSON do `listen`.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(level))
        .target(env_logger::Target::Stderr)
        .init();

    let stop = Arc::new(AtomicBool::new(false));
    if cli.command.connects() {
        let flag = Arc::clone(&stop);
        // Primeiro Ctrl+C encerra com calma (o backend grava a sessão); o
        // segundo sai na hora.
        let installed = ctrlc::set_handler(move || {
            if flag.swap(true, Ordering::SeqCst) {
                std::process::exit(130);
            }
        });
        if let Err(err) = installed {
            log::warn!("não foi possível tratar Ctrl+C: {err}");
        }
    }

    match execute(&cli, stop) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) if err.is::<Interrupted>() => {
            eprintln!("Interrompido.");
            ExitCode::from(130)
        }
        Err(err)
            if err
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == ErrorKind::BrokenPipe) =>
        {
            // `emberzap-cli listen | head` fechou a saída: não é erro.
            ExitCode::SUCCESS
        }
        Err(err) => {
            let _ = std::io::stdout().flush();
            eprintln!("erro: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn execute(cli: &Cli, stop: Arc<AtomicBool>) -> Result<()> {
    let backend = backend(cli)?;
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut ctx = Context {
        backend: &*backend,
        zone: Zone::Local,
        out: &mut out,
        stop,
        now: chrono::Utc::now().timestamp(),
        default_timeout: None,
        quiet: false,
    };
    emberzap_cli::run(cli, &mut ctx)?;
    out.flush()?;
    Ok(())
}

#[cfg(feature = "full")]
fn backend(cli: &Cli) -> Result<Box<dyn Backend>> {
    Ok(Box::new(emberzap_cli::wiring::RealBackend::new(
        cli.global.data_dir.clone(),
    )?))
}

#[cfg(not(feature = "full"))]
fn backend(_cli: &Cli) -> Result<Box<dyn Backend>> {
    anyhow::bail!(
        "este binário foi compilado sem a feature `full` e não tem backend; recompile com `cargo build -p emberzap-cli`"
    )
}
