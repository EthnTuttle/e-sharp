---
title: "Bark/Ark Rust Crates and Integration Guide"
source: https://crates.io/crates/bark-wallet
type: article
tags: [bark, ark, rust, crates, sdk, barkd, integration]
summary: "Two Rust SDK options for Ark integration: bark-wallet (Second, v0.2.5, 20k LOC) and ark-rs (Arkade, v0.9.3, modular). Key crates, API shapes, integration patterns for a Cashu mint adding Ark as a payout rail. barkd REST daemon is the recommended integration path."
credibility: high
ingested: 2026-06-27
---

# Bark/Ark Rust Crates and Integration Guide

## Second/Bark Crates (all v0.2.5)

| Crate | Downloads | Purpose |
|-------|-----------|---------|
| bark-wallet | 2,764 | Main SDK entry point — wallet, sending, receiving |
| bark-bitcoin-ext | 2,746 | rust-bitcoin extensions |
| bark-cli | 1,656 | CLI binaries (bark + barkd) |
| bark-rest-client | 186 | REST client for barkd daemon |
| bark-server | 425 | Placeholder (captaind not published separately) |

Key deps: rust-bitcoin 0.32.7, bdk_wallet 3.0.0, secp256k1 0.32.0-beta.2 (MuSig2), tonic 0.14.2 (gRPC), tokio

## Arkade Rust Crates (v0.9.3)

| Crate | Downloads | Purpose |
|-------|-----------|---------|
| ark-core | 4,395 | Core protocol types (~9.3k LOC) |
| ark-client | 3,258 | Main client library (~10.9k LOC) |
| ark-grpc | 3,639 | gRPC transport |
| ark-rest | 871 | REST transport (WASM-compatible) |
| ark-bdk-wallet | 2,109 | BDK wallet integration |
| ark-fees | 2,516 | CEL-based fee calculation |
| ark-rs | 937 | Umbrella re-export crate |

## Using bark-wallet Directly (Rust)

```rust
use bark::{Config, Wallet, WalletSeed};
use bark::persist::sqlite::SqliteClient;

let config = Config {
    server_address: "https://ark.signet.2nd.dev".into(),
    esplora_address: Some("https://esplora.signet.2nd.dev".into()),
    ..Config::network_default(bitcoin::Network::Signet)
};

let db = Arc::new(SqliteClient::open("mint-ark.sqlite")?);
let mnemonic = bip39::Mnemonic::generate(12)?;
let wallet = Wallet::create(&mnemonic, network, config, db, false).await?;

// Generate receiving address
let address = wallet.new_address().await?;  // ark1p...

// Send to user
wallet.send(recipient_ark_address, amount_sats).await?;

// Periodic maintenance (refresh VTXOs)
wallet.maintenance().await?;
```

## Using barkd REST API (Recommended for Services)

```bash
# Create wallet
curl -X POST http://localhost:3000/api/v1/wallet/create \
  -d '{"network":"mainnet","ark_server":"https://ark.second.tech/","chain_source":{"esplora":{"url":"https://mempool.second.tech/api"}}}'

# Send to Ark address (0% fee, instant)
curl -X POST http://localhost:3000/api/v1/wallet/send \
  -d '{"destination":"ark1pwh9...","amount_sat":10000}'

# Send to Lightning (via ASP gateway)
curl -X POST http://localhost:3000/api/v1/wallet/send \
  -d '{"destination":"lnbc100n1...","amount_sat":10000}'

# Check balance
curl http://localhost:3000/api/v1/wallet/balance
# {"spendable_sat": 50000, "pending_lightning_send_sat": 0, ...}

# Refresh VTXOs (do within 2 days of expiry for free)
curl -X POST http://localhost:3000/api/v1/wallet/refresh/all

# WebSocket notifications
curl http://localhost:3000/api/v1/notifications/ws?ticket=<token>
```

## ASP gRPC API (captaind, for direct integration)

```protobuf
service ArkService {
  rpc RequestArkoorCosign(ArkoorPackageCosignRequest) returns (ArkoorPackageCosignResponse);
  rpc RegisterVtxoTransactions(RegisterVtxoTransactionsRequest) returns (Empty);
  rpc StartLightningReceive(StartLightningReceiveRequest) returns (StartLightningReceiveResponse);
  rpc SubscribeRounds(Empty) returns (stream RoundEvent);
  rpc SubmitPayment(SubmitPaymentRequest) returns (SubmitPaymentResponse);
  rpc GetArkInfo(Empty) returns (ArkInfo);
}
```

## Integration Decision: bark-wallet vs ark-rs

| Factor | bark-wallet (Second) | ark-rs (Arkade) |
|--------|---------------------|-----------------|
| Design | Full wallet (opinionated) | Embeddable SDK (modular) |
| Lightning | Built-in (via ASP gateway) | External (Boltz) |
| Persistence | SQLite | BDK wallet |
| Server compat | captaind only | arkd only |
| Mainnet ready | Yes (June 2026) | Alpha |
| For ehash | Better (full-featured, mainnet) | Better for custom Ark infra |

**Recommendation for ehash:** Use bark-wallet via barkd daemon. Simpler integration, mainnet-ready, Lightning included, same-ASP 0% fee.

## Critical Operational Notes

1. **No bark-sdk crate exists** — entry point is bark-wallet
2. **Same-ASP requirement** for direct transfers — include Lightning fallback
3. **VTXO expiry footgun** — must call maintenance()/refresh periodically
4. **Backup requires mnemonic + database** — mnemonic alone insufficient
5. **Two implementations are incompatible** — choose one (Bark for ehash)
6. **Minimum Rust: 1.74.0**

## Live Servers

| Network | Bark (Second) | Arkade |
|---------|--------------|--------|
| Signet | ark.signet.2nd.dev | signet.arkade.sh |
| Mainnet | ark.second.tech | arkade.computer (alpha) |

## Source Repository

Primary: https://gitlab.com/ark-bitcoin/bark (5,742 commits, 40 releases, MIT)
Mirrors: GitHub, Codeberg
