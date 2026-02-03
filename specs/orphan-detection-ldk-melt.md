# Orphan Detection, LDK Integration, and Melt Flow

## Overview

This document specifies the implementation plan for:
1. Bitcoin RPC integration for confirmation tracking and orphan detection
2. LDK Lightning integration for melt payouts
3. CLI melt command for token redemption
4. E2E testing of the full melt flow

## Background

### Orphan Detection

When a block is found, the keyset transitions to `Calculating` state and waits for 100 confirmations (coinbase maturity). During this window, the block could be orphaned due to a chain reorganization.

**Detection method:** On each `NewPrevHash` (chain tip update from JDC), query Bitcoin RPC for the canonical block hash at the height where our block was found. If it differs from our stored `block_hash`, the block was orphaned.

**Handling:** Orphaned keysets transition to `Orphaned` state and are bucketed with the next keyset that reaches maturity. Their ehash is combined for ratio calculation.

### LDK Integration

Melt operations pay miners via Lightning. We use `cdk-ldk-node` embedded in ehash-mint with Bitcoin RPC as the chain source (no Esplora needed).

For testing, a second LDK node simulates the miner receiving payments. A channel between the nodes provides liquidity for melt payouts.

### Melt Flow

1. Miner has ehash tokens from mining shares
2. Keyset enters `Melting` state after 100 confirmations
3. Miner creates Lightning invoice
4. Miner executes melt via CLI: `ehash melt <bolt11>`
5. Mint validates keyset state, calculates sat amount, pays invoice
6. Tokens are burned, miner receives sats

---

## Implementation Plan

### Commit 1: Bitcoin RPC Module + Orphan Detection

**Goal:** Add Bitcoin RPC client for confirmation tracking and orphan detection.

#### New Module: `crates/ehash-mint/src/bitcoin/`

```
crates/ehash-mint/src/bitcoin/
├── mod.rs           # Module exports
├── client.rs        # BitcoinRpcClient wrapper  
└── config.rs        # BitcoinRpcConfig
```

#### BitcoinRpcConfig

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BitcoinRpcConfig {
    pub host: String,      // e.g., "127.0.0.1"
    pub port: u16,         // e.g., 18443 for regtest
    pub user: String,
    pub password: String,
}
```

#### BitcoinRpcClient

```rust
impl BitcoinRpcClient {
    pub fn new(config: &BitcoinRpcConfig) -> Result<Self>;
    pub fn get_block_count(&self) -> Result<u64>;
    pub fn get_block_hash(&self, height: u64) -> Result<BlockHash>;
    pub fn get_best_block_hash(&self) -> Result<BlockHash>;
}
```

#### Orphan Detection Logic

In `KeysetLifecycleManager::handle_chain_tip_update()`:

```rust
pub async fn handle_chain_tip_update(&self, height: u64, prev_hash: [u8; 32]) -> Result<()> {
    self.store.record_chain_tip(height, prev_hash).await?;
    self.check_for_orphans().await?;
    self.check_confirmations(height).await?;
    Ok(())
}

async fn check_for_orphans(&self) -> Result<()> {
    let Some(rpc) = &self.bitcoin_rpc else { return Ok(()); };
    
    for lifecycle in self.store.get_calculating().await {
        if let Calculating { trigger: BlockFound { block_hash, found_at_height, .. }, .. } = &lifecycle.state {
            let canonical = rpc.get_block_hash(*found_at_height)?;
            if canonical.as_byte_array() != block_hash {
                self.transition_to_orphaned(&lifecycle.keyset_id, *block_hash).await?;
            }
        }
    }
    Ok(())
}
```

#### Files to Modify

- `crates/ehash-mint/Cargo.toml` - add `bitcoincore-rpc` dependency
- `crates/ehash-mint/src/lib.rs` - add `pub mod bitcoin;`, inject RPC into manager
- `crates/ehash-mint/src/config.rs` - add `BitcoinRpcConfig` to settings
- `crates/ehash-mint/src/keyset/manager.rs` - add RPC field, orphan detection

---

### Commit 2: LDK Integration

**Goal:** Add Lightning payment capability using `cdk-ldk-node`.

#### Architecture

```
[ehash-mint]
    └── CdkLdkNode (embedded)
            │
         channel
            │
[ehash-dev test LDK node] ← verifies melt payments received
```

#### LDK Configuration

Added to `MintConfig`:

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LdkConfig {
    pub enabled: bool,
    pub storage_dir: PathBuf,
    pub listen_host: String,
    pub listen_port: u16,
    // Uses bitcoin_rpc config for chain source
}
```

#### Mint LDK Initialization

```rust
let chain_source = ChainSource::BitcoinRpc(BitcoinRpcConfig {
    host: config.bitcoin_rpc.host.clone(),
    port: config.bitcoin_rpc.port,
    user: config.bitcoin_rpc.user.clone(),
    password: config.bitcoin_rpc.password.clone(),
});

let ldk_node = CdkLdkNode::new(
    Network::Regtest,
    chain_source,
    GossipSource::P2P,
    config.ldk.storage_dir.to_string_lossy().to_string(),
    fee_reserve,
    vec![listen_addr],
)?;
ldk_node.start().await?;
```

#### Test LDK Node (ehash-dev)

New service: `crates/ehash-dev/src/services/ldk.rs`

```rust
pub struct LdkTestNode {
    node: CdkLdkNode,
}

impl LdkTestNode {
    pub async fn new(config: &LdkTestConfig, bitcoind: &BitcoindConfig) -> Result<Self>;
    pub async fn create_invoice(&self, amount_sats: u64) -> Result<Bolt11Invoice>;
    pub async fn wait_for_payment(&self, payment_hash: &[u8]) -> Result<()>;
    pub fn node_id(&self) -> PublicKey;
}
```

#### Channel Setup

```rust
pub async fn setup_channel(
    mint_ldk: &CdkLdkNode,
    test_ldk: &LdkTestNode,
    bitcoind: &BitcoindConfig,
    capacity_sats: u64,
    push_to_mint_sats: u64,
) -> Result<()> {
    // 1. Fund both nodes from bitcoind
    // 2. Mine blocks to confirm funding
    // 3. Open channel with push amount to mint side
    // 4. Mine blocks to confirm channel
    // 5. Wait for channel active
}
```

#### Wire to EhashMeltPayment

```rust
// In EhashMeltPayment::make_payment()
if let Some(ln) = self.ln_backend.read().await.as_ref() {
    let options = Bolt11OutgoingPaymentOptions {
        bolt11: invoice.clone(),
        max_fee_amount: Some(Amount::new(fee_sats, CurrencyUnit::Sat)),
        ..Default::default()
    };
    ln.make_payment(&CurrencyUnit::Sat, OutgoingPaymentOptions::Bolt11(Box::new(options))).await?;
}
```

---

### Commit 3: Melt CLI Command

**Goal:** Add `ehash melt` command for token redemption.

#### Commands

```
ehash melt list                    # List keysets in Melting state with ratios
ehash melt preview <amount>        # Preview: how many sats for N ehash
ehash melt <bolt11>                # Melt tokens to pay this invoice
```

#### New File: `crates/ehash-cli/src/commands/melt.rs`

```rust
pub async fn list_meltable_keysets(client: &MintClient) -> Result<()> {
    let response = client.get_keysets_lifecycle().await?;
    for keyset in response.keysets.iter().filter(|k| k.state == "melting") {
        println!("{}: ratio={}, remaining={} sats", 
            keyset.keyset_id, 
            keyset.melt_info.as_ref().map(|m| m.ehash_to_sat_ratio).unwrap_or(0.0),
            keyset.melt_info.as_ref().map(|m| m.remaining_sats).unwrap_or(0));
    }
    Ok(())
}

pub async fn preview_melt(client: &MintClient, amount: u64) -> Result<()> {
    let response = client.melt_preview(amount).await?;
    println!("Melt {} ehash -> {} sats (ratio: {})", 
        amount, response.sat_amount, response.ehash_to_sat_ratio);
    Ok(())
}

pub async fn execute_melt(wallet: &Wallet, client: &MintClient, bolt11: &str) -> Result<()> {
    // 1. Parse invoice to get amount
    // 2. Find proofs from Melting keysets
    // 3. Create melt quote
    // 4. Execute melt
    // 5. Remove spent proofs
}
```

#### HTTP Client Additions

```rust
impl MintClient {
    pub async fn get_keysets_lifecycle(&self) -> Result<KeysetLifecycleResponse>;
    pub async fn melt_preview(&self, amount: u64) -> Result<MeltPreviewResponse>;
    pub async fn create_melt_quote(&self, bolt11: &str, proofs: &[Proof]) -> Result<MeltQuote>;
    pub async fn execute_melt(&self, quote_id: &str, proofs: &[Proof]) -> Result<MeltResponse>;
}
```

---

### Commit 4: E2E Test

**Goal:** Full integration test of mine → mature → melt flow.

#### Test File: `crates/ehash-tests/tests/e2e_melt_flow.rs`

```rust
#[tokio::test]
#[ignore]
async fn test_full_melt_flow() -> Result<()> {
    // 1. Start DevEnvironment
    let config = DevConfig::default();
    let mut env = DevEnvironment::new(config.clone());
    env.start().await?;
    
    // 2. Setup LDK channel
    setup_channel(&env.mint_ldk, &env.test_ldk, &env.bitcoind, 
                  1_000_000, 500_000).await?;
    
    // 3. Create wallet and start miner
    let (wallet, hpub) = test_wallet_with_hpub();
    let mut miner = start_mujina(&config, &hpub, "test").await?;
    
    // 4. Wait for quotes
    let quotes = wait_for_quotes(&mint_url, &wallet, 1, Duration::from_secs(60)).await?;
    
    // 5. Mint tokens
    mint_tokens(&wallet, &mint_url, &quotes).await?;
    let initial_balance = get_balance(&wallet).await?;
    
    // 6. Generate blocks for maturity
    env.generate_blocks(101).await?;
    
    // 7. Wait for Melting state
    wait_for_keyset_state(&mint_url, "melting", Duration::from_secs(30)).await?;
    
    // 8. Create invoice on test node
    let invoice = env.test_ldk.create_invoice(10_000).await?;
    
    // 9. Execute melt
    melt_tokens(&wallet, &mint_url, &invoice.to_string()).await?;
    
    // 10. Verify payment received
    env.test_ldk.wait_for_payment(&invoice.payment_hash()).await?;
    
    // 11. Verify balance decreased
    let final_balance = get_balance(&wallet).await?;
    assert!(final_balance < initial_balance);
    
    // Cleanup
    miner.kill().await.ok();
    env.stop().await?;
    Ok(())
}
```

#### Test Helpers

```rust
// In ehash-tests/src/helpers.rs
pub async fn wait_for_keyset_state(mint_url: &str, state: &str, timeout: Duration) -> Result<String>;
pub async fn mint_tokens(wallet: &Wallet, mint_url: &str, quotes: &[Quote]) -> Result<()>;
pub async fn melt_tokens(wallet: &Wallet, mint_url: &str, bolt11: &str) -> Result<MeltResult>;
pub async fn get_balance(wallet: &Wallet) -> Result<u64>;
pub async fn setup_channel(...) -> Result<()>;
```

---

## Configuration

### ehash-dev Config Additions

```toml
[mint.bitcoin_rpc]
host = "127.0.0.1"
port = 18443
user = "bitcoin"
password = "bitcoin"

[mint.ldk]
enabled = true
storage_dir = ".ehash-dev/mint-ldk"
listen_host = "127.0.0.1"
listen_port = 9735

[test_ldk]
enabled = true
storage_dir = ".ehash-dev/test-ldk"
listen_host = "127.0.0.1"
listen_port = 9736
```

---

## Dependency Graph

```
Commit 1: Bitcoin RPC + Orphan Detection
    │
    ├──→ Commit 2: LDK Integration (uses same Bitcoin RPC config)
    │        │
    │        └──→ Commit 4: E2E Test
    │                  ↑
    └──→ Commit 3: Melt CLI ──────┘
```

---

## Testing Strategy

### Unit Tests (Commit 1)
- Mock Bitcoin RPC client
- Test orphan detection logic with different scenarios
- Test confirmation counting

### Integration Tests (Commit 2)
- LDK node startup/shutdown
- Channel opening between nodes
- Payment flow

### E2E Tests (Commit 4)
- Full flow with real components
- Requires `#[ignore]` attribute (slow, needs full stack)
- Run via `just test-integration`
