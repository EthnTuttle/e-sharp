---
title: "CDK-Bark and Cashu↔Ark Integration Patterns"
source: https://github.com/thesimplekid/cdk-bark-payment-procssor
type: article
tags: [cashu, cdk, bark, ark, melt, integration, payment-processor]
summary: "Working Cashu-Ark integrations: cdk-bark-payment-processor (gRPC, by CDK maintainer), Minerva Mint (Ark-backed Cashu with PoR), and the NUT specification refactoring that enables method-agnostic melt operations. CDK's MintPayment trait and Custom payment method variant provide the extension points."
credibility: high
ingested: 2026-06-27
---

# CDK-Bark and Cashu↔Ark Integration Patterns

## Protocol Support: NUT Specifications

The Cashu spec was refactored (PR #258, June 2025) to decouple mint/melt from specific payment rails:

```
POST /v1/melt/quote/{method}
GET  /v1/melt/quote/{method}/{quote_id}
POST /v1/melt/{method}
```

Currently defined methods: bolt11 (NUT-23), bolt12 (NUT-25), onchain (NUT-30).
No NUT yet defines "ark" but architecture supports via PaymentMethod::Custom(String).

Mint info (NUT-06) advertises supported methods:
```json
"nuts": {
  "5": {
    "methods": [
      {"method": "bolt11", "unit": "sat"},
      {"method": "ark", "unit": "sat", "min_amount": 1000}
    ]
  }
}
```

## CDK Backend Architecture

CDK defines `MintPayment` trait (in cdk-common) with ~8 async methods:

```rust
#[async_trait]
pub trait MintPayment {
    async fn get_settings(&self) -> Result<SettingsResponse>;
    async fn get_payment_quote(&self, unit, options) -> Result<PaymentQuoteResponse>;
    async fn make_payment(&self, unit, options) -> Result<MakePaymentResponse>;
    async fn check_outgoing_payment(&self, id) -> Result<MakePaymentResponse>;
    // ... plus incoming payment + event stream
}
```

Payment dispatch supports Custom variant:
```rust
pub enum OutgoingPaymentOptions {
    Bolt11(Box<Bolt11OutgoingPaymentOptions>),
    Bolt12(Box<Bolt12OutgoingPaymentOptions>),
    Custom(Box<CustomOutgoingPaymentOptions>),  // method: String + extra_json
    Onchain(Box<OnchainOutgoingPaymentOptions>),
}
```

Two paths to add Ark:
1. **External gRPC payment processor** (preferred) — implement CdkPaymentProcessor gRPC service
2. **In-tree crate** (like cdk-cln, cdk-bdk) — implement MintPayment directly

## Existing Implementations

| Repository | Approach | Status |
|---|---|---|
| **thesimplekid/cdk-bark-payment-procssor** | gRPC processor wrapping bark-wallet | Active, by CDK collaborator |
| **Codepocketdev/cdk-bark** | Standalone CDK crate; arkoor + LN fallback | Complete (PR #2145 closed in favor of processor) |
| **Z0rlord/minervamnt** | Full Cashu mint backed by VTXOs with PoR/PoL | Active |
| **d4rp4t/cashu-arkade-lightning-procesor** | Routes through Boltz swaps | Experimental |
| **supertestnet/arkash** | Self-custodial ecash via Ark | Demo |

## cdk-bark-payment-processor

By thesimplekid (CDK core maintainer). Implements CDK's external gRPC payment processor pattern:
- Routes to arkoor (zero-fee) when recipient provides Ark address
- Falls back to Ark-to-Lightning gateway (~20 sat flat fee) for BOLT11
- Tested on mainnet with ark.second.tech

## Minerva Mint

Standalone Ark-backed Cashu mint with Proof of Reserves invariant:
```
outstanding_ecash_msat <= allocated_vtxo_msat <= active_vtxo_msat
```

## "Melt to Ark" Technical Flow

**Step 1 — Quote:** User sends `POST /v1/melt/quote/ark` with their `ark1...` address.
Mint returns quote with fee_reserve and state=UNPAID.

**Step 2 — Execute:** User sends `POST /v1/melt/ark` with quote ID + input proofs.
Mint marks proofs PENDING.

**Step 3 — Settlement:** Mint's Ark wallet sends VTXO to user's address:
- OOR (arkoor): Instant collaborative transfer. Trust-based finality.
- In-round: Included in next round (~30s session + 1 block). Trustless finality.

**Step 4 — Confirmation:** Quote → PAID. Proofs permanently burned.

## Atomicity Challenge

Lightning's preimage serves as both settlement AND proof (zero trust window).
Ark has no equivalent single cryptographic artifact.

| Challenge | Mitigation |
|-----------|------------|
| No preimage equivalent | Saga pattern with rollback (CDK approach) |
| Settlement latency | Async by default (like NUT-30 onchain) |
| VTXO expiry | Automated refresh scheduler |
| ASP dependency | Same-ASP requirement or Lightning bridge |
| OOR double-spend | Accept trust window or wait for round confirmation |

Potential atomic swap via NUT-14 + VHTLC:
1. Lock ecash via NUT-14 HTLC (hash H, timelock T1)
2. Lock Ark VTXO via VHTLC (same hash H, shorter timelock T2)
3. Recipient claims VTXO by revealing preimage
4. Mint uses preimage to unlock ecash proofs
Gap: NUT-14 uses SHA-256, Ark VHTLC uses RIPEMD160(SHA256())

## Related Ecosystem PRs

- cashubtc/cdk PR #2128: Proof-of-Reserves /audit endpoint for Bark-backed mints
- cashubtc/nuts PR #388: Proof of Liabilities spec (Ark makes PoR trivial via self-spend attestation)
- cashubtc/nuts PR #382: Custom payment methods (methods not defined in any NUT)
- BoltzExchange/boltz-backend PR #1087: ARK swaps via vHTLC lifecycle

## What's Missing for Formal "NUT-XX: Ark Payment Method"

| Component | Status |
|-----------|--------|
| Protocol extensibility (method-agnostic NUT-05) | Done |
| CDK trait support (MintPayment + Custom) | Done |
| Ark address format (BOAT-0001) | Done (bech32m ark1...) |
| Working implementation (gRPC processor) | Done |
| Formal NUT spec for Ark method | Not yet written |
| BIP-321 ark= parameter registration | Draft only (BOAT-0021) |
| Atomicity solution (preimage-equivalent) | Unsolved (saga workarounds) |
| Multi-ASP routing | Not addressed |
