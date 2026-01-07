//! ehash-dev: Local development environment orchestration
//!
//! Inspired by Fedimint's devimint. Handles local environment orchestration:
//! - Async process management for regtest Bitcoin, Lightning, ehash-pool, miner, and CDK mint
//! - CLI commands: up, down, logs, fund

use clap::Parser;

#[derive(Parser)]
#[command(name = "ehash-dev")]
#[command(about = "Local development environment for ehash")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(clap::Subcommand)]
enum Commands {
    /// Start the local development environment
    Up,
    /// Stop the local development environment
    Down,
    /// View logs from running services
    Logs,
    /// Fund test wallets
    Fund,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Up => {
            tracing::info!("Starting ehash dev environment...");
            // TODO: Start bitcoind regtest
            // TODO: Start Lightning node
            // TODO: Start ehash-pool
            // TODO: Start CDK mint
        }
        Commands::Down => {
            tracing::info!("Stopping ehash dev environment...");
        }
        Commands::Logs => {
            tracing::info!("Showing logs...");
        }
        Commands::Fund => {
            tracing::info!("Funding test wallets...");
        }
    }

    Ok(())
}
