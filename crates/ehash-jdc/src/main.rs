//! ehash-jdc binary entry point.
//!
//! Ehash-enabled Job Declarator Client. Miners include their ehash pubkey
//! in the username (user_identity) using bech32 "hpub" format.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;

use clap::Parser;
use ehash_jdc::{EhashJdcFullConfig, EhashPubkeyStore, TemplateProviderConfig};
use jd_client_sv2::{
    JobDeclaratorClient,
    config::{JobDeclaratorClientConfig, PoolConfig, ProtocolConfig, Upstream},
};
use stratum_apps::{
    config_helpers::CoinbaseRewardScript,
    key_utils::{Secp256k1PublicKey, Secp256k1SecretKey},
    tp_type::{BitcoinNetwork, TemplateProviderType},
};
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

// Pre-baked test keypair for noise encryption (used in dev/test environments)
// These are safe to use since they're only for noise protocol encryption, not funds.
// From sv2-apps example configs for compatibility.
const TEST_SECRET_KEY: &str = "mkDLTBBRxdBv998612qipDYoTK3YUrqLe8uWw7gu3iXbSrn2n";
const TEST_PUBLIC_KEY: &str = "9auqWEzQDVyd2oe1JVGFLMLHZtCo2FFqZwtKA5gd9xbuEu7PH72";

/// Ehash-enabled Job Declarator Client.
#[derive(Parser, Debug)]
#[command(name = "ehash-jdc")]
#[command(about = "Job Declarator Client with ehash pubkey support")]
struct Args {
    /// Path to configuration file
    #[arg(short, long, default_value = "ehash-jdc.toml")]
    config: PathBuf,
}

/// Converts EhashJdcFullConfig to JobDeclaratorClientConfig.
fn convert_config(config: &EhashJdcFullConfig) -> anyhow::Result<JobDeclaratorClientConfig> {
    // Parse listening address
    let listen_addr = format!("{}:{}", config.listen_address, config.listen_port);
    let listening_address: SocketAddr = listen_addr.parse()?;

    // Convert upstreams
    let upstreams: Vec<Upstream> = config
        .upstreams
        .iter()
        .map(|u| {
            let authority_pubkey = Secp256k1PublicKey::from_str(&u.authority_pubkey)
                .expect("Invalid authority pubkey");
            Upstream::new(
                authority_pubkey,
                u.pool_address.clone(),
                u.pool_port,
                u.jds_address.clone(),
                u.jds_port,
            )
        })
        .collect();

    // Convert template provider
    let template_provider_type = match &config.template_provider {
        TemplateProviderConfig::Sv2Tp {
            address,
            port,
            public_key,
        } => {
            let addr = format!("{}:{}", address, port);
            // If public_key is provided, parse it; otherwise skip cert verification (dev mode)
            let pk = public_key
                .as_ref()
                .and_then(|k| Secp256k1PublicKey::from_str(k).ok());
            TemplateProviderType::Sv2Tp {
                address: addr, // String, not SocketAddr
                public_key: pk,
            }
        }
        TemplateProviderConfig::BitcoinCore {
            network,
            data_dir,
            fee_threshold,
            min_interval_ms,
        } => {
            let bitcoin_network = match network.to_lowercase().as_str() {
                "mainnet" => BitcoinNetwork::Mainnet,
                "testnet4" => BitcoinNetwork::Testnet4,
                "signet" => BitcoinNetwork::Signet,
                "regtest" => BitcoinNetwork::Regtest,
                _ => anyhow::bail!("Unsupported bitcoin network: {}", network),
            };
            TemplateProviderType::BitcoinCoreIpc {
                network: bitcoin_network,
                data_dir: data_dir.as_ref().map(PathBuf::from),
                fee_threshold: fee_threshold.map(|f| f as u64).unwrap_or(0),
                min_interval: min_interval_ms.map(|m| m as u8).unwrap_or(10),
            }
        }
    };

    // Parse coinbase reward script from first output using descriptor format
    let coinbase_output = config
        .coinbase_outputs
        .first()
        .ok_or_else(|| anyhow::anyhow!("No coinbase output configured"))?;

    // Convert output type and data to a descriptor string
    let descriptor = match coinbase_output.output_type.to_uppercase().as_str() {
        "P2PKH" | "P2SH" | "P2WPKH" | "P2WSH" | "P2TR" => {
            // Assume the data is an address, wrap in addr() descriptor
            format!("addr({})", coinbase_output.data)
        }
        "RAW" => {
            // Raw hex script
            format!("raw({})", coinbase_output.data)
        }
        _ => anyhow::bail!(
            "Unsupported coinbase output type: {}",
            coinbase_output.output_type
        ),
    };

    let coinbase_reward_script = CoinbaseRewardScript::from_descriptor(&descriptor)
        .map_err(|e| anyhow::anyhow!("Invalid coinbase descriptor: {}", e))?;

    // Create protocol config
    let protocol_config = ProtocolConfig::new(
        config.max_supported_version,
        config.min_supported_version,
        coinbase_reward_script,
    );

    // Use pre-baked test keypair for noise encryption
    let authority_secret_key =
        Secp256k1SecretKey::from_str(TEST_SECRET_KEY).expect("Invalid pre-baked secret key");
    let authority_public_key =
        Secp256k1PublicKey::from_str(TEST_PUBLIC_KEY).expect("Invalid pre-baked public key");

    let pool_config = PoolConfig::new(authority_public_key, authority_secret_key);

    // Build the JDC config
    let jdc_config = JobDeclaratorClientConfig::new(
        listening_address,
        protocol_config,
        config.user_identity.clone(),
        6.0_f32, // SharesPerMinute: 6 shares per minute
        5_usize, // SharesBatchSize: batch size 5
        pool_config,
        config.cert_validity_sec,
        template_provider_type,
        upstreams,
        "ehash-jdc".to_string(), // JDC signature
        None,                    // JDC mode (default: FullTemplate)
        config.supported_extensions.clone(),
        config.required_extensions.clone(),
    );

    Ok(jdc_config)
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

    // Create the ehash pubkey store (for future use in Phase 3: Mint Integration)
    let _pubkey_store = EhashPubkeyStore::new();
    tracing::info!("Ehash pubkey store initialized");

    // Log ehash mode
    if config.ehash.require_ehash_downstream {
        tracing::info!("Ehash mode: require_ehash_downstream=true (miners must use hpub username)");
    } else {
        tracing::info!("Ehash mode: require_ehash_downstream=false (hpub username optional)");
    }

    // Convert our config to JDC config
    let jdc_config = convert_config(&config)?;
    tracing::info!("JDC configuration converted successfully");

    // Create the JDC
    // Note: No TLV handler needed - hpub is parsed from user_identity when processing shares
    let jdc = JobDeclaratorClient::new(jdc_config);

    tracing::info!("Starting ehash-jdc...");

    // Start the JDC - this runs the main loop
    jdc.start().await;

    Ok(())
}
