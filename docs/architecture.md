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

ehash is a system for issuing ecash tokens (Cashu) for mining shares using Stratum V2. The JDC (Job Declarator Client) acts as a "sub-pool" that issues ehash tokens proportional to contributed work, which can later be redeemed when payouts occur.

### Pool Mining Mode (normal operation)

```
[Miners] --> [Translator] --> [ehash JDC] --> [Vanilla Pool] --> [Bitcoin Network]
                                  |
                            ShareReport
                                  |
                                  v
                            [ehash-mint]
                                  ^
                        LN/on-chain payments
                       (trigger keyset lifecycle)
```

- Pool remains vanilla (no ehash modifications needed)
- JDC handles all ehash logic (hpub mapping, share reporting)
- Works with any Stratum V2 pool
- Keyset lifecycle triggered by LN payments or manual on-chain funding

### Solo Mining Mode (fallback when Pool connection fails)

```
[Miners] --> [Translator] --> [ehash JDC] --> [Template Provider] --> [Bitcoin Network]
                                  |
                    ShareReport + BlockFoundReport
                       + ChainTipUpdate
                                  |
                                  v
                            [ehash-mint]
                       (coinbase-based lifecycle)
```

- JDC connects to Template Provider directly
- BlockFoundReport sent when blocks are found
- ChainTipUpdate sent for confirmation tracking (100 blocks) and difficulty-epoch tracking
- Keyset lifecycle uses coinbase rewards
- Automatic fallback/reconnect when Pool availability changes

## Tranche Units

Each difficulty tranche is its own Cashu unit, `ehash-t{i}`, with exactly one
active keyset. A share is quoted in the unit of the tranche its difficulty ratio
lands in, and CDK signs a quote's outputs only on the active keyset of the
quote's unit, so tranches stay separate from issuance to melt.

```
ShareReport --> tranche lookup --> PAID quote (unit ehash-t{i})
                                        |
                              mint on active keyset of ehash-t{i}
                                        |
   payout event --> rotate the cohort (every unit) under rotation_lock
                --> read signed supply S_k of cohort + bucket from CDK
                --> slice_k = pool * w_i * S_k / sum(w_j * S_j) --> Melting
```

- **Payout basis**: signed supply (CDK issued minus redeemed), read under
  `rotation_lock`, not share-time credit. One pool per payout, split disjointly
  (C2); rounding remainders carry over in `ehash_payout_carryover`.
- **Swap guard**: `/v1/swap` (HTTP) and the iroh `swap` RPC refuse inputs that
  are not on their unit's lifecycle-Active keyset (`12002`). Proofs on other
  keysets are melted or sent exact. Inputs on Expired keysets are refused on
  every proof-verification path.
- **Melt**: a melt quote's unit must equal its keyset's unit; each keyset melts
  against its own slice.
- **Legacy `ehash` unit**: at the first start of a tranche-unit mint, Active
  legacy keysets move to Calculating (`UnitMigration`) and into their tranche's
  bucket, then the unit is tombstoned onto an expired keyset. Startup order is
  migrate, reconcile units, tombstone, and it fails closed.
- **Wallets**: balances are per unit (and per keyset state); a token carries a
  single unit.

See [token-economics](../crates/ehash-spec/docs/token-economics.md) and
[keyset-lifecycle](../crates/ehash-spec/docs/keyset-lifecycle.md), and the
design in [design/tranche-units-2026-09.md](design/tranche-units-2026-09.md).

## Workspace Crates

| Crate | Description |
|-------|-------------|
| **ehash-core** | Core types: `EhashPubkey`, bech32 "hpub" encoding, username parsing, TLV encoding |
| **ehash-sv2** | Sv2 message protocol for JDC-to-mint communication (ShareReport, BlockFoundReport, RegisterChannelPubkey, ChainTipUpdate) |
| **ehash-mint** | Ecash mint daemon: Sv2 noise listener, Cashu HTTP API, keyset lifecycle, Bitcoin RPC, LDK Lightning |
| **ehash-cli** | CLI wallet: quote lookup (NUT-28), minting, melt, send/receive tokens |
| **ehash-dev** | Development environment orchestrator: manages bitcoind, JDC, translator, miner, and mint processes |
| **ehash-tests** | E2E and integration tests for the full mining-to-redemption flow |
| **portalloc** | Dynamic port allocation for parallel test runs |

## Fork Dependencies

The workspace uses `[patch]` in the root `Cargo.toml` to redirect dependencies to local forks under `forks/`:

| Fork | Purpose |
|------|---------|
| **PioneerHash/stratum** | Sv2 protocol crates (binary_sv2, framing_sv2, codec_sv2, noise_sv2, parsers_sv2) |
| **PioneerHash/sv2-apps** | JDC and translator binaries (ehash-jdc, ehash-translator) |
| **PioneerHash/cdk** | Cashu Development Kit with custom payment method support |
| **PioneerHash/mujina** | Test miner for the development environment |

Fork branches: `main` mirrors upstream, `ehash-dev` contains ehash-specific changes.
