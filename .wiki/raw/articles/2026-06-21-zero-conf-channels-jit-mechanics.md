---
title: "Zero-Conf Channels and JIT Mechanics: Trust Models and Implementation"
source: https://bitcoinops.org/en/topics/zero-conf-channels/
type: article
tags: [zero-conf, jit-channels, trust-model, ldk, implementation]
date: 2026-06-21
confidence: high
summary: "Technical explanation of zero-conf (turbo) channels: trust model (funder bears no risk, acceptor trusts funder), protocol standardization (BOLTs #910, SCID aliases), implementation across LDK/CLN/LND, and integration with JIT channel flows."
---

# Zero-Conf Channels and JIT Mechanics

## Zero-Conf (Turbo) Channels

Zero-conf channels are single-funded channels where the funder provides initial funds before the open transaction confirms on-chain. The channel is usable immediately.

### Trust Model

- **Funder (LSP)**: Bears NO risk — they funded the channel and won't double-spend their own money
- **Acceptor (client)**: Must trust the funder won't double-spend the funding transaction
- **Economic incentive**: Funder has their own capital at stake in the channel and reputation as a service provider

> "Those funds are not secure until the channel open transaction receives a sufficient number of confirmations, so there's no risk to the acceptor spending some of those funds back through the funder using the standard LN protocol."

### Key Nuance for JIT Channels

In LSPS2 JIT flows, the **LSP is the funder** and the **client is the acceptor**:
- The risk is that the LSP could double-spend the funding tx after receiving payment
- But the LSP has economic incentive NOT to (reputation, ongoing revenue from the channel)
- Client can choose to wait for confirmations before releasing preimage ("LSP trusts client" mode)
- Or client can release preimage immediately ("client trusts LSP" mode) for faster UX

## Protocol Standardization

### BOLTs #910: option_zeroconf

Added the `option_zeroconf` feature bit. Channels advertise zero-conf support during negotiation.

### SCID Aliases (LDK #1311)

Enable routing before on-chain confirmation:
- Channel gets a "fake" SCID (short channel ID) that works for routing
- Real SCID only available after funding tx confirms and gets a block position
- Alias SCID allows immediate payment forwarding through the unconfirmed channel

### Combined with option_scid_alias

LSPS2 requires both:
- `option_scid_alias`: Required for all JIT channels
- `announce_channel=false`: JIT channels are private (no gossip announcement)

## Implementation Timeline

| Implementation | Version | Date |
|---------------|---------|------|
| LDK #1078 | channel_type negotiation for zero-conf | 2022 |
| LDK #1311 | SCID alias support | 2022 |
| LDK #1401 | Full zero-conf support | 2022 |
| Core Lightning | 0.12 | 2022 |
| LND | 0.15.1-beta | 2022 |

All three major implementations added zero-conf support in 2022, enabling the LSP ecosystem.

## JIT Channel Full Flow (Technical)

### Step 1: Setup

LSP creates an "intercept SCID" — a fake SCID that, when targeted by a payment, triggers HTLC interception rather than normal routing.

In LDK: `ChannelManager::get_intercept_scid()` with `UserConfig::accept_intercept_htlcs = true`

### Step 2: Invoice Generation

Client calls `lsps2.buy()` and gets a `jit_channel_scid`. Client creates a BOLT11 invoice with route hint: `[LSP_node_id, jit_channel_scid, cltv_delta, fee]`.

### Step 3: Payment Routing

Payer routes payment toward the LSP, with final hop targeting the fake SCID. LSP receives the HTLC(s).

### Step 4: HTLC Interception

In LDK, the `HTLCIntercepted` event fires with:
- `intercept_id`: Handle for this HTLC
- `requested_next_hop_scid`: The fake SCID (matches jit_channel_scid)
- `payment_hash`: Payment hash
- `inbound_amount_msat`: What arrived
- `expected_outbound_amount_msat`: What payer intended for client

### Step 5: Channel Opening

LSP initiates BOLT2 channel establishment to the client:
- Sends `open_channel` with `option_scid_alias` + `announce_channel=false`
- Client responds with `accept_channel` + `funding_signed`
- LSP broadcasts funding transaction
- LSP sends `channel_ready` (using SCID alias, not waiting for on-chain confirmation)

### Step 6: Payment Forwarding

LSP calls `forward_intercepted_htlc` with:
- Reduced amount (original - opening_fee) via `extra_fee` TLV (type 65537)
- Target: the newly opened channel's alias SCID

Client receives the forwarded HTLC(s), verifies the fee deduction matches agreed terms, and claims the payment by revealing the preimage.

### Step 7: Post-Opening

- Channel is now a normal Lightning channel
- Client uses the alias SCID in future invoices
- Standard routing fees apply (no more JIT opening fees)
- Channel persists until closed by either party or lease expires

## MPP (Multi-Path Payment) Handling

For multipath payments, the LSP must aggregate parts before opening the channel:

- **"MPP+fixed-invoice" mode**: Known total amount, multiple HTLCs allowed. LSP collects parts for up to 90 seconds before triggering channel open.
- **"no-MPP+var-invoice" mode**: Unknown amount, single HTLC only. Channel opens immediately on first HTLC.

Fee is calculated on total payment size (all parts combined), then deducted proportionally across forwarded HTLCs.

## Challenges

### V3 Transaction Topology
V3 (TRUC) transactions create security complications for zero-conf channels because they restrict child transaction topology, potentially interfering with fee-bumping of unconfirmed funding transactions.

### Dual-Funded Zero-Conf
When both parties contribute funds, zero-conf has additional challenges:
- Both parties need to trust each other not to double-spend
- More complex trust model than single-funder case
- Not commonly used in LSP context (LSP typically funds alone)

### Fee Environment
High on-chain fees can make JIT channel opens uneconomical:
- If opening fee exceeds payment amount, the flow fails
- LSPS2 has `min_payment_size_msat` to prevent this
- Zeus notes fees "vary based on block space demand"
