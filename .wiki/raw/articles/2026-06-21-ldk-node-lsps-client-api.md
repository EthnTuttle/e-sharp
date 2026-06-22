---
title: "LDK Node LSPS Client API and cdk-ldk-node Integration Gap"
source: https://docs.rs/ldk-node/0.7.0/ldk_node/
type: article
tags: [ldk-node, lsps, integration, cdk-ldk-node, liquidity, api]
date: 2026-06-21
confidence: high
summary: "LDK Node v0.7.0 exposes full LSPS1/2 client configuration via Builder and runtime APIs. cdk-ldk-node does not yet pass through LSP configuration — a small integration gap (~50 lines) to close."
---

# LDK Node LSPS Client API

LDK Node v0.7.0 (December 2025) provides complete client-side LSPS1 and LSPS2 support. The e# project's dependency chain (cdk-ldk-node → LDK Node → lightning-liquidity) means the underlying capability exists but isn't yet exposed at the CDK layer.

## Builder Configuration

```rust
// LSPS1 — Channel purchase (pay upfront, get a channel)
pub fn set_liquidity_source_lsps1(
    &mut self, node_id: PublicKey, address: SocketAddress, token: Option<String>,
) -> &mut Self

// LSPS2 — JIT channels (channel opens on first incoming payment)
pub fn set_liquidity_source_lsps2(
    &mut self, node_id: PublicKey, address: SocketAddress, token: Option<String>,
) -> &mut Self
```

Both methods automatically add the LSP to `trusted_peers_0conf`, enabling zero-confirmation channels.

## Internal Config Structure

```rust
struct LiquiditySourceConfig {
    lsps1_client: Option<LSPS1ClientConfig>,
    lsps2_client: Option<LSPS2ClientConfig>,
    lsps2_service: Option<LSPS2ServiceConfig>,
}

struct LSPS1ClientConfig {
    pub node_id: PublicKey,
    pub address: SocketAddress,
    pub token: Option<String>,
}
```

LSPS0 auto-discovery happens at startup — node connects to LSP and queries supported protocols.

## Runtime API: LSPS1 (Channel Purchase)

```rust
pub fn lsps1_liquidity(&self) -> LSPS1Liquidity

// On LSPS1Liquidity:
pub fn request_channel(
    &self,
    lsp_balance_sat: u64,      // Inbound liquidity from LSP
    client_balance_sat: u64,   // Client-side balance
    channel_expiry_blocks: u32,
    announce_channel: bool,
) -> Result<LSPS1OrderStatus, Error>

pub fn check_order_status(
    &self, order_id: LSPS1OrderId,
) -> Result<LSPS1OrderStatus, Error>
```

`LSPS1OrderStatus` contains: `order_id`, `order_params`, `payment_options` (how to pay the LSP), `channel_state`.

## Runtime API: LSPS2 (JIT Channels)

```rust
// Fixed amount — creates invoice that triggers JIT channel opening
pub fn receive_via_jit_channel(
    &self, amount_msat: u64, description: &Bolt11InvoiceDescription,
    expiry_secs: u32, max_total_lsp_fee_limit_msat: Option<u64>,
) -> Result<Bolt11Invoice, Error>

// Variable amount — creates zero-amount invoice for JIT channel
pub fn receive_variable_amount_via_jit_channel(
    &self, description: &Bolt11InvoiceDescription, expiry_secs: u32,
    max_proportional_lsp_fee_limit_ppm_msat: Option<u64>,
) -> Result<Bolt11Invoice, Error>
```

The flow: node connects to LSP, negotiates fees, gets a `jit_channel_scid`, and creates an invoice with route hints through the LSP. When paid, the LSP opens a channel and forwards the payment minus fees.

## Integration Test Pattern

```rust
// Configure client to use an LSP for LSPS2
client_builder.set_liquidity_source_lsps2(
    service_node_id,   // PublicKey of the LSP node
    service_addr,      // SocketAddress of the LSP
    None               // Optional auth token
);
let client_node = client_builder.build().unwrap();
client_node.start().unwrap();

// Receive via JIT channel:
let invoice = client_node.bolt11_payment()
    .receive_via_jit_channel(amount_msat, &description, expiry, None)
    .unwrap();
```

## cdk-ldk-node Gap Analysis

The current `CdkLdkNodeBuilder` (in `forks/cdk/crates/cdk-ldk-node/src/lib.rs`) does NOT expose any LSP/LSPS configuration. It calls the LDK Node builder for network, chain source, gossip, listening addresses, aliases, and entropy — but never calls `set_liquidity_source_lsps1` or `set_liquidity_source_lsps2`.

Similarly, `ehash-mint`'s `LdkConfig` has no LSP fields.

## Minimum Integration (~ 50 lines)

### Step 1: Add to CdkLdkNodeBuilder

```rust
pub fn with_lsps1_liquidity_source(
    mut self, node_id: PublicKey, address: SocketAddress, token: Option<String>
) -> Self {
    self.lsps1_lsp = Some((node_id, address, token));
    self
}
```

In `build()`, before `ldk.build()`:
```rust
if let Some((node_id, address, token)) = self.lsps1_lsp {
    ldk.set_liquidity_source_lsps1(node_id, address, token);
}
```

### Step 2: Add to ehash-mint config

```toml
[ldk.lsp]
enabled = true
node_id = "03..."
address = "ip:port"
token = "optional_auth"
protocol = "lsps1"  # or "lsps2"
```

### Step 3: Runtime usage

```rust
node.node().lsps1_liquidity().request_channel(
    1_000_000,  // 1M sats inbound from LSP
    0,          // 0 from client
    4032,       // ~4 weeks
    false,      // private channel
)
```

## Which Protocol for ehash-mint?

**LSPS1 is the right choice.** The mint needs pre-provisioned inbound liquidity to receive pool payouts (predictable, scheduled). LSPS2 (JIT) would add latency to the first payment and charge fees on every JIT opening.

Ideal flow:
1. Configure LSPS1-compliant LSP in config
2. On startup (or via CLI), call `request_channel()` to purchase inbound capacity
3. Pay LSP's invoice (from on-chain or existing LN balance)
4. LSP opens channel — mint has inbound liquidity for pool payouts

## Known LSPS-Compliant LSPs (Mainnet)

- **OLYMPUS by ZEUS**: LSPS1/LSPS2 (pubkey `031b301307574bbe9b9ac7b79cbe1700e31e544513eae0b5d7497483083f99e581`)
- **Blocktank (Synonym/Bitkit)**: LSPS1
- **C= (c-equals)**: LSPS2
