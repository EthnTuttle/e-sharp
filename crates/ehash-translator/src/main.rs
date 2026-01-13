//! ehash-translator binary entry point.

use clap::Parser;
use ehash_translator::{EhashTlvProvider, EhashTranslatorConfig};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;
use stratum_apps::key_utils::Secp256k1PublicKey;
use translator_sv2::{
    config::{DownstreamDifficultyConfig, TranslatorConfig, Upstream},
    TranslatorSv2,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

/// Ehash-enabled SV1 to SV2 translator.
#[derive(Parser, Debug)]
#[command(name = "ehash-translator")]
#[command(about = "SV1 to SV2 translator with ehash extension support")]
struct Args {
    /// Path to configuration file
    #[arg(short, long, default_value = "ehash-translator.toml")]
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
    let config = EhashTranslatorConfig::from_file(&args.config)?;
    config.validate()?;

    tracing::info!(
        "Configuration loaded: {} upstreams, downstream {}:{}",
        config.upstreams.len(),
        config.downstream_address,
        config.downstream_port
    );

    // Create the ehash TLV provider
    let ehash_provider = Arc::new(EhashTlvProvider::new(&config.ehash.default_hpub)?);
    tracing::info!(
        "Ehash provider initialized with default pubkey: {}",
        config.ehash.default_hpub
    );

    // Convert upstreams to translator_sv2 format
    let upstreams: Vec<Upstream> = config
        .upstreams
        .iter()
        .map(|u| {
            let pubkey = Secp256k1PublicKey::from_str(&u.authority_pubkey)
                .expect("pubkey was validated");
            Upstream::new(u.address.clone(), u.port, pubkey)
        })
        .collect();

    // Create downstream difficulty config
    let difficulty_config = DownstreamDifficultyConfig::new(
        config.min_individual_miner_hashrate,
        config.shares_per_minute,
        config.enable_vardiff,
    );

    // Build the translator config
    let mut translator_config = TranslatorConfig::new(
        upstreams,
        config.downstream_address,
        config.downstream_port,
        difficulty_config,
        config.max_supported_version,
        config.min_supported_version,
        config.downstream_extranonce2_size,
        config.user_identity,
        config.aggregate_channels,
        config.supported_extensions,
        config.required_extensions,
    );

    // Set the ehash TLV provider
    translator_config.set_tlv_provider(ehash_provider);

    tracing::info!("Starting ehash-translator...");

    // Start the translator
    let translator = TranslatorSv2::new(translator_config);
    translator.start().await;

    Ok(())
}
