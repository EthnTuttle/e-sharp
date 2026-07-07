---
title: "Boltz Swap Lifecycle & Protocol Mechanics"
source: https://api.docs.boltz.exchange/lifecycle
type: article
tags: [boltz, submarine-swap, reverse-swap, chain-swap, atomic-swap, taproot, musig2, htlc]
ingested: 2026-07-07
confidence: high
summary: "Complete protocol specification for Boltz's three atomic swap types — Submarine (chain→LN), Reverse Submarine (LN→chain), Chain (chain→chain). Covers state machines, Taproot/MuSig2 cooperative and non-cooperative paths, timelock design, renegotiation protocol, and zero-conf handling."
---

# Boltz Swap Lifecycle & Protocol Mechanics

## Three Swap Types

### Submarine Swaps (Chain → Lightning)
User sends on-chain funds, Boltz pays a Lightning invoice on their behalf.

**State machine**: `swap.created` → `transaction.mempool` → `transaction.confirmed` → `invoice.set` → `invoice.pending` → `invoice.settled` → `transaction.claimed`

**Flow**:
1. User creates swap specifying Lightning invoice to pay
2. Boltz generates lockup address with HTLC conditions
3. User sends on-chain funds to lockup address
4. Boltz pays the Lightning invoice (revealing preimage)
5. Boltz claims on-chain funds using preimage (cooperative key-path or script-path)
6. If invoice fails: user refunds after timelock via script-path

### Reverse Submarine Swaps (Lightning → Chain)
User pays Lightning invoice, receives on-chain funds.

**State machine**: `swap.created` → `transaction.mempool` → `transaction.confirmed` → `invoice.settled` → `transaction.claimed`

**Flow**:
1. Boltz generates preimage and locks on-chain funds
2. User pays Boltz's Lightning invoice (which embeds preimage hash)
3. Payment settles, revealing preimage to user
4. User claims on-chain funds using preimage

**Timelock design**: Invoice expiry set to 50% of swap expiry to prevent stuck states where invoice is paid but claim window is too short.

### Chain Swaps (Chain → Chain)
Cross-chain atomic swaps between Bitcoin, Liquid, Rootstock, etc.

**Flow**:
1. Both parties lock funds in HTLCs on respective chains
2. Server claims user's lockup (revealing preimage)
3. User claims server's lockup using revealed preimage

**Renegotiation protocol**: If user over/underpays, can renegotiate within strict eligibility:
- ≥60 minutes remaining on timelock
- No refund signature issued
- Amount within pair limits
- Only on `transaction.lockupFailed` state

## Cryptographic Architecture

### Taproot + MuSig2
- **Cooperative path (key-path)**: Both parties produce aggregated MuSig2 signature → appears as standard single-sig transaction on-chain. Cheaper (~10% fee savings), faster, private.
- **Non-cooperative path (script-path)**: Falls back to revealing HTLC script in witness. Requires signature + preimage (claim) or signature + timelock (refund). More expensive but trustless.

### HTLC Construction
- SHA256 preimage commitment (32 bytes)
- Timelock via OP_CHECKLOCKTIMEVERIFY (absolute block height)
- Two spending paths: claim (preimage) or refund (after timelock)

## Zero-Conf Handling
- **Submarine**: Boltz assumes 0-conf risk (they accept unconfirmed user lockup)
- **Reverse**: User assumes 0-conf risk (they see unconfirmed Boltz lockup)
- **Bitcoin mainnet**: 0-conf DISABLED due to widespread `mempoolfullrbf` adoption
- **Liquid**: 0-conf enabled up to configurable limits (currently 1M sats)
- **RBF rejection**: Transactions signaling Replace-By-Fee rejected for 0-conf
- **Fee threshold**: Must pay ≥80% of Boltz's fee estimation

## Failure Modes & Recovery
- Preimage not revealed → both parties refund after respective timelocks
- Partial payment → renegotiation or refund
- Service unavailable → script-path refund still works (trustless)
- Wrong asset sent → manual recovery required

## See Also
- Boltz API v2 documentation
- Boltz Client autoswap for automated channel management
- Lightning Loop (Lightning Labs' competing swap service)
