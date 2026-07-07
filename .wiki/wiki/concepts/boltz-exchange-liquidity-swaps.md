---
title: "Boltz.exchange — Non-Custodial Liquidity Swaps for Channel Management"
type: concept
tags: [boltz, submarine-swap, reverse-swap, chain-swap, liquidity, channel-management, taproot, autoswap]
created: 2026-07-07
updated: 2026-07-07
confidence: high
summary: "Boltz.exchange is a non-custodial atomic swap service for Lightning liquidity management. Three swap types (Submarine, Reverse, Chain) enable automated channel rebalancing via the Liquid Rebalancing Triangle pattern. Taproot/MuSig2 architecture provides privacy, ~10% fee savings, and immediate cooperative refunds. Boltz Client daemon automates threshold-based rebalancing for CLN/LND."
---

# Boltz.exchange — Non-Custodial Liquidity Swaps for Channel Management

> **Note**: Often misspelled as "Bolt.exchange" (no z) — that domain is parked/for-sale. The correct service is **Boltz.exchange** at https://boltz.exchange.

## What It Is

Boltz.exchange is a production non-custodial atomic swap service (est. ~2019, actively developed through 2026) that enables trustless exchange between:
- **Bitcoin mainchain** ↔ **Lightning Network**
- **Lightning Network** ↔ **Liquid sidechain**
- **Bitcoin** ↔ **Liquid** (chain-to-chain)
- **Bitcoin/Lightning** ↔ **Rootstock, TBTC, Ark** (newer)

All swaps use HTLCs with Taproot/MuSig2 — no custody, no KYC. Users retain refund paths regardless of Boltz availability.

## Three Swap Types

| Type | Direction | Primary Use Case | Channel Effect |
|------|-----------|-----------------|----------------|
| **Submarine** | Chain → Lightning | On-ramp to LN, restore outbound | Increases outbound capacity |
| **Reverse Submarine** | Lightning → Chain | Off-ramp from LN, restore inbound | Increases inbound capacity |
| **Chain Swap** | Chain ↔ Chain | Move between layers | Indirect (via subsequent swap) |

## The Liquid Rebalancing Triangle

Boltz's recommended channel management architecture:

```
    Lightning Network
       ↗          ↘
  Submarine      Reverse Swap
  (restore        (drain outbound,
   outbound)       restore inbound)
       ↑              ↓
  Bitcoin  ←─────── Liquid
           Chain Swap
```

**Why Liquid as intermediary**: 19 sat miner fees (vs 302+ Bitcoin mainchain), 1-minute blocks, zero-conf up to 1M sats. Cost savings of 79-99% depending on mainchain fee environment.

## Taproot/MuSig2 Architecture

### Cooperative Path (Key-Path Spend) — ~99% of swaps
- 2-of-2 MuSig2 aggregated Schnorr signature
- On-chain: indistinguishable from regular single-sig P2TR transaction
- Benefits: ~10% fee savings, enhanced privacy, immediate cooperative refunds

### Non-Cooperative Path (Script-Path) — failures/disputes
- Reveals HTLC script in witness data
- Claim: signature + preimage + script + control block
- Refund: signature + timelock + script + control block
- Trustless regardless of counterparty cooperation

### Key Improvements Over Legacy Swaps
| Before Taproot | After Taproot |
|---------------|---------------|
| 1-4 day refund waits | Immediate cooperative refund |
| Script always revealed | Script hidden in happy path |
| 72-byte ECDSA signatures | 64-byte Schnorr signatures |
| Swap identifiable on-chain | Indistinguishable from regular txs |
| Short timelocks (routing penalty) | 7-day timelocks (better routing) |

## Automated Channel Management (Boltz Client)

`boltz-client` is a Go daemon (`boltzd` + `boltzcli`) for CLN/LND that automates rebalancing:

### Configuration
```toml
[autoswap]
enabled = true
type = "reverse"           # Merchants: drain outbound
threshold = 25             # Trigger at 25% inbound remaining
target = 75               # Rebalance to 75% inbound
budget = 50000            # Max 50k sats fees per 7 days
budgetInterval = "7d"
wallet = "liquid"          # Cost-optimized
```

### Modes
- **Reverse**: Merchants receiving payments (restore inbound)
- **Normal**: Payment senders/ATMs (restore outbound)
- **Dual**: Exchanges/routing nodes (bidirectional)

### Features
- Per-channel or aggregate monitoring
- Single/dual threshold modes
- Rolling budget with time windows
- Failure backoff (exponential delay)
- Zero-conf on Liquid (≤1M sats)

## Fee Structure

| Chain | % Fee | Miner Fee | 0-Conf Limit | Min Swap |
|-------|-------|-----------|-------------|----------|
| Bitcoin | 0.1% | ~302 sats | Disabled | 25k sats |
| Liquid | 0.1% | ~19 sats | 1M sats | 1k sats |
| Rootstock | 0.1% | ~32 sats | Disabled | 2.5k sats |
| TBTC | 0.5% | varies | Disabled | 1k sats |
| Ark | 0.1% | 0 sats | — | 333 sats |

Boltz covers Lightning routing fees (no pass-through to users).

## Boltz Pro — Liquidity Marketplace

Launched June 2025 at pro.boltz.exchange. Introduces **negative fees** — operators earn sats by swapping in directions that help rebalance Boltz's own liquidity.

- Dynamic rates based on Boltz's real-time liquidity position
- Programmatic access via gRPC/CLI
- Monitoring via web, Telegram bot, or API polling
- Target: routing nodes with excess capacity in one direction

## Security Model

### Non-Custodial Guarantees
- HTLC enforcement: atomic (both claim or both refund)
- User-controlled refund path works even if Boltz disappears
- Script-path spending requires no cooperation after timelock

### Counterparty Risks (Even Non-Custodial)
- **Availability**: Service offline → no new swaps (existing refund paths work)
- **Fee accuracy**: Incorrect estimates → unconfirmed transactions
- **Griefing**: Refused cooperative refund → forced timelock wait (max 7 days)
- **Privacy**: Non-cooperative claims reveal swap structure on-chain

### Known Production Issues (from changelog)
- Race conditions during state transitions
- Double-lockup bugs on EVM chains
- Wrong-asset-sent in chain swaps
- Timing issues with premature claims

### Fundamental Limitations
1. **Swaps are workarounds**: Move liquidity between layers, don't create capacity
2. **On-chain footprint**: 2 transactions per swap minimum
3. **Fee overhead**: 0.1-0.5% + miner fees per rebalance
4. **Single counterparty**: Boltz disruption affects all users (PeerSwap is P2P alternative)
5. **Liquidity fragmentation**: Funds split across LN, Liquid, mainchain wallets

## Comparison with Alternatives

| Solution | Trust | On-Chain Cost | Automation | Fees |
|----------|-------|---------------|------------|------|
| **Boltz** | Non-custodial (HTLC) | 2 txns/swap | Yes (autoswap) | 0.1-0.5% |
| **Loop** (Lightning Labs) | Semi-custodial | 2 txns/swap | Yes | 0.5-1% |
| **Splicing** (Phoenix) | Trustless | 1 txn | Partial | Miner fee only |
| **LSP/JIT** | Varies | 0-1 txn | Yes | Setup + routing |
| **PeerSwap** | P2P trustless | 1 txn | Manual | Miner fee only |
| **Liquidity Ads** | Decentralized | 1 txn (dual-fund) | Partial | Market rate |

## Relevance to e# (ehash)

For a mining pool mint receiving frequent Lightning payments:
1. **Inbound depletion**: Payouts drain inbound capacity → reverse swaps restore it
2. **Automated via Boltz Client**: Set thresholds, budget, let daemon handle
3. **Cost optimization**: Liquid intermediary keeps fees minimal
4. **Boltz Pro**: Excess inbound capacity can earn via negative fee swaps
5. **Non-custodial**: Fits e#'s sovereignty design (no custodial dependencies)
6. **BOLT12 support**: Boltz supports BOLT12 invoices (aligns with e# BOLT12 payout rail)

## SDK & Integration Options

| SDK | Language | Best For |
|-----|----------|----------|
| **boltz-client** | Go | Server-side daemon, CLN/LND autoswap, gRPC (40+ RPCs) |
| **boltz-rust** | Rust (+WASM) | Native apps, LDK integration, mobile (Bull Bitcoin, Aqua) |
| **boltz-core** | TypeScript | Web apps, reference implementation |
| **boltz-dart** | Dart/Flutter | Flutter mobile apps (via FFI) |
| **Breez SDK** | Multi-platform | Consumer wallets, nodeless Lightning |

### boltz-rust (Most Relevant for e#)
```toml
[dependencies]
boltz-rust = { git = "https://github.com/SatoshiPortal/boltz-rust" }
```
- Maintained by Bull Bitcoin + Boltz, used in production (Bull Bitcoin Mobile, Aqua Wallet)
- Full swap script implementation (normal + reverse), Bitcoin + Liquid
- WASM support, Electrum/Esplora chain access
- ~500-800 lines integration for basic reverse swap flow

### boltz-client gRPC (Key RPCs)
```protobuf
rpc CreateSwap (CreateSwapRequest) returns (CreateSwapResponse);
rpc CreateReverseSwap (CreateReverseSwapRequest) returns (CreateReverseSwapResponse);
rpc CreateChainSwap (CreateChainSwapRequest) returns (CreateChainSwapResponse);
rpc GetSwapInfoStream (GetSwapInfoRequest) returns (stream GetSwapInfoResponse);
```
Can run standalone without CLN/LND (`--standalone` flag).

## LDK Node Compatibility (PROVEN)

**Alby Hub** (https://github.com/getAlby/hub) is a production application using LDK Node + Boltz. All required LDK primitives exist:

| Operation | LDK API | Notes |
|-----------|---------|-------|
| Pay invoice | `bolt11_payment().send()` | Submarine swaps (trivial) |
| Generate invoice | `bolt11_payment().receive()` | Submarine swaps |
| Pay with preimage | `spontaneous_payment().send_with_preimage()` | Reverse swaps (critical) |
| On-chain claim | BDK wallet | Script spending |
| Event monitoring | `node.wait_next_event()` | Payment tracking |

### Reverse Swap Flow (LN → Chain) — Primary Channel Management
```rust
// 1. Generate preimage + keypair
let mut preimage = [0u8; 32];
rand::thread_rng().fill_bytes(&mut preimage);
let preimage_hash = Sha256::digest(&preimage);
let (secret_key, public_key) = generate_keypair();

// 2. Create swap via Boltz API
let swap = boltz_api.create_reverse_swap(public_key, preimage_hash, amount)?;

// 3. Verify script matches expected HTLC
verify_swap_script(&swap.redeem_script, &preimage_hash, &public_key, swap.timeout)?;

// 4. Pay Boltz invoice via LDK
node.bolt11_payment().send(&swap.invoice.parse()?, None)?;

// 5. Monitor for lockup, then claim on-chain with preimage
let lockup_tx = monitor_address(swap.lockup_address).await?;
let claim_tx = construct_claim_tx(lockup_tx, &preimage, &secret_key, dest_addr)?;
broadcast(claim_tx)?;
```

### Submarine Swap (Chain → LN) — Trivial
Just generate an invoice and send BTC to Boltz's lockup address. No special primitives.

### Integration Estimate
~500-800 lines Rust for basic reverse swap support using boltz-rust + LDK Node APIs.

## Technical Stack

- **Backend**: TypeScript + Rust (`boltzr` for performance-critical paths), AGPL-3.0
- **Client**: Go (MIT), supports CLN + LND (+ standalone mode)
- **Rust SDK**: boltz-rust (Bull Bitcoin, MIT)
- **Core**: TypeScript library — scripts, Taproot trees, MuSig2 helpers
- **API**: REST v2 + WebSocket (`wss://api.boltz.exchange/v2/ws`)
- **Web App**: TypeScript/SCSS/Vite at boltz.exchange
- **Tor**: `boltzzzbnus4m7mta3cxmflnps4fp7dueu2tgurstbvrbt6xswzcocyd.onion`

## Sources

- [Boltz Swap Lifecycle Protocol](../../raw/articles/2026-07-07-boltz-swap-lifecycle-protocol.md)
- [Boltz Client Autoswap](../../raw/articles/2026-07-07-boltz-client-autoswap-channel-management.md)
- [Boltz Taproot Swaps Architecture](../../raw/articles/2026-07-07-boltz-taproot-swaps-architecture.md)
- [Boltz Security Model & Trust Assumptions](../../raw/articles/2026-07-07-boltz-security-model-trust-assumptions.md)
- [Boltz Pro Liquidity Marketplace](../../raw/articles/2026-07-07-boltz-pro-liquidity-marketplace.md)
- [Boltz SDK Integration Patterns](../../raw/articles/2026-07-07-boltz-sdk-integration-patterns.md)
- [Boltz ↔ LDK Node Integration Path](../../raw/articles/2026-07-07-boltz-ldk-node-integration-path.md)

## See Also

- [[lsp-landscape-and-market]] — broader liquidity solutions comparison
- [[lsp-economics-and-fee-models]] — fee model analysis for channel management
- [[lsp-selection-criteria]] — when to use swaps vs LSP vs splicing
- [[ark-lightning-interop]] — Boltz as Ark↔LN bridge (submarine swaps)
- [[mint-liquidity-threshold-tuning]] — e# mint liquidity management context
