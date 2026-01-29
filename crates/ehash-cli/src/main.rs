//! ehash-cli: CLI for managing ehash wallets and interacting with mints.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

use ehash_cli::client::{MintClient, QuoteState};
use ehash_cli::config::{get_mint_url, load_config, save_config};
use ehash_cli::mint::{token_store_path, MintRedeemer, StoredProof, TokenStore};
use ehash_cli::wallet::{load_wallet_from, save_wallet_to, wallet_exists_at, Wallet};
use ehash_cli::{config, wallet};

/// Get the wallet path from CLI args, env var, or default.
fn get_wallet_path(cli_path: Option<&PathBuf>) -> Result<PathBuf> {
    if let Some(path) = cli_path {
        return Ok(path.clone());
    }

    if let Ok(env_path) = std::env::var("EHASH_WALLET_PATH") {
        return Ok(PathBuf::from(env_path));
    }

    wallet::wallet_path()
}

#[derive(Parser)]
#[command(name = "ehash")]
#[command(about = "CLI for managing ehash wallets and interacting with mints")]
#[command(version)]
struct Cli {
    /// Path to wallet file (default: ~/.ehash/wallet.json, or EHASH_WALLET_PATH env var)
    #[arg(long, global = true, env = "EHASH_WALLET_PATH")]
    wallet_path: Option<PathBuf>,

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
    /// Mint tokens from paid quotes.
    Mint {
        /// Mint URL (overrides config).
        #[arg(short, long)]
        mint: Option<String>,
        /// Mint all paid quotes (instead of specifying a quote ID).
        #[arg(long)]
        all: bool,
        /// Specific quote ID to mint.
        quote_id: Option<String>,
    },
    /// Show token balance.
    Balance,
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
    let wallet_path = get_wallet_path(cli.wallet_path.as_ref())?;

    match cli.command {
        Commands::Wallet { command } => handle_wallet_command(command, &wallet_path).await,
        Commands::Quotes { command } => handle_quotes_command(command, &wallet_path).await,
        Commands::Mint {
            mint,
            all,
            quote_id,
        } => handle_mint_command(mint, all, quote_id, &wallet_path).await,
        Commands::Balance => handle_balance_command(&wallet_path).await,
        Commands::Config { command } => handle_config_command(command).await,
    }
}

async fn handle_wallet_command(command: WalletCommands, wallet_path: &PathBuf) -> Result<()> {
    match command {
        WalletCommands::Init { force } => {
            if wallet_exists_at(wallet_path) && !force {
                anyhow::bail!(
                    "Wallet already exists at {:?}. Use --force to overwrite.",
                    wallet_path
                );
            }

            let wallet = Wallet::generate();
            save_wallet_to(&wallet, wallet_path)?;

            println!("Wallet initialized successfully!");
            println!();
            println!("Public key (hex): {}", wallet.public_key_hex());
            println!("Public key (hpub): {}", wallet.public_key_hpub());
            println!();
            println!("Wallet saved to: {:?}", wallet_path);
            println!();
            println!("IMPORTANT: Back up your wallet file! Loss of this file means loss of funds.");

            Ok(())
        }
        WalletCommands::Show => {
            if !wallet_exists_at(wallet_path) {
                anyhow::bail!(
                    "No wallet found at {:?}. Run 'ehash wallet init' to create one.",
                    wallet_path
                );
            }

            let wallet = load_wallet_from(wallet_path)?;

            println!("Wallet path:       {:?}", wallet_path);
            println!("Public key (hex):  {}", wallet.public_key_hex());
            println!("Public key (hpub): {}", wallet.public_key_hpub());

            Ok(())
        }
        WalletCommands::Import { key } => {
            // Validate the key before checking if wallet exists
            let wallet = Wallet::from_hex(&key).context("Invalid secret key format")?;

            if wallet_exists_at(wallet_path) {
                anyhow::bail!(
                    "Wallet already exists at {:?}. Delete it first or use a different location.",
                    wallet_path
                );
            }

            save_wallet_to(&wallet, wallet_path)?;

            println!("Wallet imported successfully!");
            println!();
            println!("Public key (hex): {}", wallet.public_key_hex());
            println!("Public key (hpub): {}", wallet.public_key_hpub());

            Ok(())
        }
    }
}

async fn handle_quotes_command(command: QuotesCommands, wallet_path: &PathBuf) -> Result<()> {
    match command {
        QuotesCommands::List { mint, state, unit } => {
            if !wallet_exists_at(wallet_path) {
                anyhow::bail!(
                    "No wallet found at {:?}. Run 'ehash wallet init' to create one.",
                    wallet_path
                );
            }

            let wallet = load_wallet_from(wallet_path)?;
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

async fn handle_mint_command(
    mint: Option<String>,
    all: bool,
    quote_id: Option<String>,
    wallet_path: &PathBuf,
) -> Result<()> {
    if !wallet_exists_at(wallet_path) {
        anyhow::bail!(
            "No wallet found at {:?}. Run 'ehash wallet init' to create one.",
            wallet_path
        );
    }

    // Validate arguments
    if !all && quote_id.is_none() {
        anyhow::bail!("Either --all or a quote ID must be specified.\n\nUsage:\n  ehash mint <QUOTE_ID>   # Mint a specific quote\n  ehash mint --all        # Mint all paid quotes");
    }

    if all && quote_id.is_some() {
        anyhow::bail!("Cannot specify both --all and a quote ID");
    }

    let wallet = load_wallet_from(wallet_path)?;
    let mint_url = get_mint_url(mint.as_deref())?;
    let token_path = token_store_path(wallet_path);

    // Load existing token store
    let mut token_store = TokenStore::load(&token_path)?;

    // Create clients
    let client = MintClient::new(&mint_url);
    let redeemer = MintRedeemer::new(&mint_url);

    // Get keyset info upfront
    println!("Connecting to mint at {}...", mint_url);
    let keyset_id = redeemer
        .get_ehash_keyset_id()
        .await
        .context("Failed to get ehash keyset")?;
    let keys = redeemer
        .get_keyset_keys(&keyset_id)
        .await
        .context("Failed to get keyset keys")?;

    // Collect quotes to mint
    let quotes_to_mint = if all {
        // Query all PAID quotes
        println!("Querying paid quotes for {}...", wallet.public_key_hpub());
        let quotes = client
            .query_quotes_by_pubkey(&wallet, Some("ehash"), QuoteState::Paid)
            .await?;

        if quotes.is_empty() {
            println!("No paid quotes found to mint.");
            return Ok(());
        }

        println!("Found {} paid quote(s) to mint.", quotes.len());
        quotes
    } else {
        // Get specific quote
        let qid = quote_id.unwrap();
        let detail = client.get_quote(&qid).await?;

        if detail.state != "PAID" {
            anyhow::bail!(
                "Quote {} is {} (must be PAID to mint tokens)",
                qid,
                detail.state
            );
        }

        // Convert to Quote type
        vec![ehash_cli::client::Quote {
            quote: detail.quote,
            amount: detail.amount,
            unit: detail.unit,
            state: detail.state,
            expiry: detail.expiry,
            created_at: detail.created_at,
            description: detail.description,
        }]
    };

    // Mint each quote
    let mut total_minted = 0u64;
    let mut success_count = 0;
    let mut fail_count = 0;

    for quote in &quotes_to_mint {
        println!();
        println!("Minting quote {}...", quote.quote);

        match redeemer.mint_tokens(quote, keyset_id, &keys, &wallet).await {
            Ok(proofs) => {
                let amount: u64 = proofs.iter().map(|p| u64::from(p.amount)).sum();
                total_minted += amount;
                success_count += 1;

                // Convert to stored proofs
                let stored: Vec<StoredProof> = proofs
                    .iter()
                    .map(|p| StoredProof::from_proof(p, &mint_url))
                    .collect();

                token_store.add_proofs(stored);

                println!("  Minted {} ehash ({} proofs)", amount, proofs.len());
            }
            Err(e) => {
                fail_count += 1;
                eprintln!("  Failed: {}", e);
            }
        }
    }

    // Save token store
    token_store.save(&token_path)?;

    // Summary
    println!();
    println!("{}", "=".repeat(50));
    println!("Minting complete!");
    println!("  Successful: {} quote(s)", success_count);
    if fail_count > 0 {
        println!("  Failed:     {} quote(s)", fail_count);
    }
    println!("  Total minted: {} ehash", total_minted);
    println!();
    println!("Token balance: {} ehash", token_store.balance());
    println!("Tokens saved to: {:?}", token_path);

    Ok(())
}

async fn handle_balance_command(wallet_path: &PathBuf) -> Result<()> {
    let token_path = token_store_path(wallet_path);
    let token_store = TokenStore::load(&token_path)?;

    println!("Token Balance");
    println!("{}", "-".repeat(50));

    if token_store.proofs.is_empty() {
        println!("No tokens found.");
        println!();
        println!("Token store: {:?}", token_path);
        return Ok(());
    }

    // Show balance by mint
    let by_mint = token_store.balance_by_mint();
    for (mint_url, balance) in &by_mint {
        println!("{}: {} ehash", mint_url, balance);
    }

    println!();
    println!("Total: {} ehash ({} proofs)", token_store.balance(), token_store.proofs.len());
    println!();
    println!("Token store: {:?}", token_path);

    Ok(())
}
