---
title: "Ark↔Lightning Interoperability"
type: concept
tags: [ark, lightning, interop, htlc, vhtlc, swap, bark]
confidence: high
created: 2026-06-27
updated: 2026-06-27
sources:
  - ../raw/articles/2026-06-27-ark-lightning-interop-mechanisms.md
  - ../raw/articles/2026-06-27-bark-second-tech-overview.md
see_also:
  - "[[ark-protocol-and-vtxos]]"
  - "[[bark-melt-integration]]"
  - "[[bolt12-vs-lnurl-receive-rails]]"
---

# Ark↔Lightning Interoperability

Ark and Lightning interoperate via HTLC-based atomic swaps using shared SHA256 preimages. Users can pay Lightning invoices from Ark balance and receive Lightning payments into Ark VTXOs.

## Three Models

| Model | Implementation | Architecture |
|-------|---------------|-------------|
| **Native Gateway** | Bark/captaind | ASP runs CLN nodes, routes LN natively |
| **Boltz Swaps** | Arkade/Fulmine | Client-side submarine swaps via Boltz |
| **Channel Factory** | Arkade (experimental) | VTXOs fund standard LN channels |

## Paying Lightning from Ark (Bark Native Gateway)

1. User provides BOLT11/BOLT12/LNURL/Lightning Address to wallet
2. Wallet + ASP cooperatively spend VTXO into off-chain HTLC (locked to invoice payment_hash)
3. ASP routes payment over Lightning via its CLN nodes
4. ASP obtains preimage → settles HTLC
5. User gets proof of payment

Safety via three HTLC spend paths:
- **Cooperative revocation**: refund if LN payment fails
- **Server safeguard**: server claims via preimage (prevents user exit after delivery)
- **User safeguard**: user reclaims after timelock (server disappears)

## Receiving Lightning into Ark (Bark)

1. Wallet generates preimage, computes payment_hash
2. ASP creates hold invoice on CLN node
3. External sender pays BOLT11
4. CLN holds HTLC (pending)
5. When wallet syncs: ASP constructs VTXO-HTLC from its pool
6. Wallet reveals preimage → ASP settles hold invoice → user receives VTXO

**Offline receive supported** — user claims when back online (before expiry).

## VHTLC Tapscript (for Boltz/atomic)

```
Collaborative: OP_HASH160 <hash> OP_EQUALVERIFY <receiver> OP_CHECKSIGVERIFY <server> OP_CHECKSIG
Unilateral:    <delay> OP_CSV OP_DROP OP_HASH160 <hash> OP_EQUALVERIFY <receiver> OP_CHECKSIG
```

Uses HASH160 (RIPEMD160(SHA256())) — same hash function as Lightning HTLCs.

## Implications for ehash Mint

The mint does NOT need separate Lightning infrastructure for Bark users:
- **Users on Ark**: mint sends directly via arkoor (0% fee, instant)
- **Users wanting Lightning**: mint can route through ASP's Lightning gateway from Ark balance
- **Or**: keep existing LDK-based BOLT11 path for Lightning users (simpler, proven)

Supported destinations from one barkd call: Ark address, BOLT11, BOLT12, LNURL, Lightning Address.

## BIP-321 Unified Payment URI

Users can provide a single QR containing all options:
```
bitcoin:<onchain>?ark=ark1...&lightning=lnbc...
```

Wallet picks the cheapest/fastest available path.

## Cross-ASP Limitation

Direct Ark transfers require same ASP. For users on different ASPs or on Lightning-only wallets, the Lightning bridge is the universal fallback. This is why ehash should support both melt methods (Ark + BOLT11) simultaneously.

## See Also

- [[ark-protocol-and-vtxos]] — protocol fundamentals
- [[bark-melt-integration]] — CDK integration for ehash melt
- [[bolt12-vs-lnurl-receive-rails]] — why ehash needs multiple payment rails
