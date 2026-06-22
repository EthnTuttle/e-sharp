---
title: "Coinbase-Funded Spillman Channels: Free Lockup Alignment for Mining Payouts"
type: output
format: post
target: delvingbitcoin.org
created: 2026-06-21
tags: [spillman, coinbase, mining, payment-channels, payout]
---

# Coinbase-Funded Spillman Channels: Free Lockup Alignment for Mining Payouts

## Summary

I want to explore an observation about the interaction between coinbase maturity and Spillman-style payment channels that I haven't seen discussed before. The 100-block coinbase maturity rule creates a consensus-enforced lockup period that is redundant with a Spillman channel's refund timelock — meaning a pool can fund a one-way payment channel directly from a coinbase output at **zero additional opportunity cost**. The channel accumulates share-proportional state updates during the maturity window, then becomes settleable at exactly the moment the coinbase matures.

This isn't a complete proposal — I'm presenting the observation, analyzing where it holds and where it breaks down, and asking whether the construction has value beyond what Lightning and direct coinbase payouts already provide.

## Background

### Spillman Channels (2013)

[Jeremy Spilman's original proposal](https://lists.linuxfoundation.org/pipermail/bitcoin-dev/2013-April/002433.html) — a one-way payment channel construction:

1. Sender funds a 2-of-2 multisig output on-chain
2. Before broadcasting, sender obtains a pre-signed refund tx with `nLockTime = T` (future block height)
3. Sender creates incrementally-updated settlement txs shifting value to receiver
4. Receiver broadcasts the latest settlement tx before `T`; sender reclaims via refund after `T` if receiver is absent

Post-SegWit (and especially with Taproot/MuSig2), the original malleability concern is eliminated. [BIP-65 (OP_CHECKLOCKTIMEVERIFY)](https://github.com/bitcoin/bips/blob/master/bip-0065.mediawiki) was partially motivated by improving Spillman channel safety. The construction is simple, requires no routing infrastructure, and has no penalty mechanism — the worst case is the sender reclaims via the refund at timeout.

Luke Childs' [Spillman-funded ecash mints](https://gist.github.com/lukechilds/307341239beac72c9d8cfe3198f9bfff) (November 2024, formalized as [NUT-XX PR #296](https://github.com/cashubtc/nuts/pull/296)) demonstrated that Spillman's apparent limitations — unidirectional and time-bounded — become *features* in the right context.

### Coinbase Maturity

Consensus rule ([Bitcoin Core `tx_verify.cpp`](https://github.com/bitcoin/bitcoin/blob/master/src/consensus/tx_verify.cpp)): coinbase outputs cannot be spent until 100 confirmations (`nSpendHeight - coin.nHeight < COINBASE_MATURITY`). This exists to protect against reorg-induced UTXO evaporation. The output is committed to the block's merkle root (and thus to the PoW), but deep reorgs could invalidate it.

### Mining Pool Payout Topology

Pool→miner value flow is strictly one-way. Miners submit shares; pools owe them proportional reward. This is exactly the Spillman sender→receiver direction. The Bitcoin Wiki [explicitly lists mining pool payouts](https://en.bitcoin.it/wiki/Contracts#Example_7:_Rapidly-adjusted_.28micro.29payments_to_a_pre-determined_party) as the canonical Spillman use case. Mike Hearn's bitcoinj implementation (2013) cited this use case directly.

### Prior Art: Coinbase-Funded Lightning Channels

[BOLT #2](https://github.com/lightning/bolts/blob/master/02-peer-protocol.md) already specifies coinbase-funded channels: "MUST wait for at least 100 blocks if the funding transaction is the coinbase transaction." [Issue #1011](https://github.com/lightning/bolts/issues/1011) (July 2022) noted that miners could "open a lightning channel directly from the coinbase transaction to spend funds locked in there for 100 blocks." [PR #1338](https://github.com/lightning/bolts/pull/1338) (merged June 2026) codified the delay requirement. [LND #7925](https://github.com/lightningnetwork/lnd/pull/7925) (merged October 2023) implements coinbase maturity detection in the funding manager.

The Lightning community treated this as a constraint to enforce — not as a feature to exploit for simpler (Spillman) constructions.

## The Observation

A mining pool that places a 2-of-2 multisig (pool + miner) in a coinbase output creates a Spillman channel where:

```
refund_nLockTime = block_height + N    (where N >= 100)
```

For any `N <= 100`, the refund timelock is **entirely redundant** with coinbase maturity. The pool's capital is not locked for any additional time beyond what consensus already enforces. The first 100 blocks of channel lifetime are "free" — the pool was going to wait anyway.

### Construction

```
Block at height H:
  Coinbase tx:
    output[0]: OP_1 <pool_key + miner_key (MuSig2 aggregate)> OP_CHECKSIG
               (looks like standard P2TR on-chain)
    
Pre-signed refund (held by pool):
    input: coinbase_txid:0
    nLockTime: H + 100  (or H + N for N > 100)
    output: pool_address
    
State updates (off-chain, from pool to miner):
    input: coinbase_txid:0
    output[0]: miner_address (increasing with each share)
    output[1]: pool_address (decreasing)
    (no nLockTime — immediately broadcastable after maturity)
```

After block `H + 100`:
- Miner can broadcast the latest state update (claims accumulated earnings)
- If miner is absent, pool broadcasts refund at `H + N`
- Cooperative close: both sign a clean settlement tx

### Why This Is Safe

**No malleability vector**: The coinbase txid is committed to the merkle root, which is committed to the block header hash (PoW). The pool constructs the coinbase, computes the txid, constructs the refund tx referencing it, then mines the block. No mempool relay, no third-party malleation opportunity. This is actually *safer* than a standard Spillman channel whose funding tx passes through the mempool.

**No script restriction**: Bitcoin consensus places no constraint on coinbase output script types. [`CheckTransaction()`](https://github.com/bitcoin/bitcoin/blob/master/src/consensus/tx_check.cpp) validates the input (scriptSig 2-100 bytes, null prevout) but outputs can be any valid scriptPubKey. Coinbase transactions [bypass all standardness checks](https://github.com/bitcoin/bitcoin/blob/master/src/policy/policy.cpp) because they never enter the mempool. A P2TR output wrapping a MuSig2 2-of-2 is indistinguishable from any other Taproot output.

**SegWit protection**: Even if someone could somehow alter the coinbase after mining (they can't), SegWit protects the spending transaction's witness from malleation.

## Analysis: Where It Works

### The Free Lockup Is Real

The economic argument is sound: if `refund_nLockTime <= H + 100`, the pool bears zero additional opportunity cost from the channel construction. The funds were going to be immovable for 100 blocks regardless. Setting `refund_nLockTime = H + 100` makes the Spillman refund and coinbase maturity expire simultaneously.

For longer-lived channels (`refund_nLockTime = H + 1000`, roughly one week), the first 100 blocks are still "free" and only blocks 101-1000 represent actual lockup commitment.

### OP_CSV Formulation

A cleaner version uses [`OP_CHECKSEQUENCEVERIFY` (BIP-68/BIP-112)](https://github.com/bitcoin/bips/blob/master/bip-0068.mediawiki) instead of absolute `nLockTime`:

```
Refund script path (Taproot script-path spend):
  <100> OP_CSV OP_DROP <pool_key> OP_CHECKSIG
```

`OP_CSV = 100` on a coinbase output creates perfect alignment: the relative timelock requirement (`spend_height - confirm_height >= 100`) is identical to the maturity requirement. They are the same check expressed differently.

### Directionality Is Correct

Pool→miner is a one-way value flow. Spillman channels are unidirectional. The pool (sender/funder) creates incrementally-larger payments to the miner (receiver) as shares are submitted. This is the natural direction.

### On-Chain Efficiency

The coinbase output itself IS the channel funding — no separate funding transaction required. Compared to opening a standard payment channel after maturity:

| Approach | Funding tx cost | Settlement tx cost | Total |
|----------|----------------|-------------------|-------|
| Wait 100 blocks, then open Spillman | ~140 vB | ~110 vB | ~250 vB |
| Coinbase-funded Spillman | 0 (IS the coinbase) | ~110 vB | ~110 vB |
| Direct coinbase payout (OCEAN) | 0 (IS the coinbase) | 0 | 0 |

The coinbase Spillman saves one on-chain transaction vs. a post-maturity channel open, but costs one settlement tx that direct coinbase payout avoids entirely.

## Analysis: Where It Breaks Down

### 1. Reorg Risk During Maturation

The 100-block maturity rule exists because blocks can be reorged. If the block at height `H` is orphaned:
- The coinbase ceases to exist
- The 2-of-2 multisig UTXO vanishes
- All state updates become worthless

This means state updates accumulated during blocks `H` to `H+99` carry reorg risk. A miner accepting "I'm owed 50,000 sats based on the latest state update" must trust that the block won't be reorged. For deep blocks (6+ confirmations), this risk is negligible. For the first few blocks, it's real.

**Mitigation**: Don't credit high-confidence state updates until 6+ confirmations. Use the early blocks for tentative accounting that firms up as confirmations accrue. This is how every other coinbase-dependent system works (exchanges require 3-6 confirmations).

### 2. Pool Topology Scaling

A pool with 1,000 miners would need 1,000 separate MuSig2 outputs in the coinbase — one per miner. Each P2TR output is 43 bytes. 1,000 outputs = ~43 KB in the coinbase transaction alone, consuming significant block weight.

OCEAN currently manages ~62 outputs per coinbase with direct payouts and already hits firmware-imposed size limits. Spillman channels use the same output size (P2TR is P2TR) but add per-channel state management (O(N) refund txs, O(N × shares) state updates).

**Mitigation**: Combine with a factory-like structure. A single coinbase output funds a tree (timeout tree or SuperScalar-style construction) whose leaves are individual Spillman channels. This is the natural extension — and interestingly, [ZmnSCPxj's SuperScalar proposal](https://delvingbitcoin.org/t/superscalar-laddered-timeout-tree-structured-decker-wattenhofer-factories/1143) already includes "Spillman-style simplex channels" as leaf-level components.

### 3. Lightning Already Captures This

BOLT #2 specifies coinbase-funded Lightning channels:

> "MUST wait for at least 100 blocks if the funding transaction is the coinbase transaction."

A standard Lightning channel funded from coinbase gets the same "free 100-block lockup" benefit while being bidirectional, penalty-enforced, fee-bumpable, and routable. The Spillman alignment isn't unique to Spillman — it's a property of ANY channel funded from coinbase.

**Counter-argument**: Spillman's simplicity is the point. No routing, no penalty mechanism, no persistent node required, no watchtower needed. For a mining payout channel that lasts hours-to-days with a known counterparty, Lightning's complexity may be unjustified overhead. The miner doesn't need to route payments through this channel — they just need to receive their accumulated share earnings.

### 4. Direct Coinbase Is Simpler

[OCEAN's TIDES](https://ocean.xyz/docs/tides) approach: one P2TR output per miner in the coinbase. Zero additional transactions. Non-custodial by construction. Miners wait 100 blocks, then spend normally. [Eligius](https://en.bitcoin.it/wiki/Eligius) (Luke Dashjr, 2011-2018) pioneered this pattern.

The Spillman channel adds complexity (refund pre-signing, state management, settlement tx) for what benefit? Two possible advantages:

1. **UTXO consolidation**: A miner paid via direct coinbase for 30 blocks accumulates 30 UTXOs. A Spillman channel accumulating 30 blocks of shares settles to 1 UTXO. At 67 vB per input to spend, this saves `29 × 67 × fee_rate` in future spending costs. At 10 sat/vB: ~19,430 sats saved. Non-trivial.

2. **Instant credit**: State updates can be treated as "pending balance" even before maturity. The miner sees their earnings accumulate in real-time rather than waiting for each coinbase to mature independently. UX improvement.

### 5. The 100-Block Window Is Short

At 10 min/block, 100 blocks ≈ 16.7 hours. A pool with 3% of network hashrate finds ~3.4 blocks in that window. A Spillman channel lasting exactly 100 blocks would process only 3-4 payout events for such a pool.

**But the channel doesn't have to end at 100 blocks.** Setting `refund_nLockTime = H + 1000` (~1 week) gives a meaningful operational window. The first 100 blocks are "free"; blocks 101-1000 are conventional lockup that the pool voluntarily accepts. The thesis's insight is about the free *runway*, not the total lifetime.

## Comparison with Related Work

### vnprc's CTV-Coinbase Construction

vnprc's [CTV-coinbase proposal](https://delvingbitcoin.org/t/ctv-op-templatehash-and-op-inputamounts/1682) uses `OP_CHECKTEMPLATEVERIFY` to commit to a payout tree in the coinbase. Kulpreet Singh's ["Trading Shares for Bitcoin"](https://delvingbitcoin.org/t/mining-pool-payouts-using-ctv-commitments-in-the-coinbase/1547) extension proposes "miners trade shares off-chain during the 100-block window to consolidate the tree." This recognizes the same design space — the 100-block maturity as productive time for off-chain settlement — but uses CTV commitment trees rather than Spillman channels. CTV requires a soft fork; Spillman works today.

### SuperScalar (ZmnSCPxj)

[SuperScalar](https://delvingbitcoin.org/t/superscalar-laddered-timeout-tree-structured-decker-wattenhofer-factories/1143)'s three-layer architecture (timeout-tree root, Decker-Wattenhofer intermediate, LN-Penalty leaves) is designed for the LSP topology (one operator, many users) and requires no consensus changes. It explicitly includes "Spillman-style simplex channels" for efficient cooperative closes. ZmnSCPxj also proposed a [pluggable channel factory BOLT](https://delvingbitcoin.org/t/pluggable-channel-factories/1252) (November 2024) allowing existing LN software to manage factory channels via plugin. A coinbase-funded SuperScalar would combine factory-level scaling with the free-lockup insight.

### ehash/hashpool Ecash Approach

The ehash project issues ecash tokens immediately upon share submission, deferring sat-denomination until after coinbase maturity. Tokens are transferable during the 100-block wait. This solves the same "idle maturity period" problem differently — tokenization rather than channels. Trade-off: ecash requires trust in the mint for the token lifecycle; Spillman is trustless (counterparty can always broadcast latest state).

## Open Questions

1. **Is the UTXO consolidation benefit worth the protocol complexity?** For a miner receiving 30 direct coinbase outputs per day vs. settling 1 Spillman channel per day, the savings are ~19K sats at moderate fees. Is that enough to justify the key-exchange and state-management overhead?

2. **Can a coinbase-funded SuperScalar factory with Spillman leaves achieve practical scale?** The topology match (one pool, many miners, one-way flows) seems ideal for SuperScalar. Has anyone analyzed this specific combination?

3. **Pre-mining protocol**: The refund must be signed before the block is mined (you need the coinbase txid to construct it). In SV2 with Job Declaration, the miner controls the template. Could the JDC handle the key exchange and refund pre-signing as part of template construction? The coinbase txid is deterministic from the template, so this seems feasible.

4. **Reorg-safe state crediting**: What's the minimum confirmation depth before a rational miner should treat Spillman state updates as "probably safe"? Is 6 blocks sufficient, or does the all-or-nothing nature of coinbase evaporation warrant higher thresholds?

5. **Hybrid construction**: A coinbase funds a single Spillman channel to an ecash mint. The mint issues tokens to individual miners. The channel consolidates what would be N separate coinbase outputs into 1, and the mint handles the fan-out via blind signatures. Is this the practical sweet spot?

## Conclusion

The alignment between coinbase maturity and Spillman refund timelocks is genuine, mechanically sound, and (as far as I can determine) previously unobserved as an explicit construction. The "free lockup" argument holds: `nLockTime <= H + 100` costs nothing because the funds are immovable anyway.

However, "perfect" overstates the fit. The construction faces real challenges at pool scale (O(N) outputs, O(N) state management), competes with simpler alternatives (direct coinbase, Lightning), and the 100-block window alone is too short for meaningful standalone utility.

The insight's highest value is probably not as a standalone channel construction, but as a building block: coinbase-funded factory roots whose leaves are Spillman channels, or coinbase-funded channels to aggregation points (ecash mints, LSPs) that handle the per-miner fan-out. The free 100-block runway makes the first tier of any such construction costless.

I'd be interested in whether anyone has explored coinbase-funded SuperScalar specifically, or whether there are consensus/relay policy considerations I've missed that would prevent a P2TR MuSig2 output in a coinbase from being spent cooperatively at maturity.

## References

- [Jeremy Spilman's original payment channel proposal](https://lists.linuxfoundation.org/pipermail/bitcoin-dev/2013-April/002433.html) (April 2013)
- [BIP-65: OP_CHECKLOCKTIMEVERIFY](https://github.com/bitcoin/bips/blob/master/bip-0065.mediawiki) — motivated by Spillman channel safety
- [BIP-68: Relative Lock-Time](https://github.com/bitcoin/bips/blob/master/bip-0068.mediawiki) — OP_CSV for modern channel constructions
- [BOLT #2: Peer Protocol](https://github.com/lightning/bolts/blob/master/02-peer-protocol.md) — coinbase-funded channel spec
- [BOLT Issue #1011](https://github.com/lightning/bolts/issues/1011) — "Miners can evade the 100 block relative timelock with lightning" (July 2022)
- [BOLT PR #1338](https://github.com/lightning/bolts/pull/1338) — coinbase channel_ready delay (merged June 2026)
- [LND PR #7925](https://github.com/lightningnetwork/lnd/pull/7925) — coinbase maturity funding implementation (merged October 2023)
- [Luke Childs: Spillman-funded ecash mints](https://gist.github.com/lukechilds/307341239beac72c9d8cfe3198f9bfff) (November 2024)
- [NUT-XX: Spillman Channel Funding (Cashu PR #296)](https://github.com/cashubtc/nuts/pull/296)
- [SuperScalar: Laddered Timeout-Tree-Structured Decker-Wattenhofer Factories](https://delvingbitcoin.org/t/superscalar-laddered-timeout-tree-structured-decker-wattenhofer-factories/1143) (ZmnSCPxj, November 2024)
- [Pluggable Channel Factories](https://delvingbitcoin.org/t/pluggable-channel-factories/1252) (ZmnSCPxj, November 2024)
- [vnprc: CTV + OP_TEMPLATEHASH coinbase payouts](https://delvingbitcoin.org/t/ctv-op-templatehash-and-op-inputamounts/1682)
- [Kulpreet Singh: Trading Shares for Bitcoin](https://delvingbitcoin.org/t/mining-pool-payouts-using-ctv-commitments-in-the-coinbase/1547)
- [OCEAN TIDES documentation](https://ocean.xyz/docs/tides)
- [Eligius Pool](https://en.bitcoin.it/wiki/Eligius) — first production coinbase-direct payouts (2011-2018)
- [Bitcoin Wiki: Contracts — Rapidly-adjusted micropayments](https://en.bitcoin.it/wiki/Contracts#Example_7:_Rapidly-adjusted_.28micro.29payments_to_a_pre-determined_party)
- [Bitcoin Core `tx_verify.cpp`](https://github.com/bitcoin/bitcoin/blob/master/src/consensus/tx_verify.cpp) — coinbase maturity check
- [Bitcoin Core `tx_check.cpp`](https://github.com/bitcoin/bitcoin/blob/master/src/consensus/tx_check.cpp) — no coinbase output script restrictions
- [Stratum V2 Non-Custodial Payouts RFC](https://github.com/stratum-mining/sv2-spec/discussions/192) (April 2026)
