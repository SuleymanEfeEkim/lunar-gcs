//! Terminal test tool for `lunar-core` (no UI). Link commands arrive in stage 2.

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_target(false).init();
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        None | Some("--version") | Some("-V") => {
            println!(
                "lunar-cli {} (lunar-core {})",
                env!("CARGO_PKG_VERSION"),
                lunar_core::VERSION
            );
            Ok(())
        }
        Some(other) => {
            anyhow::bail!("unknown argument '{other}' (link support arrives in stage 2)")
        }
    }
}
