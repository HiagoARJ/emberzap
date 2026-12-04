//! Aplica o selo de não lidas e o piscar a uma janela existente.
//!
//! `cargo run -p emberzap-desktop --example taskbar -- <hwnd> <não-lidas> [flash]`

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let hwnd: isize = args
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow::anyhow!("informe o HWND (decimal)"))?;
    let unread: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(3);
    let flash = args.next().is_some_and(|s| s == "flash");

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

    emberzap_desktop::set_taskbar_badge(hwnd, unread);
    if flash {
        emberzap_desktop::flash_taskbar(hwnd, true);
    }
    println!("ok: hwnd={hwnd} unread={unread} flash={flash}");
    Ok(())
}
