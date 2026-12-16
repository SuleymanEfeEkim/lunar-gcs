//! Lunar Agent binary entrypoint.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use lunar_agent::{AgentConfig, auth, default_config_path, runner};

#[derive(Parser)]
#[command(
    name = "lunar-agent",
    version,
    about = "LunarUAV companion-computer agent service"
)]
struct Cli {
    /// Path to agent.toml (default: /etc/lunar-agent/agent.toml on Linux, ~/.lunaruav/agent.toml elsewhere).
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Set or update the control-channel password in agent.toml.
    SetPassword,
}

fn init_tracing() {
    tracing_subscriber::fmt()
        .with_target(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let explicit_config = cli.config.is_some();
    let config_path = cli.config.unwrap_or_else(default_config_path);

    match cli.command {
        Some(Command::SetPassword) => match auth::set_password_interactive(&config_path) {
            Ok(()) => {
                println!("Password updated in {}", config_path.display());
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("Error: {err}");
                ExitCode::FAILURE
            }
        },
        None => {
            init_tracing();
            let config = match AgentConfig::load_or_default(&config_path, explicit_config) {
                Ok(c) => c,
                Err(err) => {
                    tracing::error!(path = %config_path.display(), %err, "failed to load config");
                    return ExitCode::FAILURE;
                }
            };
            tracing::info!(
                version = env!("CARGO_PKG_VERSION"),
                config = %config_path.display(),
                plugins_dir = %config.plugins_dir.display(),
                "starting lunar-agent"
            );
            if let Err(err) = runner::run_until_signal(config).await {
                tracing::error!(%err, "lunar-agent exited with error");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
    }
}
