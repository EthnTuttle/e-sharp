//! ehash-cli: CLI for managing ehash wallets and interacting with mints.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

use ehash_cli::client::{MintClient, QuoteState};
use ehash_cli::config::{get_mint_url, load_config, save_config};
use ehash_cli::wallet::{load_wallet, save_wallet, wallet_exists, Wallet};
use ehash_cli::{config, wallet};

#[derive(Parser)]
#[command(name = "ehash")]
#[command(about = "CLI for managing ehash wallets and interacting with mints")]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Wallet key management commands.
    Wallet {
        #[command(subcommand)]
        command: WalletCommands,
    },
    /// Quote management commands.
    Quotes {
        #[command(subcommand)]
        command: QuotesCommands,
    },
    /// Configuration commands.
    Config {
        #[command(subcommand)]
        command: ConfigCommands,
    },
}

#[derive(Subcommand)]
enum WalletCommands {
    /// Initialize a new wallet with a random keypair.
    Init {
        /// Force overwrite existing wallet.
        #[arg(short, long)]
        force: bool,
    },
    /// Display wallet public key (hex and hpub format).
    Show,
    /// Import an existing secret key.
    Import {
        /// Secret key in hex format (32 bytes / 64 hex chars).
        key: String,
    },
}

#[derive(Subcommand)]
enum QuotesCommands {
    /// List quotes for the wallet's public key.
    List {
        /// Mint URL (overrides config).
        #[arg(short, long)]
        mint: Option<String>,
        /// Filter by state (all, unpaid, paid, issued).
        #[arg(short, long, default_value = "all")]
        state: String,
        /// Filter by unit (e.g., "sat", "ehash").
        #[arg(short, long)]
        unit: Option<String>,
    },
    /// Show details of a specific quote.
    Show {
        /// Quote ID.
        quote_id: String,
        /// Mint URL (overrides config).
        #[arg(short, long)]
        mint: Option<String>,
    },
}

#[derive(Subcommand)]
enum ConfigCommands {
    /// Show current configuration.
    Show,
    /// Set configuration values.
    Set {
        /// Configuration key (e.g., "mint_url").
        key: String,
        /// Configuration value.
        value: String,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize tracing only if RUST_LOG is set
    if std::env::var("RUST_LOG").is_ok() {
        tracing_subscriber::fmt::init();
    }

    let cli = Cli::parse();

    match cli.command {
        Commands::Wallet { command } => handle_wallet_command(command).await,
        Commands::Quotes { command } => handle_quotes_command(command).await,
        Commands::Config { command } => handle_config_command(command).await,
    }
}

async fn handle_wallet_command(command: WalletCommands) -> Result<()> {
    match command {
        WalletCommands::Init { force } => {
            if wallet_exists()? && !force {
                anyhow::bail!(
                    "Wallet already exists at {:?}. Use --force to overwrite.",
                    wallet::wallet_path()?
                );
            }

            let wallet = Wallet::generate();
            save_wallet(&wallet)?;

            println!("Wallet initialized successfully!");
            println!();
            println!("Public key (hex): {}", wallet.public_key_hex());
            println!("Public key (hpub): {}", wallet.public_key_hpub());
            println!();
            println!(
                "Wallet saved to: {:?}",
                wallet::wallet_path()?
            );
            println!();
            println!("IMPORTANT: Back up your wallet file! Loss of this file means loss of funds.");

            Ok(())
        }
        WalletCommands::Show => {
            if !wallet_exists()? {
                anyhow::bail!(
                    "No wallet found. Run 'ehash wallet init' to create one."
                );
            }

            let wallet = load_wallet()?;

            println!("Public key (hex):  {}", wallet.public_key_hex());
            println!("Public key (hpub): {}", wallet.public_key_hpub());

            Ok(())
        }
        WalletCommands::Import { key } => {
            // Validate the key before checking if wallet exists
            let wallet = Wallet::from_hex(&key).context("Invalid secret key format")?;

            if wallet_exists()? {
                anyhow::bail!(
                    "Wallet already exists at {:?}. Delete it first or use a different location.",
                    wallet::wallet_path()?
                );
            }

            save_wallet(&wallet)?;

            println!("Wallet imported successfully!");
            println!();
            println!("Public key (hex): {}", wallet.public_key_hex());
            println!("Public key (hpub): {}", wallet.public_key_hpub());

            Ok(())
        }
    }
}

async fn handle_quotes_command(command: QuotesCommands) -> Result<()> {
    match command {
        QuotesCommands::List { mint, state, unit } => {
            if !wallet_exists()? {
                anyhow::bail!(
                    "No wallet found. Run 'ehash wallet init' to create one."
                );
            }

            let wallet = load_wallet()?;
            let mint_url = get_mint_url(mint.as_deref())?;

            let state = QuoteState::from_str(&state)
                .context("Invalid state. Valid values: all, unpaid, paid, issued")?;

            let client = MintClient::new(&mint_url);

            println!("Querying quotes from {}...", mint_url);
            println!("Pubkey: {}", wallet.public_key_hpub());
            println!();

            let quotes = client
                .query_quotes_by_pubkey(&wallet, unit.as_deref(), state)
                .await?;

            if quotes.is_empty() {
                println!("No quotes found.");
                return Ok(());
            }

            println!(
                "{:<36} {:>12} {:>8} {:>10}",
                "QUOTE ID", "AMOUNT", "UNIT", "STATE"
            );
            println!("{}", "-".repeat(70));

            for quote in &quotes {
                println!(
                    "{:<36} {:>12} {:>8} {:>10}",
                    quote.quote, quote.amount, quote.unit, quote.state
                );
            }

            println!();
            println!("Total: {} quote(s)", quotes.len());

            Ok(())
        }
        QuotesCommands::Show { quote_id, mint } => {
            let mint_url = get_mint_url(mint.as_deref())?;
            let client = MintClient::new(&mint_url);

            let quote = client.get_quote(&quote_id).await?;

            println!("Quote Details");
            println!("{}", "-".repeat(50));
            println!("ID:          {}", quote.quote);
            println!("Amount:      {}", quote.amount);
            println!("Unit:        {}", quote.unit);
            println!("State:       {}", quote.state);

            if let Some(expiry) = quote.expiry {
                println!("Expiry:      {}", expiry);
            }

            if let Some(created_at) = quote.created_at {
                println!("Created:     {}", created_at);
            }

            if let Some(desc) = &quote.description {
                println!("Description: {}", desc);
            }

            if let Some(request) = &quote.request {
                println!("Request:     {}", request);
            }

            Ok(())
        }
    }
}

async fn handle_config_command(command: ConfigCommands) -> Result<()> {
    match command {
        ConfigCommands::Show => {
            let config = load_config()?;
            let path = config::config_path()?;

            println!("Configuration");
            println!("{}", "-".repeat(50));
            println!("mint_url = \"{}\"", config.mint_url);
            println!();

            if path.exists() {
                println!("Config file: {:?}", path);
            } else {
                println!("Config file: (using defaults, no file created yet)");
            }

            Ok(())
        }
        ConfigCommands::Set { key, value } => {
            let mut config = load_config()?;

            match key.as_str() {
                "mint_url" => {
                    config.mint_url = value.clone();
                    println!("Set mint_url = \"{}\"", value);
                }
                _ => {
                    anyhow::bail!("Unknown config key: '{}'. Valid keys: mint_url", key);
                }
            }

            save_config(&config)?;
            println!("Configuration saved to {:?}", config::config_path()?);

            Ok(())
        }
    }
}
