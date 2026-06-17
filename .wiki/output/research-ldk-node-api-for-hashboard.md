# Research: ldk-node 0.7.0 API for Hashboard Operator Dashboard

Date: 2026-06-17

## Overview

This document analyzes the ldk-node 0.7.0 API surface to identify features currently exposed through ehash-mint's `ldk_management.rs` endpoints versus what additional capabilities are available for the hashboard operator dashboard.

## Current State: What ehash-mint Already Exposes

The `ldk_management.rs` module (at `crates/ehash-mint/src/http/ldk_management.rs`) exposes 8 endpoints:

| Endpoint | Method | Purpose |
|----------|--------|---------|
| `/v1/ldk/info` | GET | Node ID, listen addresses, channel count, balances |
| `/v1/ldk/channels` | GET | Channel list (capacity, local/remote balance, usability) |
| `/v1/ldk/peers` | GET | Peer list with connection status |
| `/v1/ldk/peers/connect` | POST | Connect to a peer |
| `/v1/ldk/channels/open` | POST | Open a new channel (announced or private) |
| `/v1/ldk/channels/close` | POST | Close a channel (cooperative or force) |
| `/v1/ldk/wallet/address` | GET | Generate new on-chain funding address |
| `/v1/ldk/wallet/balance` | GET | On-chain and Lightning balance |

## What ldk-node 0.7.0 Offers (Not Yet Exposed)

### 1. Payment History and Details

The `Node` struct exposes:
- `list_payments()` - All payment history
- `list_payments_with_filter(predicate)` - Filtered payments (by direction, status, kind, etc.)
- `payment(&PaymentId)` - Single payment lookup
- `remove_payment(&PaymentId)` - Delete a payment record

Each `PaymentDetails` includes:
- `id: PaymentId`
- `kind: PaymentKind` (Bolt11, Bolt12Offer, Bolt12Refund, Spontaneous, Onchain, Bolt11Jit)
- `amount_msat: Option<u64>`
- `fee_paid_msat: Option<u64>`
- `direction: PaymentDirection` (Inbound/Outbound)
- `status: PaymentStatus` (Pending/Succeeded/Failed)
- `latest_update_timestamp: u64`

The cdk-ldk-node web interface already demonstrates paginated payment listing with filters (all/incoming/outgoing) in `web/handlers/payments.rs`.

### 2. Node Status and Sync Information

`node.status()` returns `NodeStatus`:
- `is_running: bool`
- `current_best_block` (height + hash)
- `latest_lightning_wallet_sync_timestamp`
- `latest_onchain_wallet_sync_timestamp`
- `latest_fee_rate_cache_update_timestamp`
- `latest_rgs_snapshot_timestamp`
- `latest_pathfinding_scores_sync_timestamp`
- `latest_node_announcement_broadcast_timestamp`
- `latest_channel_monitor_archival_height`

This is critical for operator health monitoring.

### 3. Extended Channel Details

The `ChannelDetails` struct has many more fields than currently exposed:
- `funding_txo: Option<OutPoint>` - Funding transaction
- `short_channel_id: Option<u64>` - SCID for routing
- `feerate_sat_per_1000_weight: u32` - Current fee rate
- `confirmations_required: Option<u32>`
- `confirmations: Option<u32>` - Current confirmations
- `is_outbound: bool` - Who initiated
- `is_announced: bool` - Public vs private
- `config: ChannelConfig` - Fee and CLTV settings
- `unspendable_punishment_reserve: Option<u64>`
- `next_outbound_htlc_limit_msat: u64`
- `next_outbound_htlc_minimum_msat: u64`
- `force_close_spend_delay: Option<u16>`
- `counterparty_forwarding_info_*` fields

### 4. Channel Configuration / Fee Management

`node.update_channel_config(user_channel_id, counterparty_node_id, config)` allows updating:
- `forwarding_fee_proportional_millionths: u32`
- `forwarding_fee_base_msat: u32`
- `cltv_expiry_delta: u16`
- `max_dust_htlc_exposure`
- `force_close_avoidance_max_fee_satoshis: u64`
- `accept_underpaying_htlcs: bool`

### 5. BOLT12 Offers and Payments

Via `node.bolt12_payment()`:
- `receive(amount_msat, description, expiry, quantity)` - Create fixed-amount offer
- `receive_variable_amount(description, expiry)` - Create variable-amount offer
- `send(offer, quantity, payer_note, route_params)` - Pay a BOLT12 offer
- `send_using_amount(offer, amount, quantity, payer_note, route_params)` - Pay variable offer
- `initiate_refund(amount_msat, expiry, quantity, payer_note)` - Create a refund
- `request_refund_payment(refund)` - Respond to a refund request
- `receive_async()` - Create async-receivable offer (for offline nodes)

### 6. Spontaneous (Keysend) Payments

Via `node.spontaneous_payment()`:
- `send(amount_msat, node_id, route_params)` - Basic keysend
- `send_with_custom_tlvs(amount_msat, node_id, route_params, tlvs)` - Keysend with TLVs
- `send_with_preimage(amount_msat, node_id, preimage, route_params)` - Keysend with known preimage
- `send_probes(amount_msat, node_id)` - Probe route viability

### 7. BOLT11 Probing

Via `node.bolt11_payment()`:
- `send_probes(invoice)` - Probe an invoice route
- `send_probes_using_amount(invoice, amount)` - Probe with custom amount

### 8. Network Graph

Via `node.network_graph()`:
- `list_channels()` - All known SCIDs in the gossip graph
- `channel(scid)` - Channel info (nodes, fee policies, capacity)
- `list_nodes()` - All known node IDs
- `node(node_id)` - Node info (alias, addresses, features)

### 9. On-chain Operations

Via `node.onchain_payment()`:
- `send_to_address(address, amount, fee_rate)` - Send BTC
- `send_all_to_address(address, retain_reserve, fee_rate)` - Drain wallet
- `new_address()` - Generate receive address

### 10. Detailed Balance Breakdown

`node.list_balances()` returns `BalanceDetails` with:
- `total_onchain_balance_sats`
- `spendable_onchain_balance_sats`
- `total_anchor_channels_reserve_sats`
- `total_lightning_balance_sats`
- `lightning_balances: Vec<LightningBalance>` - Per-channel/HTLC breakdown
- `pending_balances_from_channel_closures: Vec<PendingSweepBalance>`

### 11. Message Signing

- `node.sign_message(msg)` - ECDSA sign with node key
- `node.verify_signature(msg, sig, pubkey)` - Verify signature

### 12. Channel Splicing (ldk-node 0.7.0)

- `node.splice_in(user_channel_id, counterparty, amount_sats, ...)` - Add funds to existing channel
- `node.splice_out(user_channel_id, counterparty, amount_sats, address)` - Remove funds from channel

### 13. Wallet Sync

- `node.sync_wallets()` - Force an immediate sync of on-chain and Lightning wallets

### 14. Unified QR

Via `node.unified_qr_payment()`:
- `receive(amount_sats, description, expiry)` - BIP21 URI with bolt11 + bolt12 fallback
- `send(uri_str)` - Pay a unified QR (tries bolt12, then bolt11, then on-chain)

### 15. LSPS1 Liquidity

Via `node.lsps1_liquidity()`:
- `request_channel(lsp_node_id, params)` - Request inbound liquidity
- `check_order_status(order_id)` - Check liquidity order status

## What CdkLdkNode Wrapper Already Exposes

The `CdkLdkNode` struct (in `forks/cdk/crates/cdk-ldk-node/src/lib.rs`) wraps `ldk_node::Node` with:
- `node()` -> `Arc<Node>` - Direct access to underlying node (used by ldk_management.rs)
- `start_ldk_node()` / `stop_ldk_node()` - Lifecycle management
- `handle_events()` - Event loop (PaymentReceived notifications)
- MintPayment trait implementation (create_incoming_payment_request, make_payment, etc.)

The web interface (in `forks/cdk/crates/cdk-ldk-node/src/web/`) already demonstrates:
- Dashboard with usage metrics (24h inflow/outflow)
- Payment history with pagination and filtering
- BOLT11/BOLT12 invoice creation and payment
- On-chain send/receive with confirmation flow
- Channel open/close (cooperative and force)

Since ldk_management.rs accesses `state.ldk_node.node()` directly, ALL ldk-node APIs are accessible without modifying CdkLdkNode itself.

## Recommended New Endpoints for ehash-mint

### Priority 1: Essential for Operator Dashboard

| Endpoint | Method | ldk-node API | Rationale |
|----------|--------|--------------|-----------|
| `/v1/ldk/status` | GET | `node.status()` | Health monitoring: sync timestamps, block height, running state |
| `/v1/ldk/payments` | GET | `node.list_payments_with_filter()` | Payment history with pagination and filter params (?direction=inbound&status=succeeded&limit=50&offset=0) |
| `/v1/ldk/payments/{id}` | GET | `node.payment(&id)` | Single payment detail lookup |
| `/v1/ldk/balances` | GET | `node.list_balances()` | Full balance breakdown including lightning_balances per channel and pending sweeps |

### Priority 2: Important for Channel Operations

| Endpoint | Method | ldk-node API | Rationale |
|----------|--------|--------------|-----------|
| `/v1/ldk/channels/config` | POST | `node.update_channel_config()` | Update forwarding fees, CLTV delta per channel |
| `/v1/ldk/channels/{id}` | GET | `node.list_channels()` filtered | Full channel details (feerate, SCID, config, reserves) |
| `/v1/ldk/wallet/send` | POST | `node.onchain_payment().send_to_address()` | Send on-chain BTC |
| `/v1/ldk/wallet/sync` | POST | `node.sync_wallets()` | Force wallet resync |

### Priority 3: Payment Operations

| Endpoint | Method | ldk-node API | Rationale |
|----------|--------|--------------|-----------|
| `/v1/ldk/bolt12/offer` | POST | `node.bolt12_payment().receive()` | Create BOLT12 offer for receiving |
| `/v1/ldk/bolt12/send` | POST | `node.bolt12_payment().send()` | Pay a BOLT12 offer |
| `/v1/ldk/bolt11/invoice` | POST | `node.bolt11_payment().receive()` | Create BOLT11 invoice |
| `/v1/ldk/bolt11/send` | POST | `node.bolt11_payment().send()` | Pay a BOLT11 invoice |
| `/v1/ldk/keysend` | POST | `node.spontaneous_payment().send()` | Send keysend payment |

### Priority 4: Advanced / Nice-to-Have

| Endpoint | Method | ldk-node API | Rationale |
|----------|--------|--------------|-----------|
| `/v1/ldk/graph/node/{id}` | GET | `node.network_graph().node()` | Look up node alias/addresses |
| `/v1/ldk/graph/channel/{scid}` | GET | `node.network_graph().channel()` | Look up channel routing info |
| `/v1/ldk/channels/splice-in` | POST | `node.splice_in()` | Add capacity to existing channel |
| `/v1/ldk/channels/splice-out` | POST | `node.splice_out()` | Remove capacity from channel |
| `/v1/ldk/sign` | POST | `node.sign_message()` | Sign message with node key |
| `/v1/ldk/bolt11/probe` | POST | `node.bolt11_payment().send_probes()` | Probe route before paying |
| `/v1/ldk/unified-qr` | POST | `node.unified_qr_payment().receive()` | Generate BIP21 + LN unified QR |

## Limitations and Caveats

1. **No persistent forwarding stats**: ldk-node does not persistently track forwarding statistics (total routed volume, earned fees over time). The `PaymentForwarded` event fires in real-time but is not stored in the payment store. To track forwarding revenue, the operator would need to subscribe to events and maintain their own database. This is a known limitation.

2. **Payment list performance**: `list_payments()` loads all payments from disk. For nodes with many payments, the paginated filter approach (as demonstrated in the cdk-ldk-node web UI) is the right pattern. Consider server-side cursor-based pagination.

3. **Channel config updates require peer connection**: `update_channel_config()` will fail if the counterparty is disconnected, as it needs to send an update message.

4. **Splicing is new in 0.7.0**: Channel splicing (`splice_in`/`splice_out`) is a relatively new feature and may not be widely supported by counterparty nodes yet. It requires both sides to support the protocol.

5. **BOLT12 requires announcement**: BOLT12 offers require the node to have announced channels and be publicly routable for others to pay the offer via onion message routing. Private/unannounced nodes may have difficulty receiving BOLT12 payments.

6. **Network graph size**: `network_graph().list_channels()` and `list_nodes()` can return tens of thousands of entries on mainnet. These endpoints should be paginated or scoped.

7. **LSPS1 requires LSP configuration**: The liquidity service requires a configured LSP endpoint and is not universally available.

8. **Event-driven forwarding data**: The `PaymentForwarded` event includes `total_fee_earned_msat`, `prev_channel_id`, `next_channel_id`, and `outbound_amount_forwarded_msat`. To expose forwarding stats, the mint would need to persist these events into a separate store as they occur.

## Relationship to Hashboard GUI

The hashboard GUI (`crates/ehash-gui`) currently only shows:
- Channel list with open/close actions
- Basic node info and peer connectivity

With the recommended endpoints, the GUI could add:
- Payment history table with search/filter
- Real-time balance breakdown (anchor reserves, pending sweeps)
- Node health status (sync lag, block height)
- Fee management controls per channel
- BOLT11/BOLT12 payment sending
- Forwarding statistics (if event persistence is added)

## Implementation Notes

- All new endpoints can be added to `ldk_management.rs` by calling methods on `state.ldk_node.node()` directly
- No changes needed to the `CdkLdkNode` wrapper - it already exposes `node() -> Arc<Node>`
- The cdk-ldk-node web interface code (in forks/cdk) serves as reference implementations for all these features
- Consider adding WebSocket support for real-time event streaming (payment received, channel state changes) as a future enhancement
