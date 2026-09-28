//! ehash-cli: CLI for managing ehash wallets and interacting with mints.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

use ehash_cli::client::{MintClient, QuoteState};
use ehash_cli::config::{get_mint_url, load_config, save_config};
use ehash_cli::melt::{calculate_meltable_balance, format_blocks_remaining, list_meltable_keysets};
use ehash_cli::mint::{token_store_path, MintRedeemer, TokenStore};
use ehash_cli::wallet::{
    load_wallet_from, save_wallet_to, save_wallet_to_overwrite, wallet_exists_at, Wallet,
};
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
    /// Melt tokens to convert ehash to sats via Lightning.
    Melt {
        #[command(subcommand)]
        command: MeltCommands,
    },
    /// Show token balance.
    Balance,
    /// Configuration commands.
    Config {
        #[command(subcommand)]
        command: ConfigCommands,
    },
    /// Send tokens to another wallet.
    Send {
        /// Amount of ehash to send.
        amount: u64,
        /// Optional memo to include with token.
        #[arg(short = 'n', long)]
        memo: Option<String>,
        /// Mint URL (overrides config/auto-detected).
        #[arg(short, long)]
        mint: Option<String>,
        /// Unit to send (`ehash-t2`, `t2` or `2`). Required when the wallet
        /// holds more than one unit; a token carries a single unit.
        #[arg(short, long, visible_alias = "tranche")]
        unit: Option<String>,
    },
    /// Receive tokens from a Cashu token string.
    Receive {
        /// Cashu token string (cashuA... or cashuB...).
        token: String,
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

#[derive(Subcommand)]
enum MeltCommands {
    /// List keysets available for melting (in Melting state).
    List {
        /// Mint URL (overrides config).
        #[arg(short, long)]
        mint: Option<String>,
    },
    /// Preview melt: calculate how many sats you'd receive.
    Preview {
        /// Amount of ehash tokens to melt.
        amount: u64,
        /// Mint URL (overrides config).
        #[arg(short, long)]
        mint: Option<String>,
        /// Specific keyset ID (defaults to first meltable keyset).
        #[arg(short, long)]
        keyset: Option<String>,
    },
    /// Execute melt: pay a Lightning invoice using ehash tokens.
    Pay {
        /// Lightning invoice (bolt11).
        bolt11: String,
        /// Mint URL (overrides config).
        #[arg(short, long)]
        mint: Option<String>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize tracing only if RUST_LOG is set
    if std::env::var("RUST_LOG").is_ok() {
        tracing_subscriber::fmt::init();
    }

    eprintln!("WARNING: THIS IS ALPHA SOFTWARE");
    eprintln!("Provided \"AS IS\" without warranty of any kind, express or implied.");
    eprintln!("Use at your own risk — may result in loss of funds.");
    eprintln!("Not suitable for production use.");
    eprintln!();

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
        Commands::Melt { command } => handle_melt_command(command, &wallet_path).await,
        Commands::Balance => handle_balance_command(&wallet_path).await,
        Commands::Config { command } => handle_config_command(command).await,
        Commands::Send {
            amount,
            memo,
            mint,
            unit,
        } => handle_send_command(amount, memo, mint, unit, &wallet_path).await,
        Commands::Receive { token } => handle_receive_command(&token, &wallet_path).await,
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
            if force {
                // The replaced key is backed up next to the new one.
                save_wallet_to_overwrite(&wallet, wallet_path)?;
            } else {
                save_wallet_to(&wallet, wallet_path)?;
            }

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

    // Refuse to run against an unreadable store rather than replace it.
    TokenStore::load(&token_path)?;

    // Create clients
    let client = MintClient::new(&mint_url);
    let redeemer = MintRedeemer::new(&mint_url);

    println!("Connecting to mint at {}...", mint_url);

    // Finish anything an earlier run sent to the mint but did not store.
    match redeemer.recover_pending(&token_path).await {
        Ok(0) => {}
        Ok(amount) => println!(
            "Recovered {} ehash from an interrupted earlier run.",
            amount
        ),
        Err(e) => eprintln!("Warning: could not recover journaled outputs: {:#}", e),
    }

    // Collect quotes to mint
    let quotes_to_mint = if all {
        // Query all PAID quotes
        println!("Querying paid quotes for {}...", wallet.public_key_hpub());
        let quotes = client
            .query_quotes_by_pubkey(&wallet, None, QuoteState::Paid)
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

    // Each quote is minted on the active keyset of its unit (its tranche).
    let directory = redeemer
        .keyset_directory()
        .await
        .context("Failed to get the mint's keysets")?;
    let mut keys_by_keyset = std::collections::HashMap::new();

    // Mint each quote
    let mut total_minted = 0u64;
    let mut success_count = 0;
    let mut fail_count = 0;

    for quote in &quotes_to_mint {
        println!();
        println!("Minting quote {} ({})...", quote.quote, quote.unit);

        let Some(keyset_id) = directory.active_keyset(&quote.unit) else {
            fail_count += 1;
            eprintln!("  Failed: no active keyset for unit {}", quote.unit);
            continue;
        };
        if let std::collections::hash_map::Entry::Vacant(slot) = keys_by_keyset.entry(keyset_id) {
            let keys = redeemer
                .get_keyset_keys(&keyset_id)
                .await
                .with_context(|| format!("Failed to get keys for keyset {keyset_id}"))?;
            slot.insert(keys);
        }
        let keys = &keys_by_keyset[&keyset_id];

        // Each quote's proofs are journaled and saved before the next one.
        match redeemer
            .mint_tokens_journaled(quote, keyset_id, keys, &wallet, &token_path)
            .await
        {
            Ok(proofs) => {
                let amount: u64 = proofs.iter().map(|p| u64::from(p.amount)).sum();
                total_minted += amount;
                success_count += 1;
                println!("  Minted {} ehash ({} proofs)", amount, proofs.len());
            }
            Err(e) => {
                fail_count += 1;
                eprintln!("  Failed: {:#}", e);
            }
        }
    }

    let token_store = TokenStore::load(&token_path)?;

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

    // Show balance by mint, then per unit and keyset state when the mint
    // is reachable
    let by_mint = token_store.balance_by_mint();
    for (mint_url, balance) in &by_mint {
        println!("{}: {} ehash", mint_url, balance);
        if let Err(e) = print_unit_balances(&token_store, mint_url).await {
            println!("  (per-unit breakdown unavailable: {:#})", e);
        }
    }
    println!();
    println!(
        "Total: {} ehash ({} proofs)",
        token_store.balance(),
        token_store.proofs.len()
    );
    println!();
    println!("Token store: {:?}", token_path);

    Ok(())
}

/// Prints one mint's balance per unit, with the tier label and the
/// lifecycle state of each keyset holding proofs.
async fn print_unit_balances(token_store: &TokenStore, mint_url: &str) -> Result<()> {
    let client = MintClient::new(mint_url);
    let directory = ehash_cli::units::KeysetDirectory::fetch(client.client(), mint_url).await?;
    let lifecycle = client.get_keysets_lifecycle().await.unwrap_or_default();
    let tiers: std::collections::HashMap<usize, String> = client
        .get_tranches()
        .await
        .map(|t| {
            t.tranches
                .into_iter()
                .map(|e| (e.index, e.display.tier_label))
                .collect()
        })
        .unwrap_or_default();

    let proofs: Vec<_> = token_store
        .proofs
        .iter()
        .filter(|p| p.mint_url == mint_url)
        .collect();
    let balances = directory.unit_balances(proofs.iter().copied());
    for (unit, balance) in &balances {
        let tier = ehash_cli::units::tranche_index_of(unit)
            .and_then(|i| tiers.get(&i).cloned())
            .unwrap_or_else(|| match ehash_cli::units::ehash_unit_kind(unit) {
                Some(ehash_cli::units::UnitKind::Legacy) => "legacy, melt only".to_string(),
                _ => String::new(),
            });
        println!(
            "  {:<10} {:<18} {:>10} ehash ({} splittable)",
            unit, tier, balance.total, balance.active
        );
        // Per keyset of this unit, with its lifecycle state
        let mut by_keyset: std::collections::BTreeMap<&str, u64> = Default::default();
        for p in proofs.iter().filter(|p| {
            directory
                .unit_of(&p.keyset_id)
                .unwrap_or(ehash_cli::units::UNKNOWN_UNIT)
                == unit
        }) {
            *by_keyset.entry(p.keyset_id.as_str()).or_default() += p.amount;
        }
        for (keyset_id, amount) in by_keyset {
            let state = lifecycle
                .iter()
                .find(|k| k.keyset_id == keyset_id)
                .map(|k| k.state.as_str())
                .unwrap_or("-");
            println!("    {} {:<12} {:>10} ehash", keyset_id, state, amount);
        }
    }
    Ok(())
}

async fn handle_melt_command(command: MeltCommands, wallet_path: &PathBuf) -> Result<()> {
    match command {
        MeltCommands::List { mint } => {
            let mint_url = get_mint_url(mint.as_deref())?;
            let client = MintClient::new(&mint_url);

            println!("Querying keyset lifecycle from {}...", mint_url);
            println!();

            let keysets = client
                .get_keysets_lifecycle()
                .await
                .context("Failed to get keyset lifecycle")?;

            let meltable = list_meltable_keysets(&keysets);

            if meltable.is_empty() {
                println!("No keysets currently in Melting state.");
                println!();
                println!("Keysets enter Melting state after a block is found and");
                println!("100 confirmations have passed (coinbase maturity).");
                return Ok(());
            }

            println!(
                "{:<20} {:<10} {:>15} {:>15} {:>12} {:>12}",
                "KEYSET ID", "UNIT", "RATIO", "REMAINING", "MIN SATS", "EXPIRES"
            );
            println!("{}", "-".repeat(91));

            for keyset in &meltable {
                if let Some(ref melt_info) = keyset.melt_info {
                    println!(
                        "{:<20} {:<10} {:>15.8} {:>12} sat {:>12} {:>12}",
                        &keyset.keyset_id[..20.min(keyset.keyset_id.len())],
                        keyset.unit,
                        melt_info.ehash_to_sat_ratio,
                        melt_info.remaining_sats,
                        melt_info.min_melt_sats,
                        format!("block {}", melt_info.expires_at_height)
                    );
                }
            }

            println!();
            println!("Total meltable keysets: {}", meltable.len());

            Ok(())
        }

        MeltCommands::Preview {
            amount,
            mint,
            keyset,
        } => {
            let mint_url = get_mint_url(mint.as_deref())?;
            let client = MintClient::new(&mint_url);

            // Get keysets to find meltable one
            let keysets = client
                .get_keysets_lifecycle()
                .await
                .context("Failed to get keyset lifecycle")?;

            let meltable = list_meltable_keysets(&keysets);
            if meltable.is_empty() {
                anyhow::bail!("No keysets currently in Melting state");
            }

            // Find the target keyset
            let target_keyset = if let Some(ref kid) = keyset {
                meltable
                    .iter()
                    .find(|k| k.keyset_id == *kid)
                    .ok_or_else(|| anyhow::anyhow!("Keyset {} not in Melting state", kid))?
            } else {
                meltable[0]
            };

            // Get preview from mint
            let preview = client
                .melt_preview(&target_keyset.keyset_id, amount)
                .await
                .context("Failed to get melt preview")?;

            println!("Melt Preview");
            println!("{}", "-".repeat(50));
            println!("Keyset:     {}", preview.keyset_id);
            println!("Ehash in:   {} ehash", preview.ehash_amount);
            println!("Sats out:   {} sat", preview.sat_amount);
            println!("Ratio:      {} sat/ehash", preview.ehash_to_sat_ratio);
            println!("Allowed:    {}", if preview.allowed { "yes" } else { "NO" });

            if let Some(reason) = &preview.reason {
                println!("Reason:     {}", reason);
            }

            Ok(())
        }

        MeltCommands::Pay { bolt11, mint } => {
            if !wallet_exists_at(wallet_path) {
                anyhow::bail!(
                    "No wallet found at {:?}. Run 'ehash wallet init' to create one.",
                    wallet_path
                );
            }

            let _wallet = load_wallet_from(wallet_path)?;
            let mint_url = get_mint_url(mint.as_deref())?;
            let token_path = token_store_path(wallet_path);
            let token_store = TokenStore::load(&token_path)?;

            // Parse the bolt11 invoice to get the amount
            let invoice_amount_sats = parse_bolt11_amount(&bolt11)?;

            println!("Melt Request");
            println!("{}", "-".repeat(50));
            println!("Invoice:    {}...", &bolt11[..50.min(bolt11.len())]);
            println!("Amount:     {} sats", invoice_amount_sats);
            println!();

            // Get meltable keysets
            let client = MintClient::new(&mint_url);
            let keysets = client
                .get_keysets_lifecycle()
                .await
                .context("Failed to get keyset lifecycle")?;

            let meltable = list_meltable_keysets(&keysets);
            if meltable.is_empty() {
                anyhow::bail!("No keysets currently in Melting state");
            }

            // Find keyset with enough balance
            let mut target_keyset = None;
            let mut ehash_needed = 0u64;

            for keyset in &meltable {
                if let Some(ref melt_info) = keyset.melt_info {
                    let balance = calculate_meltable_balance(&token_store, &keyset.keyset_id);
                    let sat_value = (balance as f64 * melt_info.ehash_to_sat_ratio) as u64;

                    if sat_value >= invoice_amount_sats {
                        // Calculate ehash needed for this invoice
                        ehash_needed = (invoice_amount_sats as f64 / melt_info.ehash_to_sat_ratio)
                            .ceil() as u64;
                        target_keyset = Some(keyset);
                        break;
                    }
                }
            }

            let keyset = target_keyset.ok_or_else(|| {
                anyhow::anyhow!(
                    "Insufficient meltable balance. Need {} sats worth of ehash from a Melting keyset.",
                    invoice_amount_sats
                )
            })?;

            println!("Using keyset: {} ({})", keyset.keyset_id, keyset.unit);
            println!("Ehash needed: {} ehash", ehash_needed);
            println!();

            // Step 1: Select proofs for exact amount
            let (proof_indices, overage) =
                ehash_cli::select_proofs_for_amount(&token_store, &keyset.keyset_id, ehash_needed)?;

            if overage > 0 {
                anyhow::bail!(
                    "Cannot select exact amount. Would overpay by {} ehash. \
                     Change handling not implemented - please use smaller denominations.",
                    overage
                );
            }

            let proofs_for_melt: Vec<_> = proof_indices
                .iter()
                .map(|&i| ehash_cli::stored_proof_to_melt(&token_store.proofs[i]))
                .collect();

            println!("Selected {} proofs for melt", proofs_for_melt.len());

            // Step 2: Create melt quote
            println!("Creating melt quote...");
            let quote = client
                .create_melt_quote_in_unit(&keyset.keyset_id, &keyset.unit, ehash_needed, &bolt11)
                .await
                .context("Failed to create melt quote")?;

            println!("Quote ID:    {}", quote.quote);
            println!("Amount:      {} ehash", quote.amount);
            println!("Fee reserve: {} ehash", quote.fee_reserve);
            println!("State:       {}", quote.state);
            println!();

            // Step 3: Execute melt
            println!("Executing melt...");
            let result = client
                .execute_melt(&quote.quote, proofs_for_melt)
                .await
                .context("Failed to execute melt")?;

            println!();
            println!("Melt Result");
            println!("{}", "-".repeat(50));
            println!("State:    {}", result.state);
            println!("Amount:   {} ehash melted", result.amount);
            if let Some(preimage) = &result.payment_preimage {
                println!("Preimage: {}", preimage);
            }

            // Step 4: Remove spent proofs from token store (by secret, under
            // the store lock, so concurrent writers are not overwritten)
            let spent: Vec<String> = proof_indices
                .iter()
                .map(|&i| token_store.proofs[i].secret.clone())
                .collect();
            let token_store = TokenStore::with_locked(&token_path, |s| {
                s.remove_proofs(&spent);
                Ok(s.clone())
            })
            .context("Melt paid, but failed to remove the spent proofs from the token store")?;

            println!();
            println!("Token balance: {} ehash", token_store.balance());
            println!("Tokens saved to: {:?}", token_path);

            Ok(())
        }
    }
}

/// Parse bolt11 invoice to extract amount in sats
fn parse_bolt11_amount(bolt11: &str) -> Result<u64> {
    // Simple parsing - look for amount in invoice
    // Format: lnbc<amount><multiplier>... or lntb<amount><multiplier>...
    // Multipliers: m=milli, u=micro, n=nano, p=pico

    let lower = bolt11.to_lowercase();
    let prefix_end = if lower.starts_with("lnbc") {
        4
    } else if lower.starts_with("lntb") || lower.starts_with("lnts") || lower.starts_with("lnbcrt")
    {
        if lower.starts_with("lnbcrt") {
            6
        } else {
            4
        }
    } else {
        anyhow::bail!("Invalid bolt11 invoice prefix");
    };

    // Find where the amount ends (at first non-digit after prefix)
    let rest = &lower[prefix_end..];
    let mut amount_str = String::new();
    let mut multiplier = 1u64;

    for (i, c) in rest.chars().enumerate() {
        if c.is_ascii_digit() {
            amount_str.push(c);
        } else {
            // Check for multiplier
            multiplier = match c {
                'm' => 100_000, // milli-BTC = 100,000 sats
                'u' => 100,     // micro-BTC = 100 sats
                'n' => 1,       // nano-BTC / 10 = 0.1 sat (round up)
                'p' => 1,       // pico-BTC / 10000 (minimum 1 sat)
                _ if i == 0 => {
                    // Amountless invoice
                    anyhow::bail!("Amountless invoices not supported. Please provide an invoice with an amount.");
                }
                _ => break,
            };
            break;
        }
    }

    if amount_str.is_empty() {
        anyhow::bail!("Could not parse amount from invoice");
    }

    let base_amount: u64 = amount_str.parse().context("Invalid amount in invoice")?;

    // For nano and pico, we need special handling
    let sats = if multiplier == 1 && rest.contains('n') {
        // nano-BTC: divide by 10, round up
        (base_amount + 9) / 10
    } else if multiplier == 1 && rest.contains('p') {
        // pico-BTC: divide by 10000, round up
        (base_amount + 9999) / 10000
    } else {
        base_amount * multiplier
    };

    Ok(sats.max(1))
}

async fn handle_send_command(
    amount: u64,
    memo: Option<String>,
    mint: Option<String>,
    unit: Option<String>,
    wallet_path: &PathBuf,
) -> Result<()> {
    if !wallet_exists_at(wallet_path) {
        anyhow::bail!(
            "No wallet found at {:?}. Run 'ehash wallet init' to create one.",
            wallet_path
        );
    }

    let token_path = token_store_path(wallet_path);
    if !token_path.exists() {
        anyhow::bail!(
            "No tokens found at {:?}. Mint some tokens first with 'ehash mint --all'.",
            token_path
        );
    }

    println!("Sending {} ehash...", amount);

    let token =
        ehash_cli::send::execute(wallet_path, amount, memo, mint.as_deref(), unit.as_deref())
            .await?;

    // Load updated balance
    let store = TokenStore::load(&token_path)?;

    println!();
    println!("Token created successfully!");
    println!();
    println!("{}", token);
    println!();
    println!("Remaining balance: {} ehash", store.balance());

    Ok(())
}

async fn handle_receive_command(token: &str, wallet_path: &PathBuf) -> Result<()> {
    if !wallet_exists_at(wallet_path) {
        anyhow::bail!(
            "No wallet found at {:?}. Run 'ehash wallet init' to create one.",
            wallet_path
        );
    }

    println!("Receiving token...");

    let amount = ehash_cli::receive::execute(wallet_path, token).await?;

    // Load updated balance
    let token_path = token_store_path(wallet_path);
    let store = TokenStore::load(&token_path)?;

    println!();
    println!("Received {} ehash successfully!", amount);
    println!();
    println!("New balance: {} ehash", store.balance());

    Ok(())
}
