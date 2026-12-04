//! Testa `single_instance` entre processos: rode duas cópias ao mesmo tempo.
//!
//! `cargo run -p ferrozap-desktop --example instance -- [segundos]`

use std::time::Duration;

fn main() -> anyhow::Result<()> {
    let hold_secs: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    match ferrozap_desktop::single_instance("ferrozap-example")? {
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
