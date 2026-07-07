//! Ehash Mint daemon binary.
//!
//! This is the main entry point for the ehash-mint daemon.

use ehash_mint::{CliArgs, Command, EhashMintDaemon, Settings};
use tracing::{error, info};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Parse command line arguments
    let args = CliArgs::parse_args();

    // Handle subcommands that don't need the full daemon
    if let Some(command) = &args.command {
        match command {
            Command::Keygen { json } => {
                return run_keygen(*json);
            }
        }
    }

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

/// Generate a Noise NX keypair and print it.
fn run_keygen(json: bool) -> anyhow::Result<()> {
    use secp256k1::{Keypair, Secp256k1};

    let secp = Secp256k1::new();
    let (mut secret_key, public_key) = secp.generate_keypair(&mut rand::thread_rng());

    // Noise NX requires even-parity x-only public keys.
    // If the generated key has odd parity, negate the secret to force even.
    if public_key.x_only_public_key().1 == secp256k1::Parity::Odd {
        secret_key = secret_key.negate();
    }

    let kp = Keypair::from_secret_key(&secp, &secret_key);
    let (x_only_pk, _parity) = kp.x_only_public_key();

    let secret_hex = hex::encode(secret_key.secret_bytes());
    let public_hex = hex::encode(x_only_pk.serialize());

    if json {
        let output = serde_json::json!({
            "authority_secret_key": secret_hex,
            "authority_public_key": public_hex,
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!("# Sv2 Noise NX Authority Keypair");
        println!("# Paste these into your config.toml [sv2] section:");
        println!();
        println!("authority_secret_key = \"{}\"", secret_hex);
        println!("authority_public_key = \"{}\"", public_hex);
    }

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
