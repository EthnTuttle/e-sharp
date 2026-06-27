---
title: "Ark Protocol and VTXOs"
type: concept
tags: [ark, vtxo, layer-2, musig2, second-tech, bark]
confidence: high
created: 2026-06-27
updated: 2026-06-27
sources:
  - ../raw/articles/2026-06-27-ark-protocol-technical-deep-dive.md
  - ../raw/articles/2026-06-27-bark-second-tech-overview.md
see_also:
  - "[[bark-melt-integration]]"
  - "[[ark-lightning-interop]]"
  - "[[channel-factories-and-scaling]]"
---

# Ark Protocol and VTXOs

Ark is a non-custodial Bitcoin L2 protocol (announced May 2023 by Burak Keceli) where an Ark Service Provider (ASP) coordinates periodic "rounds" that batch user transactions into shared on-chain UTXOs. Users hold **VTXOs** (Virtual Transaction Outputs) — pre-signed, unbroadcast Bitcoin transactions representing off-chain value.

## Core Design

- **Client-server** (not P2P): designated ASP coordinates but never takes custody
- **Unilateral exit**: users hold pre-signed transactions for L1 exit at any time
- **Privacy by default**: every round is structurally a coinjoin
- **No consensus changes**: covenantless variant (clArk) works on Bitcoin today
- **Instant payments**: out-of-round (arkoor) transfers via ASP cosignature

## VTXO Script Structure (Taproot)

```
Path 1 (Collaborative): MuSig2(user_pubkey, server_pubkey) → instant off-chain
Path 2 (Unilateral Exit): user_pubkey + CSV(~24h) → self-custody guarantee
```

Three types: **Board** (on-chain → Ark onboarding, ~90-day timelock), **Refresh** (round-generated, trustless, fresh expiry), **Spend/Arkoor** (instant via ASP cosign, trust-based until next round).

## Round Protocol

Six phases per round (30s-2hr cadence):
1. Intent registration (BIP322-signed PSBTs)
2. Confirmation (server verifies liquidity, participants verify inclusion)
3. Commitment transaction construction (VTXO tree + connector tree)
4. MuSig2 tree signing ceremony (n-of-n nonce exchange → aggregate)
5. Forfeit transaction collection (old VTXOs)
6. Broadcast + start next round

## VTXO Tree

Hierarchical tree of pre-signed Bitcoin transactions (NOT a Merkle tree):
- Bark: radix-4 (quad tree) — 256 users = 4 levels = 5 on-chain txs for exit
- Arkade: radix-2 (binary tree)
- Root committed on-chain as single Taproot output (one Schnorr sig encapsulates thousands of balances)

## Expiration and Liveness

VTXOs expire after 14-30 days (Bark: ~30 days). After expiry, ASP sweeps the backing bitcoin. Users must refresh before expiry or lose unilateral exit rights. Wallets automate with 3-day safety margin.

## ASP Trust Model

| Can Do | Cannot Do |
|--------|-----------|
| See all VTXO transfers | Spend funds without user key |
| Refuse service (censor) | Prevent unilateral exit |
| Go offline (halt rounds) | Claim unexpired VTXOs |
| Collude on OOR double-spend | Reverse settled rounds |

## Ark Addresses

Bech32m format: `ark1...` (mainnet), `tark1...` (signet). Encode: version, ark_id (which ASP), spending policy (pubkey), delivery mechanism. Addresses are **reusable**, **static**, and **non-interactive** (recipient can be offline).

## Implementations

| | Bark (Second) | Arkade (Ark Labs) |
|---|---|---|
| Language | Rust (gitlab.com/ark-bitcoin/bark) | Go (github.com/arkade-os/arkd) |
| Mainnet | June 9, 2026 | Alpha |
| Server | captaind | arkd |
| Client | bark-wallet / barkd | ark-client / fulmine |
| Lightning | Native (CLN on ASP) | Boltz submarine swaps |
| Round interval | 1-2 hours | Configurable (30s signet) |

No interoperability between them — different wire protocols, no binding BIP.

## Relevance to ehash

The keyset-lifecycle spec lists "Ark integration: Replace LN with Bark/VTXO payouts" as a future direction. The architecture where the **mint holds VTXOs** (always online, handles refresh) while **miners hold ecash** (no expiry, no liveness) eliminates Ark's primary UX concern for end users.

## See Also

- [[bark-melt-integration]] — CDK payment processor integration
- [[ark-lightning-interop]] — how Ark bridges to/from Lightning
- [[channel-factories-and-scaling]] — Ark as one of several L2 scaling approaches
