---
title: "Ark Protocol — Technical Deep Dive"
source: https://ark-protocol.org
type: article
tags: [ark, vtxo, protocol, layer-2, musig2, connectors, forfeits]
summary: "Complete technical specification of the Ark protocol: VTXOs as pre-signed off-chain transactions, round-based settlement with MuSig2 signing ceremony, connector-based forfeit atomicity, unilateral exit via transaction tree broadcast, and the clArk (covenantless) variant using recursive multisigs."
credibility: high
ingested: 2026-06-27
---

# Ark Protocol — Technical Deep Dive

## Overview

Creator: Burak Keceli (@brqgoo). Announced May 2023 at Bitcoin Conference Miami.

Ark is a non-custodial Bitcoin L2 where an Ark Service Provider (ASP) coordinates periodic "rounds" batching user transactions into shared on-chain UTXOs. Users hold VTXOs — pre-signed, unbroadcast Bitcoin transactions representing off-chain value.

## Problems Solved

1. No inbound liquidity requirement for receivers
2. Non-interactive receiving (recipient can be offline)
3. No channel management
4. Privacy by default (coinjoin-like rounds)
5. No consensus changes required (clArk variant)

## VTXOs (Virtual Transaction Outputs)

A VTXO is a pre-signed, unbroadcast Bitcoin transaction. It functions as a regular Bitcoin transaction that "optimistically never goes on-chain."

### Script Structure (Taproot)

```
Path 1 (Collaborative): MuSig2(user_pubkey, server_pubkey)
  → Requires both user + operator signatures → instant off-chain transfers

Path 2 (Unilateral Exit): user_pubkey + CSV(~24 hours / 144 blocks)
  → User-only spending after relative timelock → self-custody guarantee
```

### Three VTXO Types

1. **Board VTXOs** — Created when onboarding on-chain bitcoin (~90-day extended timelock)
2. **Refresh VTXOs** — Generated during server rounds, fully trustless, fresh expiry
3. **Spend VTXOs (Arkoor)** — Created instantly via operator cosignature (trust: sender+ASP non-collusion)

### VTXO Tree Structure

Hierarchical tree of pre-signed Bitcoin transactions:
- Bark uses radix-4 (quad tree); Arkade uses radix-2 (binary)
- For 256 users in quad tree: 4 levels = 5 on-chain txs for unilateral exit
- Root committed on-chain as single Taproot output

### VTXO Lifecycle States

| State | Description |
|-------|-------------|
| Preconfirmed | Off-chain, operator-cosigned, immediately spendable |
| Unconfirmed | Commitment tx broadcast, pending confirmation |
| Settled | Confirmed on-chain, full unilateral exit rights |
| Recoverable | Expired or sub-dust; cooperative recovery only |
| Spent | Consumed as transaction input |

### Expiration

VTXOs have absolute timelock after which ASP sweeps:
- Bark: ~30 days
- Arkade: ~7 days (testing)
- ark-protocol.org spec: 14 days

## Round Protocol (Six Phases)

Rounds are the heartbeat — periodic events for VTXO refresh/settlement.

**Phase 1 — Intent Registration (~5s):**
Users submit BIP322-signed intent PSBTs (VTXOs to forfeit + desired outputs)

**Phase 2 — Confirmation:**
Server verifies intents, checks liquidity, sends confirmation. Users verify inclusion.

**Phase 3 — Commitment Transaction Construction:**
Server builds: commitment tx (PSBT), VTXO tree, connector tree, connector address.

**Phase 4 — MuSig2 Tree Signing Ceremony:**
Nonce exchange → aggregation → sign → aggregate signatures. n-of-n of all participants + ASP.

**Phase 5 — Forfeit Transaction Collection:**
Users sign forfeits for old VTXOs. Boarding input signatures applied.

**Phase 6 — Broadcast:**
Commitment tx signed and broadcast. Sweep scheduled for after expiry.

## Out-of-Round (Arkoor) Payments — Instant

Actual payments happen between rounds:
1. Sender uses collaborative path (User + Operator MuSig2)
2. Server cosigns → "preconfirmed" status
3. No on-chain tx needed
4. Recipient immediately spendable, does NOT need to be online
5. Trust: requires sender + server non-collusion until next round settlement

## Connectors and Forfeits

### Forfeit Structure
- Input 1: User's old VTXO outpoint
- Input 2: Connector outpoint (from connector tree)
- Output: To ASP

### Atomicity
Connector output only exists if new commitment tx confirms. Therefore: forfeit cannot execute unless user's new VTXOs are secured.

### Anti-Double-Spend
If user broadcasts old VTXO exit after forfeiting:
1. CSV delay (~24h) gives ASP time to detect
2. ASP broadcasts connector branch
3. ASP broadcasts forfeit (no timelock) → spends VTXO before user's timelocked exit

## ASP (Ark Service Provider)

### Four Functions
1. **Round Coordination** — construct trees, coordinate MuSig2, broadcast
2. **Liquidity Provider** — funds ALL new VTXOs from own capital; recovered after expiry
3. **Co-signer** — 2-of-2 collaborative path for instant OOR payments (0 liquidity needed)
4. **Security Enforcement** — hold forfeits, sweep expired outputs, detect fraud

### Liquidity Cost
`amount × (expiry_delta / 365 days) × opportunity_rate`
Example: 100k sats, 5 days remaining, 5% rate = ~68 sats + ~200 sats on-chain fees

### ASP Cannot
- Spend user funds without user's key
- Prevent unilateral exit
- Claim unexpired VTXOs

### ASP Can
- See all VTXO transfers (privacy concern within one ASP)
- Refuse to include users in rounds (censorship)
- Go offline (halting new rounds)
- Collude with sender on OOR double-spend (cryptographically provable fraud)

## Unilateral Exit

1. Broadcast first branch transaction from tree root
2. Each tx must confirm before next (chained inputs/outputs)
3. Continue broadcasting down path
4. Final leaf (exit) tx broadcast
5. After CSV (~24h), sweep to any address

Cost: ~5 on-chain txs for 256-user quad tree. Shared branches reusable.

## Ark Address Format

Bech32m: `ark1...` (mainnet), `tark1...` (signet/testnet)
Payload: version byte + ark_id (4 bytes, SHA-256 of server pubkey) + VTXO spending policy + delivery mechanism

Addresses are:
- Reusable (unlike Lightning invoices)
- Derivable from HD keychain
- Non-interactive (recipient offline)
- Encode which ASP to coordinate with

## BIP-321 Unified Payment URI

```
bitcoin:<onchain>?ark=ark1...&lightning=lnbc...
```

## Covenant Variants

| Variant | Requirements | Status |
|---------|-------------|--------|
| clArk (covenantless) | None | Live today (both impls) |
| hArk (hash-lock) | CTV only (BIP-119) | Released Jan 2026 |
| Erk | CTV + CSFS (BIP-119 + BIP-348) | Published Apr 2025 |

## Two Implementations

| | Bark (Second) | Arkade (Ark Labs) |
|---|---|---|
| Language | Rust | Go |
| Source | gitlab.com/ark-bitcoin/bark | github.com/arkade-os/arkd |
| Mainnet | June 9, 2026 | Alpha (warns against production) |
| Focus | Bitcoin payments | Programmable execution layer |
| Lightning | Native (CLN on ASP) | Boltz submarine swaps |
| Funding | $5.1M | $7.7M (Tether-backed) |

No interoperability between them — different wire protocols, no binding BIP/BLIP exists. Cross-system payments require Lightning bridge.

## Sources

- https://ark-protocol.org
- https://bitcoinops.org/en/topics/ark/
- https://second.tech/docs/learn/
- https://docs.arkadeos.com/
- https://gitlab.com/ark-bitcoin/bark
- https://delvingbitcoin.org/t/the-ark-case-for-ctv/1528
