//! ehash-jdc binary entry point.
//!
//! Ehash-enabled Job Declarator Client that extracts ehash pubkeys from
//! downstream channel setup TLVs.

use std::sync::Arc;

use clap::Parser;
use ehash_jdc::{EhashJdcFullConfig, EhashPubkeyStore, EhashTlvHandler};
use std::path::PathBuf;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

/// Ehash-enabled Job Declarator Client.
#[derive(Parser, Debug)]
#[command(name = "ehash-jdc")]
#[command(about = "Job Declarator Client with ehash extension support")]
struct Args {
    /// Path to configuration file
    #[arg(short, long, default_value = "ehash-jdc.toml")]
    config: PathBuf,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let args = Args::parse();

    tracing::info!("Loading configuration from {:?}", args.config);

    // Load and validate configuration
    let config = EhashJdcFullConfig::from_file(&args.config)?;
    config.validate()?;

    tracing::info!(
        "Configuration loaded: {} upstreams, listening on {}:{}",
        config.upstreams.len(),
        config.listen_address,
        config.listen_port
    );

    // Create the ehash pubkey store
    let pubkey_store = EhashPubkeyStore::new();
    tracing::info!("Ehash pubkey store initialized");

    // Create the ehash TLV handler
    let tlv_handler = Arc::new(EhashTlvHandler::new(
        pubkey_store.clone(),
        config.ehash.require_ehash_downstream,
    ));

    if config.ehash.require_ehash_downstream {
        tracing::info!("Ehash required from downstream miners (channels without ehash will be rejected)");
    } else {
        tracing::info!("Ehash optional for downstream miners (channels without ehash will be allowed)");
    }

    // TODO: Full JDC integration requires converting EhashJdcFullConfig to
    // jd_client_sv2::config::JobDeclaratorClientConfig and starting the JDC.
    //
    // Example usage pattern (once config conversion is implemented):
    //
    // ```
    // use jd_client_sv2::JobDeclaratorClient;
    //
    // let jdc_config = convert_config(&config)?;
    // let mut jdc = JobDeclaratorClient::new(jdc_config);
    // jdc.set_tlv_handler(tlv_handler);
    // jdc.start().await;
    // ```
    //
    // The EhashTlvHandler will be called for each OpenExtendedMiningChannel
    // message from downstream miners, extracting any ehash pubkeys from TLVs
    // and storing them in the pubkey_store.

    tracing::warn!(
        "Full JDC integration pending - config conversion not yet implemented. \
        The TlvHandler hook is ready in jd_client_sv2."
    );

    // Show handler configuration
    tracing::info!(
        "EhashTlvHandler configured: require_ehash={}",
        config.ehash.require_ehash_downstream
    );
    tracing::info!("Pubkey store has {} entries", pubkey_store.len());

    // Keep the handler reference alive to show it's created
    drop(tlv_handler);

    Ok(())
}
