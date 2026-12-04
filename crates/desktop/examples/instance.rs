//! Testa `single_instance` entre processos: rode duas cópias ao mesmo tempo.
//!
//! `cargo run -p emberzap-desktop --example instance -- [segundos]`

use std::time::Duration;

fn main() -> anyhow::Result<()> {
    let hold_secs: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    match emberzap_desktop::single_instance("emberzap-example")? {
        Some(guard) => {
            println!("PRIMARY pid={}", std::process::id());
            std::thread::sleep(Duration::from_secs(hold_secs));
            drop(guard);
            println!("PRIMARY liberou");
        }
        None => println!(
            "SECONDARY pid={} (já existe outra instância)",
            std::process::id()
        ),
    }
    Ok(())
}
