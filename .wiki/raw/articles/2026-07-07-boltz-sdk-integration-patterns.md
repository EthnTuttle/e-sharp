---
title: "Boltz SDK Integration Patterns & Programmatic Access"
source: https://github.com/BoltzExchange/boltz-client
type: article
tags: [boltz, sdk, grpc, rust, go, integration, boltz-rust, boltz-core]
ingested: 2026-07-07
confidence: high
summary: "Complete SDK landscape for Boltz swap integration. Five approaches: boltz-client Go daemon (gRPC, 40+ RPCs), boltz-core TypeScript (reference impl), boltz-rust (Rust/WASM, Bull Bitcoin), boltz-dart (Flutter FFI), Breez SDK (multi-platform nodeless). gRPC proto defines CreateSwap/CreateReverseSwap/CreateChainSwap + streaming status updates."
---

# Boltz SDK Integration Patterns & Programmatic Access

## SDK Landscape

| SDK | Language | Maintainer | Status | Best For |
|-----|----------|-----------|--------|----------|
| **boltz-client** | Go | Boltz | Production | Server-side, CLN/LND, automated rebalancing |
| **boltz-core** | TypeScript | Boltz | Reference | Web apps, Boltz backend internals |
| **boltz-rust** | Rust (+WASM) | Bull Bitcoin + Boltz | Active | Native apps, mobile, embedded, LDK integration |
| **boltz-dart** | Dart/Flutter | Bull Bitcoin | Active | Flutter mobile apps |
| **Breez SDK** | Multi-platform | Breez | Production | Consumer wallets, nodeless Lightning |

## boltz-client (Go) — gRPC API

### Architecture
- `boltzd` daemon — gRPC server managing swaps, wallets, autoswap
- `boltzcli` — CLI client
- REST API available via gRPC-gateway annotations
- Can run **standalone** without Lightning node (`--standalone`)

### Key RPC Methods (from boltzrpc.proto)
```protobuf
service Boltz {
  rpc GetInfo (GetInfoRequest) returns (GetInfoResponse);
  rpc CreateSwap (CreateSwapRequest) returns (CreateSwapResponse);
  rpc CreateReverseSwap (CreateReverseSwapRequest) returns (CreateReverseSwapResponse);
  rpc CreateChainSwap (CreateChainSwapRequest) returns (CreateChainSwapResponse);
  rpc GetSwapInfo (GetSwapInfoRequest) returns (GetSwapInfoResponse);
  rpc GetSwapInfoStream (GetSwapInfoRequest) returns (stream GetSwapInfoResponse);
  rpc ListSwaps (ListSwapsRequest) returns (ListSwapsResponse);
  rpc GetSwapQuote (GetSwapQuoteRequest) returns (GetSwapQuoteResponse);
  rpc RefundSwap (RefundSwapRequest) returns (RefundSwapResponse);
  rpc ClaimSwaps (ClaimSwapsRequest) returns (ClaimSwapsResponse);
  rpc CreateWallet (CreateWalletRequest) returns (Wallet);
  rpc WalletSend (WalletSendRequest) returns (WalletSendResponse);
  rpc WalletReceive (WalletReceiveRequest) returns (WalletReceiveResponse);
  rpc GetPairs (GetPairsRequest) returns (GetPairsResponse);
}
```

### REST Endpoints (via gRPC-gateway)
- `GET /v1/info`
- `POST /v1/createswap`
- `GET /v1/swap/{id}/stream`
- `GET /v1/listswaps`

### Reusable Packages (`pkg/boltz/`)
- `api.go` — REST API v2 client
- `swaptree.go` — Taproot swap script construction (MuSig2)
- `btc.go` / `liquid.go` — chain-specific implementations
- `events.go` — WebSocket status updates

## boltz-rust (Rust) — Native Crate

### Overview
- Maintained by Bull Bitcoin + Boltz
- Used by: Bull Bitcoin Mobile, Aqua Wallet
- 39 stars, 24 forks, actively maintained (last update June 2026)
- WASM support for browser environments
- "One-time use and dispose wallet" — no persistent state required

### Swap Flow (Reverse Swap — LN→Chain)
```rust
// 1. Generate keypair + preimage
let preimage = random_32_bytes();
let preimage_hash = sha256(preimage);
let keypair = generate_keypair();

// 2. Call Boltz API with pubkey + hash
let swap = boltz_api.create_reverse_swap(keypair.public_key, preimage_hash, amount);

// 3. Verify redeem script matches expected HTLC
verify_script(&swap.redeem_script, &preimage_hash, &keypair.public_key, swap.timeout);

// 4. Pay Lightning invoice (reveals nothing yet)
ldk_node.bolt11_payment().send(&swap.invoice)?;

// 5. Monitor for Boltz lockup transaction
let lockup_tx = monitor_address(swap.lockup_address);

// 6. Construct claim transaction revealing preimage
let claim_tx = construct_claim_tx(lockup_tx, preimage, keypair);
broadcast(claim_tx);
```

### Script Types
Normal Swap (P2SH-WSH):
```
HASH160 <hash> EQUAL
IF <receiver_pk>
ELSE <timeout> CLTV DROP <sender_pk>
ENDIF CHECKSIG
```

Reverse Swap (P2SH):
```
SIZE [32] EQUAL
IF HASH160 <hash> EQUALVERIFY <receiver_pk>
ELSE DROP <timeout> CLTV DROP <sender_pk>
ENDIF CHECKSIG
```

### Dependencies
- `bitcoin`, `elements` (script construction)
- `lightning-invoice` (invoice parsing)
- Chain access: Electrum-client or Esplora (WASM-compatible)

### Build
```bash
cargo build                    # Native
wasm-pack build --target web   # WASM
make wasm-test                 # Browser tests
```

## boltz-core (TypeScript) — Reference Implementation

```typescript
import { Networks, OutputType, constructClaimTransaction, swapTree } from 'boltz-core';

// Build swap tree
const tree = swapTree(preimageHash, claimPublicKey, refundPublicKey, timeoutBlockHeight);

// For Liquid (requires zkp init)
import zkpInit from '@vulpemventures/secp256k1-zkp';
import { init, reverseSwapTree } from 'boltz-core/liquid';
const zkp = await zkpInit();
init(zkp);
```

Requirements: Node.js ≥20.10, ESM-only.

## Breez SDK Liquid — Multi-Platform Nodeless

```rust
// Initialize
let config = LiquidSdk::default_config(LiquidNetwork::Mainnet);
LiquidSdk::connect(ConnectRequest { config, mnemonic }, None);

// Prepare payment (check fees)
let prep = sdk.prepare_send_payment(amount, destination).await?;

// Execute
let result = sdk.send_payment(prep.id).await?;
```

Platforms: Kotlin, Flutter, Python, React Native, Swift, WASM.
Used by: Klever Wallet, Misty Breez.

## REST API v2 (Direct — Use With Caution)

Base: `https://api.boltz.exchange/v2`
WebSocket: `wss://api.boltz.exchange/v2/ws`

```bash
# Create reverse swap
POST /v2/swap/reverse
{
  "from": "BTC",
  "to": "L-BTC",
  "invoiceAmount": 100000,
  "claimPublicKey": "<hex>",
  "preimageHash": "<hex>"
}

# Monitor status
GET /v2/swap/reverse/{id}
# Or WebSocket: {"op": "subscribe", "channel": "swap.update", "args": ["swap_id"]}
```

**Warning**: Direct API usage risks fund loss. Must verify scripts, handle state machine, implement recovery.

## See Also
- Boltz swap lifecycle protocol
- Boltz ↔ LDK Node integration path
- Boltz Client autoswap for automated channel management
