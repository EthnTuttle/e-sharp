//! ehash-cli: CLI for managing ehash setups

use clap::Parser;

#[derive(Parser)]
#[command(name = "ehash")]
#[command(about = "CLI for managing ehash setups")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(clap::Subcommand)]
enum Commands {
    /// Start the ehash system
    Start,
    /// Stop the ehash system
    Stop,
    /// Show system status
    Status,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let cli = Cli::parse();

    match cli.command {
        Some(Commands::Start) => {
            tracing::info!("Starting ehash...");
        }
        Some(Commands::Stop) => {
            tracing::info!("Stopping ehash...");
        }
        Some(Commands::Status) => {
            tracing::info!("ehash status");
        }
        None => {
            tracing::info!("ehash CLI - use --help for usage");
        }
    }

    Ok(())
}
