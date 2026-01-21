//! Command-line argument parsing for ehash-mint.

use clap::Parser;
use std::path::PathBuf;

/// Ehash Mint - Issues ecash tokens for mining shares
#[derive(Parser, Debug)]
#[command(name = "ehash-mint")]
#[command(author, version, about, long_about = None)]
pub struct CliArgs {
    /// Path to the configuration file
    #[arg(short, long, default_value = "config.toml")]
    pub config: PathBuf,

    /// Working directory for data storage
    #[arg(short, long)]
    pub work_dir: Option<PathBuf>,

    /// Log level (trace, debug, info, warn, error)
    #[arg(long, default_value = "info")]
    pub log_level: String,

    /// Output logs as JSON
    #[arg(long, default_value = "false")]
    pub log_json: bool,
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
