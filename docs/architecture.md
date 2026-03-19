# Architecture

## Crate Overview

| Crate | Description |
|-------|-------------|
| `ehash-core` | Core types: `EhashPubkey`, bech32 "hpub" encoding/decoding |
| `ehash-sv2` | Sv2 extension message protocol for JDC↔mint communication |
| `ehash-mint` | Ecash mint daemon: receives share reports, issues Cashu tokens, manages keyset lifecycle |
| `ehash-cli` | CLI wallet: quotes, minting, melt, send/receive |
| `ehash-dev` | Development environment orchestrator (mprocs, bitcoind, sv2-apps) |
| `ehash-tests` | E2E and integration tests |
| `portalloc` | Dynamic port allocation for tests |

## Pool Mining Mode

Normal operation: JDC acts as a sub-pool, forwarding work to a vanilla upstream pool.

```
[Miners] → [Translator] → [ehash JDC] → [Vanilla Pool] → [Bitcoin Network]
                              ↓
                        ShareReport
                              ↓
                        [ehash-mint]
                              ↑
                    LN/on-chain payments
                   (trigger keyset lifecycle)
```

- Pool remains vanilla (no ehash modifications needed)
- JDC handles all ehash logic: hpub mapping, share reporting
- Works with any Stratum V2 pool
- Keyset lifecycle triggered by LN payments or manual on-chain funding

## Solo Mining Mode

Fallback when Pool connection fails. JDC connects directly to a Template Provider.

```
[Miners] → [Translator] → [ehash JDC] → [Template Provider] → [Bitcoin Network]
                              ↓
                  ShareReport + BlockFoundReport
                     + ChainTipUpdate
                              ↓
                        [ehash-mint]
                   (coinbase-based lifecycle)
```

- JDC sends `BlockFoundReport` when a block is found
- JDC sends `ChainTipUpdate` on each `SetNewPrevHash` from Template Provider
- Keyset lifecycle uses coinbase rewards; rotates after 100-block maturity
- Automatic fallback/reconnect when Pool availability changes

## Internal mint topology

```
┌─────────────────────────────────────────────────────────────────────┐
│                          ehash-mint                                  │
│                                                                      │
│  ┌─────────────┐    ┌──────────────┐    ┌───────────────┐           │
│  │ Sv2Listener │───>│ QuoteManager │───>│ CDK Mint      │           │
│  │ (Noise TCP) │    │ (amount calc)│    │ (ecash ops)   │           │
│  └─────────────┘    └──────────────┘    └───────────────┘           │
│        │                   │                    │                    │
│        │ BlockFound        │ record_issued      │                    │
│        │ ChainTipUpdate    ▼                    ▼                    │
│        │            ┌──────────────────────────────┐                 │
│        └───────────>│   KeysetLifecycleManager     │                 │
│                     │   (state machine, ratios)    │                 │
│                     └──────────────────────────────┘                 │
│                                    │                                  │
│                                    v                                  │
│                           ┌───────────────┐                          │
│                           │ HTTP API      │                          │
│                           │ (Cashu+NUT28) │                          │
│                           └───────────────┘                          │
└─────────────────────────────────────────────────────────────────────┘
```

Tokio tasks spawned at startup:
- HTTP server (Cashu API + NUT-28 quote discovery)
- Noise Sv2 listener (accepts JDC connections)
- Share processor (creates quotes, records issued tokens)
- Block found processor (triggers keyset rotation)
- Chain tip processor (tracks confirmations for coinbase maturity)
- BOLT12 payment processor (optional, requires LDK)
- Periodic maintenance (cleanup, keyset state checks)

## Fork Dependencies

Forks live under `forks/` as git submodules. The root `Cargo.toml` uses `[patch]`
to redirect workspace dependencies to the local forks.

| Fork | Upstream | What it patches |
|------|----------|-----------------|
| `stratum` | `PioneerHash/stratum` | Core Sv2 protocol crates (`binary-sv2`, `codec-sv2`, `noise-sv2`, etc.) |
| `sv2-apps` | `PioneerHash/sv2-apps` | `ehash-jdc` and `ehash-translator` binaries |
| `cdk` | `PioneerHash/cdk` | Cashu Development Kit — adds `EhashMeltPayment` custom payment method |
| `mujina` | `PioneerHash/mujina` | Test miner used in integration and E2E tests |

Each fork tracks a `main` branch that mirrors upstream and an `ehash-dev` branch
carrying ehash-specific changes.
