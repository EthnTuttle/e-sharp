---
title: "Plan: Close Mainnet Deployment Gaps"
type: plan
format: roadmap
sources:
  - output/spec-iroh-unified-connectivity-2026-06-07.md
  - output/plan-lnurl-ehash-mint-2026-06-08.md
  - output/plan-lnurl-iroh-proxy-e2e-2026-06-08.md
  - output/spec-sv2-apps-fork-rewrite-2026-06-04.md
  - wiki/concepts/remote-connectivity-options.md
  - wiki/concepts/bitcoin-lightning-mint-operations.md
  - wiki/concepts/ldk-node-payment-event-glue.md
  - wiki/concepts/lnurl-payments-implementation-rust.md
generated: 2026-06-16
---

# Plan: Close Mainnet Deployment Gaps

> Generated from [e# repo wiki](.wiki/_index.md) (8 articles consulted)

## Executive Summary

Three gaps stand between the current codebase and a fully-operational mainnet hashpool managed from the Hashboard GUI: (1) the mint's Iroh RPC accept loop is stubbed, blocking both LNURL proxy connectivity and remote GUI management; (2) the SV2 Translator cannot connect to the JDC over Iroh, limiting it to LAN-only TCP; (3) the GUI has no interactive Lightning channel management. This plan closes all three in dependency order — the Iroh accept loop is the keystone that unblocks everything else.

## Architecture Decisions

### Decision 1: Wire the Iroh accept loop as the keystone

**Context**: [spec-iroh-unified-connectivity](output/spec-iroh-unified-connectivity-2026-06-07.md) specifies the dual-ALPN accept loop (RPC + SV2) with admission policy. The current `iroh_rpc.rs:116` has an explicit `// TODO: Wire up accept loop`.
**Decision**: Implement the accept loop exactly as specified — ALPN dispatch to irpc Router (RPC) or SV2 Noise handler (SV2).
**Consequences**: Unblocks both the LNURL proxy (needs RPC) and Translator-over-Iroh (needs SV2 ALPN).

### Decision 2: SV2-over-Iroh via IrohDuplex adapter

**Context**: [spec-sv2-apps-fork-rewrite](output/spec-sv2-apps-fork-rewrite-2026-06-04.md) documents the `Sv2Connector`/`Sv2Listener` trait design and `IrohDuplex` wrapper that implements `AsyncRead + AsyncWrite` over QUIC streams.
**Decision**: Add `IrohDuplex` to `ehash-iroh`, implement `Sv2Connector` for the Translator, and accept SV2 connections via the ALPN route in the JDC.
**Consequences**: Same Noise NX handshake runs over Iroh QUIC as over TCP. Dual encryption (transport + application) is intentional per the spec.

### Decision 3: GUI LN management via mint HTTP API, not direct LDK access

**Context**: [bitcoin-lightning-mint-operations](wiki/concepts/bitcoin-lightning-mint-operations.md) documents that the LDK node is embedded in ehash-mint. The GUI already fetches channel info from LDK's web port.
**Decision**: Add channel management HTTP endpoints to ehash-mint (open, close, connect-peer) and wire the GUI to call them. Do NOT expose LDK directly to the network.
**Consequences**: The mint remains the single authority over its LDK node. GUI can manage channels both locally and remotely (via Iroh RPC in future).

---

## Implementation Phases

### Phase 1: Iroh Accept Loop & Mint RPC (effort: medium, ~2 days)

**Goal**: The mint's Iroh endpoint accepts connections, dispatches by ALPN, and handles RPC requests from the LNURL proxy and GUI.

**Tasks**:
- [ ] Implement `accept_loop()` in `ehash-mint/src/iroh_rpc.rs` — spawn per-connection, check admission, dispatch on ALPN
- [ ] Wire `MintRpcHandler` to real mint state (replace stubs):
  - `generate_bolt11` → call LDK `Bolt11Payment::receive()` with `description_hash`
  - `check_payment` → look up `PaymentHash` in LDK event history
  - `get_balance` → query real CDK balance
  - `get_keyset_states` → query keyset lifecycle manager
- [ ] Spawn the accept loop from `ehash-mint/src/lib.rs` startup when `iroh-transport` feature is enabled
- [ ] Print the NodeId at startup for LNURL proxy configuration
- [ ] Add admission policy file loading from `~/.local/share/ehash-mint/mainnet/admission.json`

**Dependencies**: None (existing `IrohEndpoint::bind()` infrastructure works)
**Validation**: 
- `ehash-lnurl-proxy` connects to the mint's NodeId and successfully generates a BOLT11 invoice
- GUI's Iroh transport can call `health_check` and get a real response
**Wiki grounding**: [spec-iroh-unified-connectivity](output/spec-iroh-unified-connectivity-2026-06-07.md) §accept_loop, [plan-lnurl-ehash-mint](output/plan-lnurl-ehash-mint-2026-06-08.md) Phase 2

---

### Phase 2: SV2 over Iroh — JDC Accept Side (effort: medium, ~2 days)

**Goal**: The JDC (or mint's SV2 listener) accepts Translator connections over Iroh in addition to TCP.

**Tasks**:
- [ ] Add `IrohDuplex` struct to `ehash-iroh/src/` — wraps `(SendStream, RecvStream)` as `AsyncRead + AsyncWrite`
- [ ] In the ALPN dispatch (Phase 1's accept loop), route `ALPN_EHASH_SV2_V1` connections to a new `handle_sv2_over_iroh()` handler
- [ ] `handle_sv2_over_iroh()`: accept a bidirectional stream, wrap in `IrohDuplex`, hand off to `NoiseGenericStream<IrohDuplex>` (same code path as TCP)
- [ ] Factor the existing `NoiseSv2Listener` to accept a generic `AsyncRead + AsyncWrite` stream (not just `TcpStream`)
- [ ] Add E2E test: Translator connects to JDC over Iroh, submits a share, mint receives it

**Dependencies**: Phase 1 (accept loop infrastructure)
**Validation**: 
- Run the dev stack with `--features iroh-transport`
- Translator connects by NodeId instead of `127.0.0.1:34266`
- Shares flow through and ehash tokens are issued
**Wiki grounding**: [spec-iroh-unified-connectivity](output/spec-iroh-unified-connectivity-2026-06-07.md) §SV2-over-Iroh, [spec-sv2-apps-fork-rewrite](output/spec-sv2-apps-fork-rewrite-2026-06-04.md) Feature 8

---

### Phase 3: SV2 over Iroh — Translator Upstream Side (effort: medium, ~2 days)

**Goal**: The Translator can be configured to connect upstream via Iroh NodeId instead of TCP address.

**Tasks**:
- [ ] Add `upstream_transport` config option to Translator: `"tcp"` (default) or `"iroh"`
- [ ] When `iroh`: read `upstream_node_id` from config, create an Iroh client endpoint, connect with `ALPN_EHASH_SV2_V1`
- [ ] Open a bidirectional stream, wrap in `IrohDuplex`, feed to existing `connect_with_noise()` codepath
- [ ] Add Iroh identity persistence for the Translator (`~/.ehash-translator/iroh.key`)
- [ ] Add reconnection logic: if the QUIC connection drops, re-establish (same as TCP reconnect loop)
- [ ] Update Translator config examples with Iroh variant

**Dependencies**: Phase 2 (JDC must accept Iroh SV2)
**Validation**:
- Translator on a different machine connects to the JDC by NodeId (no port forwarding)
- Mining works end-to-end across the Iroh tunnel
- Reconnection after network blip succeeds
**Wiki grounding**: [spec-iroh-unified-connectivity](output/spec-iroh-unified-connectivity-2026-06-07.md) §Translator config

---

### Phase 4: GUI Lightning Channel Management (effort: medium-large, ~3 days)

**Goal**: The Hashboard can open channels, close channels, and connect to peers — full interactive LN management.

**Tasks**:
- [ ] Add HTTP endpoints to ehash-mint:
  - `POST /v1/ldk/peer/connect` — `{ node_id, address }` → connect to peer
  - `POST /v1/ldk/channel/open` — `{ node_id, amount_sats, push_msat?, announce? }` → open channel
  - `POST /v1/ldk/channel/close` — `{ channel_id, force? }` → cooperative or force close
  - `GET /v1/ldk/peers` — list connected peers
  - `GET /v1/ldk/onchain/address` — get funding address for on-chain deposits
  - `GET /v1/ldk/onchain/balance` — confirmed + unconfirmed on-chain balance
- [ ] Wire endpoints to `cdk-ldk-node` API (`LdkNode::connect_open_channel`, `LdkNode::close_channel`, etc.)
- [ ] Add GUI commands in `ehash-gui/src/channels.rs`:
  - `OpenChannel { peer_node_id, peer_addr, amount_sats }`
  - `CloseChannel { channel_id, force }`
  - `ConnectPeer { node_id, address }`
- [ ] Add GUI panels:
  - "Open Channel" dialog: peer node ID input, address input, amount slider/input, confirm button
  - Per-channel context menu: "Close" (cooperative) / "Force Close" (with warning modal)
  - "Connect Peer" input in the Node info panel
  - On-chain funding: show address (QR code?), balance
- [ ] Add status feedback: channel opening progress (pending → confirmed), close progress

**Dependencies**: None (can be done in parallel with Phases 1-3)
**Validation**:
- From GUI: connect to a peer, open a 100k sat channel, see it appear in channel list
- Close channel, see it disappear after confirmation
- Force-close shows warning, executes, pending balance appears
**Wiki grounding**: [bitcoin-lightning-mint-operations](wiki/concepts/bitcoin-lightning-mint-operations.md), GUI `NodeInfo` struct (already has `ldk_channels`)

---

### Phase 5: LNURL Proxy Deployment (effort: small, ~1 day)

**Goal**: The LNURL proxy runs on a VPS, connecting to the home mint via Iroh for invoice generation.

**Tasks**:
- [ ] Deploy `ehash-lnurl-proxy` binary on VPS with public domain
- [ ] Configure with mint's NodeId (from Phase 1 startup output)
- [ ] Set up Caddy/nginx for TLS termination on the LNURL domain
- [ ] Add mint's NodeId to proxy config, proxy's NodeId to mint's admission allowlist
- [ ] Test end-to-end: wallet pays `mint@domain` → proxy generates invoice via Iroh → payment settles → keyset rotates

**Dependencies**: Phase 1 (mint must accept Iroh RPC)
**Validation**:
- `curl https://domain/.well-known/lnurlp/mint` returns valid LUD-06 JSON
- Payment from Phoenix/Zeus wallet settles and triggers rotation
- `GET /health` on the proxy shows `mint_reachable: true`
**Wiki grounding**: [plan-lnurl-iroh-proxy-e2e](output/plan-lnurl-iroh-proxy-e2e-2026-06-08.md)

---

## Dependency Graph

```
Phase 1: Iroh Accept Loop (keystone)
    │
    ├──→ Phase 2: SV2 Accept (JDC side)
    │        │
    │        └──→ Phase 3: SV2 Connect (Translator side)
    │
    └──→ Phase 5: LNURL Proxy Deployment

Phase 4: GUI LN Management (independent, parallel)
```

---

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Iroh relay latency for SV2 mining | [spec-iroh-unified-connectivity](output/spec-iroh-unified-connectivity-2026-06-07.md) | Direct connection preferred; relay is fallback. Measure share submission latency in E2E tests |
| Double encryption overhead (Iroh TLS + Noise NX) | spec §Security Model | Intentional by design. Noise NX handles protocol auth, Iroh handles admission. Overhead is negligible for share-rate traffic |
| LDK channel state corruption on force-close bugs | [bitcoin-lightning-mint-operations](wiki/concepts/bitcoin-lightning-mint-operations.md) | GUI force-close requires confirmation modal + warning. Add pre-close backup prompt |
| LNURL proxy becomes SPOF for Lightning Address | [plan-lnurl-iroh-proxy](output/plan-lnurl-iroh-proxy-e2e-2026-06-08.md) | Health check endpoint + monitoring. Proxy is stateless — easy to replicate |
| Translator reconnection race with share accounting | SV2 protocol | Buffer shares during reconnect window; replay on reconnection (existing JDC dedup handles this) |

## Open Questions

- Should the GUI channel management also be exposed over Iroh RPC (for mobile channel management)?
- On-chain funding flow: should the GUI support sending from an external wallet, or only show a deposit address?
- Translator Iroh config: should it support fallback to TCP if Iroh connection fails?
- Should we add `cdk-ldk-node` channel auto-management (auto-open with LSP) as a future enhancement?

## Sources Consulted

- [spec-iroh-unified-connectivity-2026-06-07](output/spec-iroh-unified-connectivity-2026-06-07.md) — Accept loop, ALPN routing, IrohDuplex, admission policy, SV2-over-Iroh design
- [plan-lnurl-ehash-mint-2026-06-08](output/plan-lnurl-ehash-mint-2026-06-08.md) — LNURL endpoint design, description_hash binding, event glue
- [plan-lnurl-iroh-proxy-e2e-2026-06-08](output/plan-lnurl-iroh-proxy-e2e-2026-06-08.md) — Proxy deployment topology, health check
- [spec-sv2-apps-fork-rewrite-2026-06-04](output/spec-sv2-apps-fork-rewrite-2026-06-04.md) — Sv2Connector/Sv2Listener traits, Feature 8
- [bitcoin-lightning-mint-operations](wiki/concepts/bitcoin-lightning-mint-operations.md) — LDK persistence contract, operational requirements
- [ldk-node-payment-event-glue](wiki/concepts/ldk-node-payment-event-glue.md) — Event::PaymentReceived handling for LNURL
- [lnurl-payments-implementation-rust](wiki/concepts/lnurl-payments-implementation-rust.md) — Bolt11InvoiceDescription::Hash, cdk-ldk-node handle
- [remote-connectivity-options](wiki/concepts/remote-connectivity-options.md) — Iroh vs SSH decision for GUI
