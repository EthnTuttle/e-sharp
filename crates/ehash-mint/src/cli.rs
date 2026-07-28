//! Command-line argument parsing for ehash-mint.

use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// Ehash Mint - Issues ecash tokens for mining shares
#[derive(Parser, Debug)]
#[command(name = "ehash-mint")]
#[command(author, version, about, long_about = None)]
pub struct CliArgs {
    /// Path to the configuration file
    #[arg(short, long, default_value = "config.toml", global = true)]
    pub config: PathBuf,

    /// Working directory for data storage
    #[arg(short, long, global = true)]
    pub work_dir: Option<PathBuf>,

    /// Log level (trace, debug, info, warn, error)
    #[arg(long, default_value = "info", global = true)]
    pub log_level: String,

    /// Output logs as JSON
    #[arg(long, default_value = "false", global = true)]
    pub log_json: bool,

    /// Subcommand to run (defaults to running the daemon)
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Available subcommands.
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Generate a Noise NX keypair for the Sv2 listener.
    ///
    /// Produces a secp256k1 secret/public key pair suitable for the
    /// [sv2] authority_secret_key and authority_public_key config fields.
    Keygen {
        /// Output as JSON instead of human-readable text.
        #[arg(long)]
        json: bool,

        /// Encode keys as Sv2 key_utils Base58Check instead of hex.
        ///
        /// Required for keys shared with the JDC / translator / pool, whose
        /// configs only accept the Base58Check form. The mint accepts either.
        #[arg(long)]
        base58: bool,
    },

    /// Generate a fresh BIP39 mnemonic for the LDK Lightning node wallet.
    ///
    /// The 24-word phrase deterministically derives the node's on-chain wallet
    /// and node identity. Save it as a backup and set it as the [ldk] mnemonic
    /// config field (or the EHASH_MINT__LDK__MNEMONIC env var). It backs up
    /// on-chain funds only — channel state still requires backing up storage_dir.
    Mnemonic {
        /// Output as JSON instead of human-readable text.
        #[arg(long)]
        json: bool,
    },
}

impl CliArgs {
    /// Parse command line arguments
    pub fn parse_args() -> Self {
        Self::parse()
    }

    /// Get the working directory, defaulting to current directory
    pub fn get_work_dir(&self) -> PathBuf {
        self.work_dir
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }
}
