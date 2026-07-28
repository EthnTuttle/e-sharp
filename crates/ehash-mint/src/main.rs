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
            Command::Keygen { json, base58 } => {
                return run_keygen(*json, *base58);
            }
            Command::Mnemonic { json } => {
                return run_mnemonic(*json);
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
///
/// With `base58 = false` the keys are hex-encoded (accepted only by the mint's
/// own `[sv2]` config). With `base58 = true` they use the Sv2 `key_utils`
/// Base58Check form — secret = `bs58 with_check(secret_bytes)`, public =
/// `bs58 with_check([0x01, 0x00] ++ xonly32)` — which the JDC, translator, and
/// pool require (the mint accepts either). See `ehash-gui`'s
/// `generate_noise_keypair()` for the reference encoding.
fn run_keygen(json: bool, base58: bool) -> anyhow::Result<()> {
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

    let (secret_str, public_str) = if base58 {
        (
            encode_secret_base58(&secret_key.secret_bytes()),
            encode_pubkey_base58(&x_only_pk.serialize()),
        )
    } else {
        (
            hex::encode(secret_key.secret_bytes()),
            hex::encode(x_only_pk.serialize()),
        )
    };

    if json {
        let output = serde_json::json!({
            "authority_secret_key": secret_str,
            "authority_public_key": public_str,
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        let fmt = if base58 { "Base58Check" } else { "hex" };
        println!("# Sv2 Noise NX Authority Keypair ({})", fmt);
        println!("# Paste these into your config.toml [sv2] section:");
        println!();
        println!("authority_secret_key = \"{}\"", secret_str);
        println!("authority_public_key = \"{}\"", public_str);
    }

    Ok(())
}

/// Encode a 32-byte secret key as Sv2 key_utils Base58Check (raw 32 bytes).
fn encode_secret_base58(secret_bytes: &[u8; 32]) -> String {
    bs58::encode(secret_bytes.as_slice())
        .with_check()
        .into_string()
}

/// Encode a 32-byte x-only public key as Sv2 key_utils Base58Check.
///
/// Layout is a 34-byte payload: `[version_lo=1, version_hi=0]` (LE u16 = 1)
/// followed by the 32-byte x-only key — matching `Sv2Config::authority_public_key_bytes`.
fn encode_pubkey_base58(xonly: &[u8; 32]) -> String {
    let mut payload = Vec::with_capacity(34);
    payload.push(1u8);
    payload.push(0u8);
    payload.extend_from_slice(xonly);
    bs58::encode(payload).with_check().into_string()
}

/// Generate a fresh 24-word BIP39 mnemonic for the LDK node wallet and print it.
fn run_mnemonic(json: bool) -> anyhow::Result<()> {
    // 24 words = 256-bit entropy, matching ldk-node's default.
    let mnemonic = bip39::Mnemonic::generate(24)
        .map_err(|e| anyhow::anyhow!("Failed to generate mnemonic: {}", e))?;
    let phrase = mnemonic.to_string();

    if json {
        let output = serde_json::json!({ "mnemonic": phrase });
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!("# LDK Lightning node wallet mnemonic (24 words, BIP39)");
        println!("# Back this up offline. Set it as the [ldk] mnemonic config field");
        println!("# or export EHASH_MINT__LDK__MNEMONIC. Recovers on-chain funds +");
        println!("# node identity only — channel state still needs storage_dir backup.");
        println!();
        println!("mnemonic = \"{}\"", phrase);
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

#[cfg(test)]
mod tests {
    use super::{encode_pubkey_base58, encode_secret_base58};
    use ehash_mint::config::Sv2Config;

    /// The Base58Check pubkey we emit must decode via the exact path the mint
    /// config uses (`Sv2Config::authority_public_key_bytes`) back to the same
    /// 32-byte x-only key, and the secret must round-trip too.
    #[test]
    fn base58_keys_roundtrip_through_config_parser() {
        let secret = [0x42u8; 32];
        let xonly = [0x11u8; 32];

        let cfg = Sv2Config {
            listen_host: "0.0.0.0".to_string(),
            listen_port: 34266,
            authority_public_key: encode_pubkey_base58(&xonly),
            authority_secret_key: encode_secret_base58(&secret),
            max_connections: 1,
            handshake_timeout_secs: 10,
            min_difficulty_ratio: 1e-11,
        };

        assert_eq!(
            cfg.authority_public_key_bytes().expect("pubkey decodes"),
            xonly,
            "emitted base58 pubkey must decode to the original x-only key"
        );
        assert_eq!(
            cfg.authority_secret_key_bytes().expect("secret decodes"),
            secret,
            "emitted base58 secret must decode to the original 32 bytes"
        );
    }
}
