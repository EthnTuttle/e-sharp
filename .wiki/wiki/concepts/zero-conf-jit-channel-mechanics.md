---
title: "Zero-Conf and JIT Channel Mechanics"
type: concept
tags: [zero-conf, jit-channels, htlc-interception, ldk, trust-model]
created: 2026-06-21
updated: 2026-06-21
confidence: high
sources:
  - raw/articles/2026-06-21-zero-conf-channels-jit-mechanics.md
  - raw/articles/2026-06-21-lsps-specification-family.md
  - raw/articles/2026-06-21-lightning-liquidity-crate.md
---

# Zero-Conf and JIT Channel Mechanics

JIT (Just-In-Time) channels are the core mechanism for onboarding Lightning users without requiring them to have existing channels or on-chain funds. They combine zero-conf channel opening with HTLC interception to create channels on-demand when a payment arrives.

## Zero-Conf Trust Model

- **Funder (LSP)**: Bears no risk — won't double-spend their own capital
- **Acceptor (client)**: Must trust funder won't double-spend funding tx
- **Economic incentive**: LSP has reputation and ongoing revenue at stake

Standardized as BOLTs #910 (`option_zeroconf`) with SCID alias support (LDK #1311) enabling routing before on-chain confirmation.

## JIT Channel Flow (LSPS2)

```
Payer → LSP (intercepts HTLC at fake SCID)
                ↓
         Opens 0-conf channel to Client
                ↓
         Forwards payment - opening_fee
                ↓
Client receives payment via new channel
```

### Detailed Steps

1. **Client calls `lsps2.buy()`** → LSP returns `jit_channel_scid` (fake SCID)
2. **Client creates invoice** with route hint: `[LSP_pubkey, jit_channel_scid]`
3. **Payer routes** toward fake SCID → LSP intercepts HTLC
4. **LSP opens channel** (BOLT2 with `option_scid_alias` + `announce_channel=false`)
5. **LSP forwards payment** minus fee via `extra_fee` TLV (type 65537)
6. **Client claims** payment, channel becomes permanent

## HTLC Interception in LDK

The programmatic mechanism enabling JIT channels:

```rust
// Create fake SCID for interception
let scid = channel_manager.get_intercept_scid();
// Config: UserConfig { accept_intercept_htlcs: true, .. }

// Event fires when payment arrives at fake SCID
Event::HTLCIntercepted {
    intercept_id,
    requested_next_hop_scid,  // matches our fake SCID
    payment_hash,
    inbound_amount_msat,
    expected_outbound_amount_msat,  // can forward less (fee)
}

// After opening channel:
channel_manager.forward_intercepted_htlc(
    intercept_id, next_channel_id, reduced_amount
);
```

The event is **persistent** — replayed after failures across restarts.

## Fee Calculation

```
opening_fee = max(min_fee_msat, (payment_size_msat × proportional + 999999) / 1000000)
```

- 64-bit overflow detection required
- Fee must be strictly less than payment_size_msat
- `promise` field: HMAC commitment enabling stateless LSP operation

## MPP Handling

- **Fixed-amount invoices**: LSP aggregates multipath parts for up to 90 seconds
- **Variable-amount invoices**: Single HTLC only (no MPP)

## Trust Model Options

| Mode | Who trusts whom | UX | Risk |
|------|----------------|-----|------|
| "LSP trusts client" (default) | LSP broadcasts immediately, client waits for confirms | Slower but safer for client | LSP bears double-spend risk (minimal) |
| "Client trusts LSP" | Client releases preimage immediately | Instant | Client trusts LSP won't steal funding |

## Implementation Support (2022)

All major implementations: LDK #1401, Core Lightning 0.12, LND 0.15.1-beta.

## Challenges

- **V3 transactions**: Topology restrictions may interfere with fee-bumping unconfirmed funding
- **High-fee environment**: JIT channel cost can exceed small payment amounts
- **90-second MPP window**: Slow payers may time out

## See Also

- [[lsps-protocol-stack]] — Full LSPS specification family
- [[lsp-economics-and-fee-models]] — Real-world fee data
- [[ldk-node-payment-event-glue]] — How LDK Node handles payment events
