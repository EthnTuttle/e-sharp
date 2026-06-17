//! Ehash Mint daemon binary.
//!
//! This is the main entry point for the ehash-mint daemon.

use ehash_mint::{CliArgs, EhashMintDaemon, Settings};
use tracing::{error, info};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Parse command line arguments
    let args = CliArgs::parse_args();

    // Initialize logging
    init_logging(&args);

    tracing::warn!("THIS IS ALPHA SOFTWARE");
    tracing::warn!("Provided \"AS IS\" without warranty of any kind, express or implied.");
    tracing::warn!("Use at your own risk — may result in loss of funds.");
    tracing::warn!("Not suitable for production use.");

    info!("ehash-mint starting");
    info!("Config file: {}", args.config.display());

    // Load configuration
    let settings = match Settings::from_file(&args.config) {
        Ok(s) => s,
        Err(e) => {
            error!("Failed to load configuration: {}", e);
            return Err(e.into());
        }
    };

    // Create and run the daemon
    let daemon = EhashMintDaemon::new(settings);

    if let Err(e) = daemon.run().await {
        error!("Daemon error: {}", e);
        return Err(e.into());
    }

    info!("ehash-mint exiting");
    Ok(())
}

/// Initialize the tracing subscriber for logging.
fn init_logging(args: &CliArgs) {
    let env_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(&args.log_level));

    if args.log_json {
        tracing_subscriber::registry()
            .with(env_filter)
            .with(fmt::layer().json())
            .init();
    } else {
        tracing_subscriber::registry()
            .with(env_filter)
            .with(fmt::layer())
            .init();
    }
}
