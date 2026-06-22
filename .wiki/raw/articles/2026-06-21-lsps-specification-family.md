---
title: "LSPS Specification Family (bLIP-50/51/52/55)"
source: https://github.com/lightning/blips
type: article
tags: [lsp, lsps, specifications, jit-channels, channel-purchase, webhooks, protocol]
date: 2026-06-21
confidence: high
summary: "The four finalized Lightning Service Provider Specifications defining transport (LSPS0), channel purchase (LSPS1), JIT channels (LSPS2), and webhook notifications (LSPS5) — all standardized as bLIPs in December 2024."
---

# LSPS Specification Family

The Lightning Service Provider Specifications (LSPS) are a standardized set of protocols enabling interoperability between Lightning wallets and liquidity providers. Originally developed at github.com/BitcoinAndLightningLayerSpecs/lsp (archived January 2025), they were formalized as bLIPs (Bitcoin Lightning Improvement Proposals) under the lightning/blips repository.

## LSPS0 / bLIP-50: Transport Layer

**Author**: ZmnSCPxj jxPCSnmZ | **Status**: Active (finalized December 2024)

Defines JSON-RPC 2.0 protocol spoken over BOLT8 peer-to-peer messages (message ID 37913). The LSP acts as server, client as consumer — all communication uses existing Lightning Network transport (no HTTP/gRPC dependency).

### Key Design Decisions

- **Feature bit 729** (`option_supports_lsps`) advertised by LSPs in `node_announcement` gossip — enables discovery via Lightning gossip protocol
- **Protocol discovery**: `lsps0.list_protocols` method returns which LSPS specs an LSP supports
- **Method naming**: `lsps[number].method_name` (snake_case)
- **Error code allocation**: Each LSPS gets 100 codes (LSPS0: 0-99, LSPS1: 100-199, LSPS2: 200-299)
- **Versioning**: Backwards-compatible extensions only — new optional params, new result fields, new methods. Breaking changes require new LSPS numbers.

### Common Data Schemas

- Monetary amounts: JSON strings with `_msat`/`_sat` suffixes
- Feerates: JSON integers (sats/kWU)
- Proportional rates: JSON integers (PPM — parts per million)
- SCIDs: `BBBxTTTxOOO` format
- Public keys: 66-char lowercase hex (compressed SECP256K1)
- Datetimes: ISO 8601 `YYYY-MM-DDThh:mm:ssZ`
- Binary blobs: Base64 RFC 4648 with padding
- Outpoints: `txid:output_index`
- Signatures: zbase32 format

### Message Handling

- Single complete UTF-8 JSON objects per message — no batching, no fragments, no null bytes
- Clients use high-entropy string IDs (UUIDs or 80+ bits random)
- Named parameters only (no positional)
- LSP may respond out-of-order
- Level-triggered notifications resent on reconnection for reliability
- Unknown params trigger `-32602` with `unrecognized` array

### Reference Implementation

`lightning-liquidity` crate in the LDK/rust-lightning repository.

---

## LSPS1 / bLIP-51: Channel Request (Purchase)

**Author**: Severin Buhler (Synonym) | **Status**: Active (finalized December 2024)

Standardized API for wallets to **purchase** a channel directly from an LSP. This is a pre-payment model — client pays upfront, LSP delivers a channel.

### Trust Model

Non-atomic: "the client trusts the LSP to deliver the promised goods." This is explicitly acknowledged in the spec.

### Protocol Flow

1. **`lsps1.get_info`** — Discover LSP capabilities:
   - Min/max channel sizes, balance constraints
   - `supports_zero_channel_reserve`
   - `max_channel_expiry_blocks`
   - Confirmation requirements

2. **`lsps1.create_order`** — Create channel purchase:
   - `lsp_balance_sat`: LSP's contribution (inbound liquidity for client)
   - `client_balance_sat`: Client's initial funding (push amount)
   - `required_channel_confirmations`: Blocks before `channel_ready`
   - `funding_confirms_within_blocks`: Max confirmation timeline
   - `channel_expiry_blocks`: Guaranteed channel duration
   - `announce_channel`: Public or private
   - `token`: Optional coupon/auth code
   - `refund_onchain_address`: For failed-order refunds

3. **Payment** via one of three methods:
   - **BOLT11 hold invoices**: Preimage withheld until channel confirms. States: EXPECT_PAYMENT → HOLD → PAID
   - **BOLT12 offers**: Same state transitions
   - **On-chain**: With optional 0-conf via `min_fee_for_0conf` (high fee rate enables instant acceptance)

4. **Channel Opening**:
   - LSP awaits peer connection
   - Respects `announce_channel` designation
   - Minimum capacity = `lsp_balance_sat` + `client_balance_sat`
   - Pushes exactly `client_balance_sat` to client
   - Uses sufficient on-chain fees for `funding_confirms_within_blocks`
   - May batch multiple openings in single transactions

### Fee Structure

`fee_total_sat` + `client_balance_sat` = `order_total_sat`

Refund on overpayment: `order_total_sat - (transaction_size × onchain_fee_rate)`

### Error Codes

- -32602: invalid params
- 001: client rejected
- 100: order violates options
- 101: order not found
- 102: token expired

---

## LSPS2 / bLIP-52: JIT (Just-In-Time) Channel Negotiation

**Author**: ZmnSCPxj jxPCSnmZ | **Status**: Active (finalized December 2024)

The core specification for onboarding new Lightning users. A channel is opened **in response to an incoming payment** — the client pays for inbound liquidity via fee deduction from the first received payment.

### Trust Models

1. **"LSP trusts client" (default)**: LSP broadcasts funding tx immediately after `funding_signed`. Client controls trust by deciding whether to accept 0-conf or wait for N confirmations before releasing preimage.

2. **"Client trusts LSP"**: Client releases preimage immediately upon HTLC commitment. LSP may delay funding broadcast.

### Protocol Flow

1. **`lsps2.get_info`** (optional token param) → LSP returns `opening_fee_params_menu` containing fee schedules

2. **`lsps2.buy`** with selected `opening_fee_params` and desired `payment_size_msat` → LSP validates and returns:
   - `jit_channel_scid` (fake SCID for route hints)
   - `lsp_cltv_expiry_delta`

3. **Client generates BOLT11 invoice** with LSP node ID and `jit_channel_scid` as route hint. Invoice expiry must not exceed `valid_until`.

4. **Payer sends HTLC(s)** toward `jit_channel_scid`. LSP intercepts, verifies amounts within validity window.

5. **LSP initiates channel opening** (BOLT2) with:
   - `option_scid_alias` (required)
   - `announce_channel=false`
   - Client confirms with `funding_signed`

6. **LSP broadcasts funding tx**, sends `channel_ready`, forwards payment minus opening_fee via `extra_fee` TLV (type 65537, defined in bLIP-25).

7. **Client claims payment**. Protocol concludes.

### Fee Calculation

```
opening_fee = max(min_fee_msat, (payment_size_msat * proportional + 999999) / 1000000)
```

With explicit 64-bit overflow detection required. The fee must be strictly less than `payment_size_msat`.

### Fee Parameters Menu

Each entry contains:
- `min_fee_msat`: Minimum fee floor
- `proportional`: PPM rate
- `valid_until`: ISO 8601 validity window
- `min_lifetime`: Blocks LSP commits to keeping channel open
- `max_client_to_self_delay`: Maximum client HTLC timeout
- `min_payment_size_msat` / `max_payment_size_msat`: Bounds
- `promise`: HMAC/signature commitment to parameters (enables stateless LSP operation)

Menu must have strictly monotonic fee increases (transparency requirement).

### MPP Handling

Two invoice modes:
- **"MPP+fixed-invoice"**: Known amount, multipath allowed. LSP aggregates parts for up to 90 seconds.
- **"no-MPP+var-invoice"**: Variable amount, single path only.

### Post-Opening

Client uses the negotiated `alias` SCID for subsequent invoices with standard channel fee rates. The JIT mechanism only applies to the first payment.

### Error Codes

- 200: `unrecognized_or_stale_token`
- 201: `invalid_opening_fee_params`
- 202: `payment_size_too_small`
- 203: `payment_size_too_large`
- `temporary_channel_failure`: MPP timeout or disconnect
- `unknown_next_peer`: Validity expired or insufficient aggregated payment

---

## LSPS5 / bLIP-55: Webhook Registration

**Author**: ZmnSCPxj jxPCSnmZ | **Status**: Active (finalized as bLIP-55)

Solves the mobile wallet problem: suspended apps lose TCP connections and can't receive payments or notifications. LSP registers HTTPS webhooks to send signed push notifications when client is offline.

### Protocol

**Registration API:**
- `lsps5.set_webhook`: Register/update webhook URL
- `lsps5.list_webhooks`: List registered webhooks
- `lsps5.remove_webhook`: Remove a webhook

**Notification Methods:**
- `lsps5.webhook_registered`: Confirmation of registration
- `lsps5.payment_incoming`: Incoming payment while client offline
- `lsps5.expiry_soon`: Channel or HTLC expiration warning
- `lsps5.liquidity_management_request`: LSP needs client online for channel operations
- `lsps5.onion_message_incoming`: Onion message received

### Security

- Notifications cryptographically signed by LSP node ID (LN signature format)
- Anti-replay: timestamp within 10 minutes + signature deduplication
- LSPs must persist webhooks 7+ days without channels, indefinitely while channels exist

### Privacy Considerations

- Push notification surveillance concerns addressed with encryption recommendations
- Rate limiting: LSP must avoid duplicate notifications of same method while client is offline

### Delivery Chain

Client → LSP → Notification Delivery Service → Mobile OS Push Server → Client wake

---

## Ecosystem Context

### Participating Organizations

~130 members in the LSP working group including: Synonym (Blocktank), Breez, C= (cequals/ZmnSCPxj), Bolt Observer, Blockstream, Boltz, Spiral, Mutiny, Lightning Labs, LNetwork+, Amboss.

### Spec Numbering

- LSPS0 → bLIP-50 (Transport)
- LSPS1 → bLIP-51 (Channel Purchase)
- LSPS2 → bLIP-52 (JIT Channels)
- LSPS3/4: Never finalized or withdrawn
- LSPS5 → bLIP-55 (Webhooks)

### Working Group

Met bi-weekly (Thursdays, 14:00 UTC). Telegram at t.me/LSPstandards. Repository archived January 10, 2025; specs now maintained as bLIPs only.
