---
title: "Boltz ↔ LDK Node Integration Path"
source: https://github.com/getAlby/hub
type: article
tags: [boltz, ldk, ldk-node, integration, alby, reverse-swap, preimage]
ingested: 2026-07-07
confidence: high
summary: "Boltz swaps are proven compatible with LDK Node — Alby Hub is a production reference. LDK provides all required primitives: invoice pay/receive, spontaneous_payment with custom preimage (critical for reverse swaps), BDK on-chain wallet. Integration surface is minimal: boltz-rust crate + LDK's existing APIs. Submarine swaps are trivial (just pay invoice); reverse swaps require preimage generation + on-chain claim."
---

# Boltz ↔ LDK Node Integration Path

## Compatibility Verdict: PROVEN VIABLE

**Alby Hub** (https://github.com/getAlby/hub) is a production application using LDK Node + Boltz Client for swap operations. This confirms the integration is not theoretical — it works in production.

## LDK Node Required Primitives

| Operation | LDK API | Status |
|-----------|---------|--------|
| Pay Lightning invoice | `bolt11_payment().send(&invoice, None)` | ✓ Available |
| Generate Lightning invoice | `bolt11_payment().receive(amount, desc, expiry)` | ✓ Available |
| Pay with custom preimage | `spontaneous_payment().send_with_preimage(preimage)` | ✓ Available |
| On-chain send | BDK wallet integration | ✓ Available |
| On-chain receive | BDK wallet address generation | ✓ Available |
| Script signing | BDK + bitcoin crate | ✓ Available |
| Event monitoring | `node.wait_next_event()` / `event_handled()` | ✓ Available |

**All required primitives exist.** No upstream changes needed.

## Swap Type Integration Details

### Submarine Swap (Chain → LN) — TRIVIAL

User wants to move on-chain BTC into Lightning channel capacity.

```rust
// 1. Generate invoice via LDK Node
let invoice = node.bolt11_payment().receive(
    amount_msat,
    "Boltz submarine swap",
    3600, // 1hr expiry
)?;

// 2. Call Boltz API — create submarine swap with invoice
let swap = boltz_api.create_submarine_swap(invoice.to_string())?;
// Returns: lockup_address, expected_amount, swap_id

// 3. Send on-chain BTC to lockup address (from external wallet or BDK)
let txid = bdk_wallet.send_to(swap.lockup_address, swap.expected_amount)?;

// 4. Boltz pays invoice → LDK receives payment
// Monitor via: node.wait_next_event() for PaymentReceived
// Or: WebSocket subscription on swap_id
```

**LDK requirement**: Just standard invoice generation. Nothing special.

### Reverse Swap (LN → Chain) — REQUIRES PREIMAGE CONTROL

User wants to drain outbound capacity and receive on-chain BTC (the primary channel management operation).

```rust
use rand::RngCore;
use sha2::{Sha256, Digest};

// 1. Generate preimage + hash
let mut preimage = [0u8; 32];
rand::thread_rng().fill_bytes(&mut preimage);
let preimage_hash = Sha256::digest(&preimage);

// 2. Generate keypair for claim script
let secp = Secp256k1::new();
let (secret_key, public_key) = secp.generate_keypair(&mut rand::thread_rng());

// 3. Call Boltz API — create reverse swap
let swap = boltz_api.create_reverse_swap(
    public_key,
    preimage_hash,
    amount_sats,
)?;
// Returns: invoice, lockup_address, timeout_block_height, redeem_script

// 4. VERIFY script matches expected HTLC construction
assert!(verify_swap_script(
    &swap.redeem_script,
    &preimage_hash,
    &public_key,
    swap.timeout_block_height,
));

// 5. Pay Boltz's invoice via LDK (reveals preimage to Boltz via HTLC)
node.bolt11_payment().send(&swap.invoice.parse()?, None)?;

// 6. Monitor for Boltz's on-chain lockup transaction
// (via Electrum/Esplora subscription on lockup_address)
let lockup_tx = monitor_for_transaction(swap.lockup_address).await?;

// 7. Claim on-chain funds by revealing preimage in witness
let claim_tx = construct_claim_transaction(
    lockup_tx,
    &preimage,
    &secret_key,
    destination_address,
)?;
broadcast_transaction(claim_tx)?;
```

**Critical LDK capability**: `spontaneous_payment().send_with_preimage()` — allows paying with a known preimage so user can claim the on-chain HTLC. Alternatively, for BOLT11 invoice payment the preimage is revealed through normal HTLC settlement.

### Chain Swap (Chain → Chain) — ON-CHAIN ONLY

No Lightning primitives needed — pure on-chain HTLC operations via BDK wallet.

## Alby Hub Reference Architecture

```
┌─────────────────────────────────────────┐
│                Alby Hub                  │
├─────────────────────────────────────────┤
│  swaps/swaps_service.go                 │
│  ├── lnClient (LDK Node abstraction)   │
│  ├── boltzApi (*boltz.Api)              │
│  └── boltzWs (*boltz.Websocket)         │
├─────────────────────────────────────────┤
│  SwapIn():                              │
│    invoice = lnClient.MakeInvoice()     │
│    swap = boltzApi.CreateSubmarineSwap() │
│    monitor(swap.id)                     │
│                                         │
│  SwapOut():                             │
│    preimage = rand.Read(32)             │
│    hash = sha256(preimage)              │
│    swap = boltzApi.CreateReverseSwap()  │
│    lnClient.SendPayment(swap.invoice)   │
│    claim_onchain(preimage)              │
└─────────────────────────────────────────┘
```

Alby uses the Go `boltz-client` library (`github.com/BoltzExchange/boltz-client/v2/pkg/boltz`) but only the API client and script packages — NOT the full daemon with CLN/LND integration.

## Recommended Integration for e# (Rust)

### Option A: boltz-rust crate (Recommended)

```toml
[dependencies]
boltz-rust = { git = "https://github.com/SatoshiPortal/boltz-rust" }
```

**Pros**: Pure Rust, matches stack, no FFI, WASM-capable
**Cons**: Less battle-tested than Go version, some incomplete features
**Status**: Used by Bull Bitcoin Mobile + Aqua Wallet

### Option B: Custom thin client over REST API

```rust
// Minimal implementation: just reqwest + bitcoin crate
// ~200-300 lines for reverse swap support
struct BoltzClient {
    base_url: String,
    http: reqwest::Client,
}

impl BoltzClient {
    async fn create_reverse_swap(&self, ...) -> Result<ReverseSwap>;
    async fn get_swap_status(&self, id: &str) -> Result<SwapStatus>;
}
```

**Pros**: Minimal dependencies, full control
**Cons**: Must implement script verification, claim tx construction
**Risk**: Boltz warns against this (fund loss if script handling is wrong)

### Option C: Run boltz-client daemon alongside LDK

```
boltzd --standalone  # No CLN/LND required
```

Then interact via gRPC from Rust (tonic client generated from proto).

**Pros**: Battle-tested, complete feature set
**Cons**: Go binary dependency, IPC overhead

## Integration Surface Summary

For e# with cdk-ldk-node, the minimum integration:

1. **boltz-rust** or custom REST client (swap creation + script verification)
2. **LDK Node** bolt11_payment (pay Boltz invoices, receive submarine swap payments)
3. **BDK wallet** (claim on-chain funds from reverse swaps)
4. **Electrum/Esplora** subscription (monitor lockup addresses)
5. **State persistence** (track in-flight swaps for recovery)

Total new code estimate: ~500-800 lines of Rust for a basic reverse swap flow.

## Risk Assessment

| Risk | Severity | Mitigation |
|------|----------|-----------|
| Preimage leak before claim | HIGH | Claim immediately after lockup confirmed |
| Script mismatch | MEDIUM | Always verify Boltz's script against local construction |
| Timeout expiry | MEDIUM | Monitor swap status, refund before deadline |
| LDK payment failure | LOW | Retry with backoff, swap refunds after timeout |
| Fee estimation error | LOW | Query Boltz fees fresh before each swap |

## See Also
- Boltz SDK integration patterns (multi-language)
- Boltz swap lifecycle protocol
- ldk-node-payment-event-glue (existing wiki — event handling)
- ldk-node-lsps-integration (existing wiki — alternative liquidity approach)
