---
title: "Ark↔Lightning Interoperability Mechanisms"
source: https://second.tech/docs/learn/payments-lightning
type: article
tags: [ark, lightning, interop, htlc, vhtlc, boltz, swap]
summary: "Ark and Lightning interop via HTLC-based atomic swaps using shared SHA256 preimages. Three models: Bark's native Lightning gateway (CLN on ASP), Arkade's Boltz submarine swaps, and experimental channel factory VTXOs. Both sending and receiving Lightning payments from Ark are supported."
credibility: high
ingested: 2026-06-27
---

# Ark↔Lightning Interoperability

## Three Interop Models

| Model | Implementation | Status |
|-------|---------------|--------|
| Native Lightning Gateway | Second/Bark (captaind) | Mainnet since Jun 9, 2026 |
| Boltz Submarine Swaps | Arkade/Fulmine | Mainnet since Aug 2025 |
| Channel Factory | Arkade (experimental) | Research stage |

## Paying Lightning Invoice from Ark (Bark/Native)

1. User provides BOLT11/BOLT12/LNURL to Bark wallet
2. Wallet + ASP cooperatively spend VTXO into off-chain HTLC locked to invoice payment hash
3. ASP routes payment over Lightning via its CLN nodes
4. ASP obtains preimage from Lightning Network
5. Preimage settles HTLC — ASP claims funds, user gets proof of payment

HTLC has three spend paths:
- Cooperative revocation: funds returned if LN payment fails
- Server safeguard: server claims via preimage if user attempts exit after delivery
- User safeguard: user reclaims after timelock if server disappears

## Receiving Lightning Payment into Ark (Bark/Native)

1. Wallet generates random preimage locally, computes payment_hash
2. Sends hash to ASP; ASP creates hold invoice on CLN node
3. External sender pays BOLT11 via Lightning
4. CLN holds HTLC (does not settle immediately)
5. When wallet comes online, ASP constructs VTXO-HTLC from its pool
6. Wallet reveals preimage; ASP settles hold invoice; user receives VTXO

Key: offline receive supported — user claims when back online (before HTLC expiry).

## Boltz Submarine Swaps (Arkade)

1. User decodes BOLT11, extracts payment_hash
2. User's VTXO spent into VHTLC locked to that hash
3. Boltz pays Lightning invoice, obtains preimage
4. Boltz claims locked VHTLC using revealed preimage

Proven at Baltic Honeybadger 2025: 1,300+ payments, ~$20,000 volume via Phoenix/WoS/Aqua.

## VHTLC Tapscript

Collaborative path (instant):
```
OP_HASH160 <preimageHash> OP_EQUALVERIFY <receiverPubkey> OP_CHECKSIGVERIFY <serverPubkey> OP_CHECKSIG
```

Unilateral path (timelocked fallback):
```
<exitDelay> OP_CHECKSEQUENCEVERIFY OP_DROP OP_HASH160 <preimageHash> OP_EQUALVERIFY <receiverPubkey> OP_CHECKSIG
```

Uses HASH160 (RIPEMD160(SHA256())) — consistent with Lightning.

## Mint Integration Architecture

```
[Ehash Mint]
  |-- BOLT11 payout (existing) → [LN Node] → Lightning Network
  |-- Bark payout (new) → [barkd client] → [ASP (ark.second.tech)]
                                               |→ Lightning Gateway (cross-network)
                                               |→ Ark-to-Ark (native users, 0% fee)
```

The mint does NOT need to run Ark infrastructure. It runs barkd as a thin client.
If users want Lightning, either:
- Keep existing BOLT11 path unchanged, OR
- Route through ASP's Lightning gateway from Ark balance

## Key Integration Point

`POST /api/v1/wallet/send` with destination = ark1... address, BOLT11 invoice, LNURL, or Lightning address.
The barkd daemon handles routing automatically.

## Sources

- https://second.tech/docs/learn/payments-lightning
- https://docs.arkadeos.com/contracts/lightning-swaps
- https://docs.arkadeos.com/contracts/hashlock
- https://second.tech/docs/barkd
