//! Test helper utilities.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use ehash_cli::{KeysetLifecycleInfo, MintClient, MintRedeemer, QuoteState, StoredProof, TokenStore, Wallet};
use ehash_core::EhashPubkey;
use ehash_dev::config::DevConfig;
use tokio::process::{Child, Command};
use tokio::time::sleep;
use tracing::{debug, info};

/// Wait for the mint HTTP API to be ready.
pub async fn wait_for_mint_api(base_url: &str, timeout: Duration) -> Result<()> {
    let start = std::time::Instant::now();
    let client = reqwest::Client::new();
    let url = format!("{}/v1/info", base_url);

    while start.elapsed() < timeout {
        match client.get(&url).send().await {
            Ok(response) if response.status().is_success() => {
                info!("Mint API at {} is ready", base_url);
                return Ok(());
            }
            _ => {
                sleep(Duration::from_millis(500)).await;
            }
        }
    }

    anyhow::bail!("Timeout waiting for mint API at {}", base_url);
}

/// Open `<logs_dir>/mujina-<worker>.log` for a miner's stdout and stderr.
///
/// Nothing reads a piped miner's output, so a pipe would fill and stall it.
fn mujina_log(config: &DevConfig, worker_name: &str) -> Result<std::fs::File> {
    let dir = config.logs_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("mujina-{worker_name}.log"));
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("open {}", path.display()))
}

/// Start the mujina miner process.
pub async fn start_mujina(
    config: &DevConfig,
    hpub: &str,
    worker_name: &str,
) -> Result<Child> {
    let translator_url = format!("stratum+tcp://127.0.0.1:{}", config.translator.port);
    let username = format!("{}.{}", hpub, worker_name);

    info!(
        "Starting mujina miner: {} threads, {} shares/min, user={}",
        config.mujina.threads, config.mujina.forced_rate, username
    );

    // mujina-minerd uses environment variables (not CLI args) for configuration:
    // - MUJINA_POOL_URL: stratum pool URL
    // - MUJINA_POOL_USER: username (hpub.worker_name)
    // - MUJINA_POOL_PASS: password
    // - MUJINA_POOL_FORCED_RATE: shares per minute
    // - MUJINA_CPUMINER_THREADS: CPU thread count
    // - MUJINA_API_LISTEN: API server listen addr (use 127.0.0.1:0 to avoid port conflicts)
    let log = mujina_log(config, worker_name)?;
    let child = Command::new(&config.mujina.bin)
        .env("MUJINA_POOL_URL", &translator_url)
        .env("MUJINA_POOL_USER", &username)
        .env("MUJINA_POOL_PASS", "x")
        .env("MUJINA_POOL_FORCED_RATE", config.mujina.forced_rate.to_string())
        .env("MUJINA_CPUMINER_THREADS", config.mujina.threads.to_string())
        .env("MUJINA_API_LISTEN", "127.0.0.1:0")
        .stdout(log.try_clone()?)
        .stderr(log)
        .kill_on_drop(true)
        .spawn()
        .context("Failed to start mujina miner")?;

    info!("Mujina miner started with PID {:?}", child.id());
    Ok(child)
}

/// Start the mujina miner doing actual CPU PoW (no MUJINA_POOL_FORCED_RATE).
///
/// Use this in solo-mining tests where the miner must find a block that meets
/// network difficulty (regtest difficulty is 1, so blocks are found in < 1 s).
pub async fn start_mujina_cpu(
    config: &DevConfig,
    hpub: &str,
    worker_name: &str,
) -> Result<Child> {
    let translator_url = format!("stratum+tcp://127.0.0.1:{}", config.translator.port);
    let username = format!("{}.{}", hpub, worker_name);

    info!(
        "Starting mujina CPU miner: {} threads, real PoW, user={}",
        config.mujina.threads, username
    );

    let log = mujina_log(config, worker_name)?;
    let child = Command::new(&config.mujina.bin)
        .env("MUJINA_POOL_URL", &translator_url)
        .env("MUJINA_POOL_USER", &username)
        .env("MUJINA_POOL_PASS", "x")
        // No MUJINA_POOL_FORCED_RATE — mujina does actual PoW
        .env("MUJINA_CPUMINER_THREADS", config.mujina.threads.to_string())
        .env("MUJINA_API_LISTEN", "127.0.0.1:0")
        .stdout(log.try_clone()?)
        .stderr(log)
        .kill_on_drop(true)
        .spawn()
        .context("Failed to start mujina CPU miner")?;

    info!("Mujina CPU miner started with PID {:?}", child.id());
    Ok(child)
}

/// Query quotes for a wallet and wait for at least `min_quotes` to appear.
pub async fn wait_for_quotes(
    mint_url: &str,
    wallet: &Wallet,
    min_quotes: usize,
    timeout: Duration,
) -> Result<Vec<ehash_cli::Quote>> {
    let start = std::time::Instant::now();
    let client = MintClient::new(mint_url);

    while start.elapsed() < timeout {
        match client
            .query_quotes_by_pubkey(wallet, None, QuoteState::Paid)
            .await
        {
            Ok(quotes) => {
                debug!("Found {} quotes", quotes.len());
                if quotes.len() >= min_quotes {
                    info!("Found {} quotes (>= {} required)", quotes.len(), min_quotes);
                    return Ok(quotes);
                }
            }
            Err(e) => {
                debug!("Quote query failed: {}", e);
            }
        }

        sleep(Duration::from_secs(2)).await;
    }

    anyhow::bail!(
        "Timeout waiting for {} quotes (got fewer)",
        min_quotes
    );
}

/// Wait for BOTH wallets to reach minimum quote count, then return both quote lists.
///
/// This ensures both miners run for equal duration before being stopped,
/// making the token proportionality comparison fair.
pub async fn wait_for_both_wallets(
    mint_url: &str,
    wallet1: &Wallet,
    wallet2: &Wallet,
    min_quotes_each: usize,
    timeout: Duration,
) -> Result<(Vec<ehash_cli::Quote>, Vec<ehash_cli::Quote>)> {
    let start = std::time::Instant::now();
    let client = MintClient::new(mint_url);

    while start.elapsed() < timeout {
        let (result1, result2) = tokio::join!(
            client.query_quotes_by_pubkey(wallet1, None, QuoteState::Paid),
            client.query_quotes_by_pubkey(wallet2, None, QuoteState::Paid),
        );

        let quotes1 = match result1 {
            Ok(q) => q,
            Err(e) => {
                debug!("Wallet1 quote query failed: {}", e);
                sleep(Duration::from_secs(2)).await;
                continue;
            }
        };

        let quotes2 = match result2 {
            Ok(q) => q,
            Err(e) => {
                debug!("Wallet2 quote query failed: {}", e);
                sleep(Duration::from_secs(2)).await;
                continue;
            }
        };

        let ready1 = quotes1.len() >= min_quotes_each;
        let ready2 = quotes2.len() >= min_quotes_each;

        debug!(
            "Wallet1: {}/{}, Wallet2: {}/{}",
            quotes1.len(),
            min_quotes_each,
            quotes2.len(),
            min_quotes_each
        );

        if ready1 && ready2 {
            info!(
                "Both wallets ready: wallet1={} quotes, wallet2={} quotes",
                quotes1.len(),
                quotes2.len()
            );
            return Ok((quotes1, quotes2));
        }

        sleep(Duration::from_secs(2)).await;
    }

    anyhow::bail!(
        "Timeout waiting for {} quotes each (wallet1: need {}, wallet2: need {})",
        min_quotes_each,
        min_quotes_each,
        min_quotes_each
    );
}

/// Generate a test wallet with a known seed (for reproducible tests).
pub fn test_wallet() -> Wallet {
    // Use a deterministic secret key for testing
    // This is the sha256("ehash-test-wallet")
    let secret_hex = "7a1e4e1c2f5d7c9b3a8f6e2d1c0b9a8f7e6d5c4b3a2f1e0d9c8b7a6f5e4d3c2b";
    Wallet::from_hex(secret_hex).expect("valid test secret key")
}

/// Generate a test wallet and return it along with its hpub.
pub fn test_wallet_with_hpub() -> (Wallet, String) {
    let wallet = test_wallet();
    let hpub = wallet.public_key_hpub();
    (wallet, hpub)
}

/// Generate a second deterministic test wallet (distinct from `test_wallet()`).
///
/// Secret is sha256("ehash-test-wallet-2").
pub fn test_wallet2() -> Wallet {
    let secret_hex = "11fac061d18f997d06892ee806437f45827e121c3244670617149a1814d6c517";
    Wallet::from_hex(secret_hex).expect("valid test secret key")
}

/// Generate the second test wallet and return it along with its hpub.
pub fn test_wallet2_with_hpub() -> (Wallet, String) {
    let wallet = test_wallet2();
    let hpub = wallet.public_key_hpub();
    (wallet, hpub)
}

/// Generate a test wallet and return it along with its EhashPubkey and hpub string.
pub fn create_test_wallet() -> (Wallet, EhashPubkey, String) {
    let wallet = test_wallet();
    let pubkey = EhashPubkey::from_bytes(&wallet.public_key_bytes())
        .expect("wallet pubkey is a valid compressed secp256k1 key");
    let hpub = wallet.public_key_hpub();
    (wallet, pubkey, hpub)
}

/// Initialize tracing for tests. Safe to call multiple times.
pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();
}

/// Mint tokens from all PAID quotes for the given wallet.
///
/// Returns the populated `TokenStore` and the total amount minted.
pub async fn mint_all_quotes(mint_url: &str, wallet: &Wallet) -> Result<(TokenStore, u64)> {
    let client = MintClient::new(mint_url);
    let redeemer = MintRedeemer::new(mint_url);

    let quotes = client
        .query_quotes_by_pubkey(wallet, None, QuoteState::Paid)
        .await
        .context("Failed to query PAID quotes")?;

    if quotes.is_empty() {
        return Ok((TokenStore::default(), 0));
    }

    let mut keys_by_keyset = std::collections::HashMap::new();
    let mut store = TokenStore::default();
    let mut total: u64 = 0;

    for quote in &quotes {
        // Each quote is minted on the active keyset of its unit.
        let keyset_id = redeemer
            .active_keyset_for_unit(&quote.unit)
            .await
            .with_context(|| format!("No active keyset for quote {}", quote.quote))?;
        if let std::collections::hash_map::Entry::Vacant(slot) = keys_by_keyset.entry(keyset_id) {
            let keys = redeemer
                .get_keyset_keys(&keyset_id)
                .await
                .with_context(|| format!("Failed to get keys for keyset {keyset_id}"))?;
            slot.insert(keys);
        }
        let keys = &keys_by_keyset[&keyset_id];

        let proofs = redeemer
            .mint_tokens(quote, keyset_id, keys, wallet)
            .await
            .with_context(|| format!("Failed to mint quote {}", quote.quote))?;

        let amount: u64 = proofs.iter().map(|p| u64::from(p.amount)).sum();
        let stored: Vec<StoredProof> = proofs
            .iter()
            .map(|p| StoredProof::from_proof(p, mint_url))
            .collect();

        store.add_proofs(stored);
        total += amount;
        info!(quote_id = %quote.quote, amount, "Minted quote");
    }

    info!(total, "mint_all_quotes complete");
    Ok((store, total))
}

/// The mint's tranche units (`ehash-t{i}`), in tranche order, from `/v1/tranches`.
pub async fn tranche_units(mint_url: &str) -> Result<Vec<String>> {
    let tranches = MintClient::new(mint_url)
        .get_tranches()
        .await
        .context("Failed to fetch /v1/tranches")?;
    Ok(tranches.tranches.into_iter().map(|t| t.unit).collect())
}

/// The keyset holding most of `store`'s ehash, and a store of just its proofs.
///
/// Proofs minted in different tranches are on different keysets (one unit
/// per tranche), and a melt spends proofs of one keyset only.
pub fn largest_proof_keyset(store: &TokenStore) -> Result<(String, TokenStore)> {
    let mut totals: std::collections::HashMap<&str, u64> = std::collections::HashMap::new();
    for p in &store.proofs {
        *totals.entry(p.keyset_id.as_str()).or_default() += p.amount;
    }
    let keyset_id = totals
        .into_iter()
        .max_by_key(|(id, total)| (*total, *id))
        .map(|(id, _)| id.to_string())
        .context("token store holds no proofs")?;
    let mut sub = TokenStore::default();
    sub.add_proofs(
        store
            .proofs
            .iter()
            .filter(|p| p.keyset_id == keyset_id)
            .cloned()
            .collect(),
    );
    Ok((keyset_id, sub))
}

/// Payout basis of a lifecycle keyset: its outstanding signed supply, or
/// its share-time credit from a mint that does not report supply.
pub fn payout_basis(k: &KeysetLifecycleInfo) -> u64 {
    k.outstanding_ehash.unwrap_or(k.total_issued_ehash)
}

/// Poll the mint's keyset lifecycle endpoint until a keyset in `target_state`
/// appears, in `unit` if given.
///
/// Every tranche unit rotates at once, so without a unit this can return a
/// keyset of any tranche. Among several matches, the one with the largest
/// payout basis is returned.
pub async fn wait_for_keyset_state(
    mint_url: &str,
    unit: Option<&str>,
    target_state: &str,
    timeout: Duration,
) -> Result<KeysetLifecycleInfo> {
    let start = std::time::Instant::now();
    let client = MintClient::new(mint_url);

    while start.elapsed() < timeout {
        match client.get_keysets_lifecycle().await {
            Ok(keysets) => {
                if let Some(k) = keysets
                    .into_iter()
                    .filter(|k| k.state == target_state && unit.is_none_or(|u| k.unit == u))
                    .max_by_key(payout_basis)
                {
                    info!(keyset_id = %k.keyset_id, unit = %k.unit, state = target_state, "Keyset reached target state");
                    return Ok(k);
                }
                debug!(target_state, "No keyset in target state yet");
            }
            Err(e) => {
                debug!(error = %e, "get_keysets_lifecycle failed, retrying");
            }
        }
        sleep(Duration::from_secs(2)).await;
    }

    anyhow::bail!(
        "Timeout waiting for a keyset in state '{}' (unit {:?}) at {}",
        target_state,
        unit,
        mint_url
    )
}

/// Poll until a keyset holding some of `store`'s proofs reaches `target_state`.
///
/// Rotations move every tranche keyset at once, so "some keyset reached the
/// state" can be a keyset these proofs never touched (whose payout share is
/// zero). This waits for one the proofs are actually on; among several, the
/// one with the largest payout basis is returned.
pub async fn wait_for_proof_keyset_state(
    mint_url: &str,
    store: &TokenStore,
    target_state: &str,
    timeout: Duration,
) -> Result<KeysetLifecycleInfo> {
    let proof_keysets: std::collections::HashSet<&str> =
        store.proofs.iter().map(|p| p.keyset_id.as_str()).collect();
    anyhow::ensure!(!proof_keysets.is_empty(), "token store holds no proofs");

    let start = std::time::Instant::now();
    let client = MintClient::new(mint_url);

    while start.elapsed() < timeout {
        match client.get_keysets_lifecycle().await {
            Ok(keysets) => {
                if let Some(k) = keysets
                    .into_iter()
                    .filter(|k| {
                        k.state == target_state && proof_keysets.contains(k.keyset_id.as_str())
                    })
                    .max_by_key(payout_basis)
                {
                    info!(keyset_id = %k.keyset_id, state = target_state, "Proof keyset reached target state");
                    return Ok(k);
                }
                debug!(target_state, "No proof keyset in target state yet");
            }
            Err(e) => {
                debug!(error = %e, "get_keysets_lifecycle failed, retrying");
            }
        }
        sleep(Duration::from_secs(2)).await;
    }

    anyhow::bail!(
        "Timeout waiting for a proof keyset ({:?}) in state '{}' at {}",
        proof_keysets,
        target_state,
        mint_url
    )
}

/// Poll until some keyset satisfies `pred`; among several, the one with the
/// largest payout basis is returned. `what` describes the wait in logs and
/// errors.
pub async fn wait_for_keyset_matching(
    mint_url: &str,
    what: &str,
    timeout: Duration,
    pred: impl Fn(&KeysetLifecycleInfo) -> bool,
) -> Result<KeysetLifecycleInfo> {
    let start = std::time::Instant::now();
    let client = MintClient::new(mint_url);

    while start.elapsed() < timeout {
        match client.get_keysets_lifecycle().await {
            Ok(keysets) => {
                if let Some(k) = keysets
                    .into_iter()
                    .filter(|k| pred(k))
                    .max_by_key(payout_basis)
                {
                    info!(keyset_id = %k.keyset_id, state = %k.state, what, "Found keyset");
                    return Ok(k);
                }
                debug!(what, "No matching keyset yet");
            }
            Err(e) => {
                debug!(error = %e, "get_keysets_lifecycle failed, retrying");
            }
        }
        sleep(Duration::from_secs(2)).await;
    }

    anyhow::bail!("Timeout waiting for {} at {}", what, mint_url)
}

/// Convert a lifecycle `block_hash` (internal byte order, as carried by the
/// block-found report) to the display order `bitcoin-cli` uses.
pub fn display_block_hash(internal_hex: &str) -> Result<String> {
    let mut bytes = hex::decode(internal_hex).context("block_hash is not hex")?;
    bytes.reverse();
    Ok(hex::encode(bytes))
}

/// Poll until the keyset with `keyset_id` reaches `target_state`.
pub async fn wait_for_keyset_id_state(
    mint_url: &str,
    keyset_id: &str,
    target_state: &str,
    timeout: Duration,
) -> Result<KeysetLifecycleInfo> {
    let start = std::time::Instant::now();
    let client = MintClient::new(mint_url);

    while start.elapsed() < timeout {
        match client.get_keysets_lifecycle().await {
            Ok(keysets) => {
                if let Some(k) = keysets
                    .into_iter()
                    .find(|k| k.keyset_id == keyset_id && k.state == target_state)
                {
                    info!(keyset_id, state = target_state, "Keyset reached target state");
                    return Ok(k);
                }
                debug!(keyset_id, target_state, "Keyset not yet in target state");
            }
            Err(e) => {
                debug!(error = %e, "get_keysets_lifecycle failed, retrying");
            }
        }
        sleep(Duration::from_secs(2)).await;
    }

    anyhow::bail!(
        "Timeout waiting for keyset '{}' in state '{}' at {}",
        keyset_id,
        target_state,
        mint_url
    )
}

/// Fetch the mint's BOLT12 offer string from GET /v1/info/bolt12-offer.
pub async fn get_bolt12_offer(mint_url: &str) -> Result<String> {
    let url = format!("{}/v1/info/bolt12-offer", mint_url);
    let client = reqwest::Client::new();
    let response = client
        .get(&url)
        .send()
        .await
        .context("Failed to request BOLT12 offer")?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        anyhow::bail!("BOLT12 offer endpoint returned {}: {}", status, body);
    }

    let json: serde_json::Value = response.json().await.context("Failed to parse BOLT12 offer response")?;
    let offer = json["offer"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("offer field missing in BOLT12 offer response"))?
        .to_string();

    Ok(offer)
}

/// Create a BOLT12 invoice via CLN's `lightning-cli invoice` command.
///
/// Returns the `bolt11` field from the JSON response.
/// `label` must be unique per CLN instance.
pub async fn create_cln_invoice(
    config: &DevConfig,
    amount_msats: u64,
    label: &str,
) -> Result<String> {
    use ehash_dev::services::cln::ClnService;

    let cln = ClnService::new(
        config.cln.clone(),
        config.bitcoind.clone(),
        config.data_dir.clone(),
    );

    let amount_str = amount_msats.to_string();
    let description = format!("ehash melt test: {}", label);
    let output = cln
        .run_cli(&["invoice", &amount_str, label, &description])
        .await
        .context("Failed to run lightning-cli invoice")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        anyhow::bail!("lightning-cli invoice failed: {} {}", stderr, stdout);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let result: serde_json::Value =
        serde_json::from_str(&stdout).context("Failed to parse invoice response")?;
    let bolt11 = result["bolt11"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("bolt11 not found in invoice response: {}", stdout))?
        .to_string();

    Ok(bolt11)
}

/// Create a bolt11 invoice on LND.
///
/// LDK has a direct bidirectional channel to LND, so LDK can reliably pay
/// LND invoices without gossip routing or private channel route hints.
pub async fn create_lnd_invoice(
    config: &DevConfig,
    amount_msats: u64,
    label: &str,
) -> Result<String> {
    use ehash_dev::services::lnd::LndService;

    let lnd = LndService::new(
        config.lnd.clone(),
        config.bitcoind.clone(),
        config.data_dir.clone(),
    );

    let memo = format!("ehash melt test: {}", label);
    lnd.add_invoice(amount_msats, &memo)
        .await
        .context("Failed to create LND invoice")
}

/// Pay a BOLT12 offer via CLN using `fetchinvoice` + `pay`.
///
/// Requires `config.cln.enabled = true` and a CLN channel to LDK.
pub async fn pay_bolt12_offer_via_cln(config: &DevConfig, offer: &str) -> Result<()> {
    use ehash_dev::services::cln::ClnService;

    let cln = ClnService::new(
        config.cln.clone(),
        config.bitcoind.clone(),
        config.data_dir.clone(),
    );
    // Use 1000 msat (1 sat) as the payment amount — enough to trigger keyset rotation
    cln.pay_bolt12_offer(offer, 1000)
        .await
        .context("CLN failed to pay BOLT12 offer")
}

/// Run `bitcoin-cli getbestblockhash` and return the hex string.
pub async fn get_best_block_hash(config: &DevConfig) -> Result<String> {
    let data_dir_arg = format!("-datadir={}", config.bitcoind_data_dir().to_string_lossy());
    let rpc_port_arg = format!("-rpcport={}", config.bitcoind.rpc_port);
    let rpc_user_arg = format!("-rpcuser={}", config.bitcoind.rpc_user);
    let rpc_password_arg = format!("-rpcpassword={}", config.bitcoind.rpc_password);

    let output = Command::new("bitcoin-cli")
        .args([
            "-regtest",
            &data_dir_arg,
            &rpc_port_arg,
            &rpc_user_arg,
            &rpc_password_arg,
            "getbestblockhash",
        ])
        .output()
        .await
        .context("Failed to run bitcoin-cli getbestblockhash")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("getbestblockhash failed: {}", stderr);
    }

    let hash = String::from_utf8(output.stdout)
        .context("Non-UTF8 output from bitcoin-cli")?
        .trim()
        .to_string();

    Ok(hash)
}

/// Run `bitcoin-cli invalidateblock <hash>` to trigger a reorg on regtest.
pub async fn invalidate_block(config: &DevConfig, block_hash: &str) -> Result<()> {
    let data_dir_arg = format!("-datadir={}", config.bitcoind_data_dir().to_string_lossy());
    let rpc_port_arg = format!("-rpcport={}", config.bitcoind.rpc_port);
    let rpc_user_arg = format!("-rpcuser={}", config.bitcoind.rpc_user);
    let rpc_password_arg = format!("-rpcpassword={}", config.bitcoind.rpc_password);

    let output = Command::new("bitcoin-cli")
        .args([
            "-regtest",
            &data_dir_arg,
            &rpc_port_arg,
            &rpc_user_arg,
            &rpc_password_arg,
            "invalidateblock",
            block_hash,
        ])
        .output()
        .await
        .context("Failed to run bitcoin-cli invalidateblock")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("invalidateblock failed: {}", stderr);
    }

    info!(block_hash, "Block invalidated");
    Ok(())
}

// ─── JDC pool/solo mode log markers ─────────────────────────────────────────

/// Log lines the JDC prints when it falls back from pool to solo mining.
///
/// sv2-apps changes these strings between releases; keep every known variant
/// here and match any of them. Entries: v0.8+ (`jdc_runtime.rs`), pre-v0.8.
pub const JDC_SOLO_FALLBACK_MARKERS: &[&str] = &[
    "Upstream initialization failed; falling back to solo mining mode",
    "Fallback to solo mining mode",
];

/// Logged by the JDC (v0.8+) when the pool/JDS connection drops and it starts
/// the fallback/reconnect sequence.
pub const JDC_UPSTREAM_DROPPED_MARKER: &str = "Upstream/Job Declarator connection dropped";

/// Logged by the JDC when the pool accepted a declared custom job, i.e. Job
/// Declaration is actually working end to end.
pub const JDC_CUSTOM_JOB_ACCEPTED_MARKER: &str = "SetCustomMiningJobSuccess(";

/// Logged by the pool when its `[jds]` section enabled the embedded JDS.
pub const POOL_EMBEDDED_JDS_MARKER: &str =
    "JDS config present — initializing embedded Job Declaration Server";

/// JDC log lines that must never appear while the pool is supposed to be healthy.
const JDC_UNEXPECTED_FALLBACK_MARKERS: &[&str] = &[
    "SetCustomMiningJobError",
    "jd-not-supported",
    "Starting in solo mining mode",
    JDC_UPSTREAM_DROPPED_MARKER,
];

/// Current length of a log file in bytes (0 if it does not exist yet).
///
/// Record this before an action and pass it as `offset` to the `*_after`
/// helpers so only lines written after the action are considered.
pub async fn log_offset(log_path: &Path) -> u64 {
    tokio::fs::metadata(log_path).await.map(|m| m.len()).unwrap_or(0)
}

/// Byte position just past the earliest occurrence of any `patterns` entry in
/// `content[offset..]`.
pub fn find_any_after(content: &str, offset: usize, patterns: &[&str]) -> Option<usize> {
    let start = (offset.min(content.len())..=content.len())
        .find(|&i| content.is_char_boundary(i))
        .unwrap_or(content.len());
    patterns
        .iter()
        .filter_map(|p| content[start..].find(p).map(|pos| start + pos + p.len()))
        .min()
}

/// Wait for any of `patterns` to appear in the log at or after byte `offset`.
///
/// Returns the byte position just past the match, for chaining "B after A".
pub async fn wait_for_log_any_after(
    log_path: &Path,
    offset: u64,
    patterns: &[&str],
    poll_timeout: Duration,
) -> Result<u64> {
    let start = std::time::Instant::now();
    loop {
        let content = tokio::fs::read_to_string(log_path).await.unwrap_or_default();
        if let Some(end) = find_any_after(&content, offset as usize, patterns) {
            return Ok(end as u64);
        }
        if start.elapsed() >= poll_timeout {
            anyhow::bail!(
                "Timeout waiting for any of {:?} after byte {} in {}",
                patterns,
                offset,
                log_path.display()
            );
        }
        sleep(Duration::from_millis(200)).await;
    }
}

/// Wait until Job Declaration is really active in pool mode: the pool started
/// its embedded JDS and the JDC got a declared custom job accepted.
///
/// Without this a pool-mode test can pass while the JDC silently mines solo.
pub async fn wait_for_jdc_jd_active(logs_dir: &Path, timeout: Duration) -> Result<()> {
    wait_for_log_any_after(&logs_dir.join("pool.log"), 0, &[POOL_EMBEDDED_JDS_MARKER], timeout)
        .await
        .context("pool did not start its embedded JDS")?;
    wait_for_log_any_after(
        &logs_dir.join("ehash-jdc.log"),
        0,
        &[JDC_CUSTOM_JOB_ACCEPTED_MARKER],
        timeout,
    )
    .await
    .context("JDC never had a custom mining job accepted (Job Declaration inactive)")?;
    info!("Job Declaration active: pool accepted the JDC's custom mining job");
    Ok(())
}

/// Fail (quoting the offending line) if the JDC log shows a job-declaration
/// rejection or a pool→solo fallback.
pub fn check_jdc_log_no_fallback(content: &str) -> Result<()> {
    for line in content.lines() {
        let hit = JDC_UNEXPECTED_FALLBACK_MARKERS
            .iter()
            .chain(JDC_SOLO_FALLBACK_MARKERS)
            .find(|m| line.contains(*m));
        if let Some(marker) = hit {
            anyhow::bail!("JDC left pool mode unexpectedly ({marker:?}): {line}");
        }
    }
    Ok(())
}

/// Assert the JDC stayed in pool mode for the whole run (see
/// [`check_jdc_log_no_fallback`]).
pub async fn assert_jdc_no_unexpected_fallback(logs_dir: &Path) -> Result<()> {
    let path = logs_dir.join("ehash-jdc.log");
    let content = tokio::fs::read_to_string(&path)
        .await
        .with_context(|| format!("reading {}", path.display()))?;
    check_jdc_log_no_fallback(&content)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLEAN_JDC_LOG: &str = "\
2026-09-24T20:46:36.787650Z  INFO jd_client_sv2::channel_manager::jd_message_handler: Successfully sent SetCustomMiningJob to the upstream with channel_id: 2
2026-09-24T20:46:36.788019Z  INFO jd_client_sv2::channel_manager::upstream_message_handler: Received: SetCustomMiningJobSuccess(channel_id=2, request_id=2, job_id=1) ✅
";

    #[test]
    fn test_clean_jdc_log_passes() {
        check_jdc_log_no_fallback(CLEAN_JDC_LOG).unwrap();
    }

    #[test]
    fn test_jdc_log_fallback_markers_fail() {
        for bad in [
            "WARN upstream_message_handler: Received: SetCustomMiningJobError(channel_id=2, request_id=2, error_code=jd-not-supported)",
            "INFO jd_client_sv2::jdc_runtime: Starting in solo mining mode",
            "INFO jd_client_sv2::jdc_runtime: Upstream initialization failed; falling back to solo mining mode",
            "WARN jd_client_sv2::jdc_runtime: Upstream/Job Declarator connection dropped — attempting reconnection...",
            "INFO jd_client_sv2: Fallback to solo mining mode",
        ] {
            let log = format!("{CLEAN_JDC_LOG}{bad}\n");
            let err = check_jdc_log_no_fallback(&log).unwrap_err().to_string();
            assert!(err.contains(bad), "error should quote the line: {err}");
        }
    }

    #[test]
    fn test_find_any_after_respects_offset() {
        let log = "Fallback to solo mining mode\nfoo\nFallback to solo mining mode\nbar\n";
        let first = find_any_after(log, 0, JDC_SOLO_FALLBACK_MARKERS).unwrap();
        assert_eq!(first, "Fallback to solo mining mode".len());
        let second = find_any_after(log, first, JDC_SOLO_FALLBACK_MARKERS).unwrap();
        assert!(second > first);
        assert!(log[second..].starts_with("\nbar"));
        assert_eq!(find_any_after(log, second, JDC_SOLO_FALLBACK_MARKERS), None);
        // Offsets past the end or inside a multi-byte char are tolerated.
        assert_eq!(find_any_after(log, 10_000, &["bar"]), None);
        assert_eq!(find_any_after("a—b", 2, &["b"]), Some(5));
    }

    #[test]
    fn test_test_wallet_is_deterministic() {
        let wallet1 = test_wallet();
        let wallet2 = test_wallet();
        assert_eq!(wallet1.public_key_hex(), wallet2.public_key_hex());
    }

    #[test]
    fn test_test_wallet_hpub() {
        let (_, hpub) = test_wallet_with_hpub();
        assert!(hpub.starts_with("hpub1"));
    }
}
