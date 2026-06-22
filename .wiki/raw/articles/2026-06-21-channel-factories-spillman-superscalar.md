---
title: "Channel Factories, Spillman Channels, and SuperScalar"
source: https://bitcoinops.org/en/topics/channel-factories/
type: article
tags: [channel-factories, spillman, superscalar, ark, covenants, timeout-trees, scaling]
date: 2026-06-21
confidence: high
summary: "Channel factories reduce LSP on-chain costs 90%+. Spillman channels (2013) are one-way time-locked channels that appear as components in SuperScalar. SuperScalar is ZmnSCPxj's LSP-focused factory requiring no consensus changes. Ark is live on mainnet as a factory-adjacent construction."
---

# Channel Factories, Spillman Channels, and SuperScalar

## Spillman Channels (2013)

The earliest practical Bitcoin payment channel. Named after Jeremy Spillman.

### How They Work

1. **Funding tx**: Sender creates a transaction paying to a 2-of-2 multisig between sender and receiver. Broadcast on-chain.
2. **Refund mechanism**: Before broadcasting funding tx, sender obtains a pre-signed refund transaction with nLockTime set in the future (e.g., 30 days). Ensures sender recovers funds if receiver disappears.
3. **Payment updates**: Sender creates incrementally-updated transactions spending from the 2-of-2 multisig, each shifting more value to receiver. Each new tx signed by sender and given to receiver.
4. **Settlement**: Receiver broadcasts the latest payment tx before nLockTime expires, or sender reclaims via refund tx after timeout.

### Limitations

- One-way only (value flows sender → receiver exclusively)
- Timelock expiry risk (receiver must settle before timeout)
- Transaction malleability vulnerability (pre-SegWit)
- Limited channel lifetime (must close before nLockTime)

### Evolution

- **CLTV channels (2014)**: OP_CHECKLOCKTIMEVERIFY replaced nLockTime
- **Decker-Wattenhofer duplex (2015)**: Bidirectional via "decrementing timelocks" — each state update uses shorter relative timelock
- **Poon-Dryja / Lightning (2016)**: Bidirectional + unlimited updates via penalty mechanism
- **Eltoo/LN-Symmetry**: Any later state replaces earlier state without penalties (requires APO)

### Relevance to SuperScalar

ZmnSCPxj's SuperScalar explicitly includes "Spillman-style simplex channels" as an optional component offering "more efficient cooperative closes, though less efficient unilateral ones." Relevant where one-way value flows are acceptable (LSP pushing liquidity to users).

---

## Channel Factories

### Definition

Multi-party funding transactions enabling off-chain channel creation. Multiple users deposit into a shared on-chain UTXO (multisig), then use off-chain transactions to allocate funds into bilateral Lightning channels.

### Architecture

```
Layer 0 (on-chain):  Single funding tx → shared UTXO
Layer 1 (allocation): Off-chain allocation txs dividing funds
Layer 2 (channels):   Standard LN payment channels
```

### Cost Savings

Original Burchert-Decker-Wattenhofer 2017 result: "20 users could cooperate to create an onchain transaction about 10 times larger than a normal two-party open but which opened a total of 190 channels" — a 19x efficiency gain per channel.

"90% or more reduction in Lightning Network onchain size and fee costs" for large user populations under ideal conditions.

### Key Challenge

"The chance of a participant becoming unresponsive approaches 100% as the number of participants increases" — all-or-nothing cooperative closure becomes impractical. This is the fundamental problem all factory designs must address.

---

## SuperScalar (ZmnSCPxj, November 2024)

Designed specifically for the LSP topology: one dedicated operator + many end users. **Requires NO consensus changes.**

### Three-Layer Architecture

1. **Leaf level**: Standard LN-Penalty channels (user ↔ LSP). Reuses existing LN code.
2. **Intermediate level**: Decker-Wattenhofer duplex channels. Contains LSP + all users in subtree. Enables rebalancing. Limited state updates (conserved by restricting to rebalancing only).
3. **Root level**: Timeout-tree with n-of-n multisig (since CTV unavailable). Everyone in subtree must sign.

### Laddering

Multiple overlapping factory instances with staggered timeouts:
- One expires in 30 days with 20 users
- Another in 40 days with 50 users
- New users onboard at different timepoints

### Critical Properties

- LSP cannot steal funds
- No Bitcoin consensus changes required
- Users can be "fairly regularly offline"
- "Users get the rest of the funds if the LSP times out" (reversed from traditional direction)
- Entire factory is "a single UTXO"
- Users can make Lightning payments within the factory
- Monthly rollovers via Lightning self-payments into new tree positions

### Spillman Component

Optional Spillman-style simplex channels for efficient cooperative closes in one-way LSP-to-user liquidity flows.

### Pluggable Factory BOLT Spec (November 2024)

ZmnSCPxj proposed "a small set of changes to the BOLT specification to allow existing LN software to manage LN-Penalty payment channels within a channel factory using a software plugin."
- Factory operations parallel splicing (code reuse)
- Channels within factories resemble zero-conf channels (more code reuse)
- Deliberately excludes channel announcements to accelerate adoption

### Tradeoffs

- Technical complexity (three different channel types)
- Multi-signer coordination limits participant count without CTV
- Monthly timeouts require periodic user interaction
- Unilateral close requires publishing "the whole tree" on-chain
- DW channels have limited state updates (mitigated by rebalancing-only use)
- ZmnSCPxj's own assessment: "Overly complicated at this point, but I think it works out"

### Status

Proposal/specification stage. Single-vendor implementable. No production deployment yet.

---

## Ark Protocol

### How It Works

- Users share on-chain UTXOs via trees of pre-signed offchain transactions
- Value as vTXOs (virtual UTXOs) — individual stakes in shared outputs
- ASP (Ark Service Provider) runs periodic rounds constructing/signing transaction trees
- Root transaction broadcast on-chain; branches/leaves held offchain
- vTXOs expire per absolute timelock; users must refresh before expiry
- Unilateral exit: broadcast branch+leaf chain
- Cooperative exit: spend vTXO for on-chain UTXO from ASP

### Trust Model

Receivers must trust sender won't collude with ASP to double-spend. Weaker than Lightning's trustless HTLCs.

### Covenant Impact

Works without consensus changes but "would support significantly more users and achieve greater fee efficiency if CTV were added." Without covenants: ~6.3M annual on-chain txs per operator (~200 operators would fill all block space).

### Ark as Channel Factory (Rene Pickhardt, January 2026)

"Many channel owners batching their channel liquidity changes (opens, closes, splices) using the vTXO structure of Ark" — using Ark as a flexible channel factory rather than an end-user payment solution. Built-in batch expiration enables automatic liquidity reclamation.

### Implementation Status (2026)

Arkade and Second (formerly Bark) operating on Bitcoin mainnet with wallet SDKs released.

### Capital Cost

At 1.5% annual interest on held capital, per-transaction cost ~0.125% — roughly 50x higher than median LN routing fees (0.0026%). Better for onboarding/infrequent users than routing.

---

## Covenant Opcodes and Factory Requirements

| Opcode | BIP | Status (mid-2026) | Factory Relevance |
|--------|-----|-------------------|-------------------|
| OP_CTV | BIP-119 | Proposed, signet testing, no activation | Timeout trees without interactive signing |
| SIGHASH_ANYPREVOUT | BIP-118 | Proposed, signet testing | Eltoo/LN-Symmetry; rebindable signatures |
| OP_CHECKSIGFROMSTACK | BIP-348 | BIP merged Dec 2024 | CTV+CSFS emulate APO |
| OP_EVICT | Proposed 2022 | Early proposal | Dynamic participant removal |
| OP_CAT | BIP-347 | Signet (Bitcoin Inquisition May 2024) | Recursive covenants with CSFS |

### Which Designs Need Which Opcodes

| Design | Required | Notes |
|--------|----------|-------|
| SuperScalar | **NONE** | Uses n-of-n multisig |
| Ark (basic) | **NONE** | Pre-signed txs + interactive rounds |
| Ark (efficient) | CTV beneficial | Non-interactive, more users |
| Traditional factories | **NONE** | Pre-signed, all-party signing |
| LN-Symmetry factories | APO (or CTV+CSFS) | Symmetric state updates |
| CTV timeout trees | CTV | "Millions of channels" from 1 tx |

**Political reality**: Developer opinion polling occurred Dec 2024. No consensus on activation. No soft fork has a credible timeline as of mid-2026.

---

## Timeout Trees

Non-interactive tree of pre-committed transactions:
- Root on-chain UTXO → binary tree of off-chain txs → leaf channels
- Each leaf has an absolute timelock; tree expires and funds return to creator
- With CTV: single on-chain tx can commit to "millions of channels"
- Without CTV: requires all-party signing (impractical at scale)
- Fee-dependent timelocks (proposed Jan 2024) could prevent mass forced expirations during fee spikes

---

## Cost Reduction Summary

| Construction | Available Now? | Cost Reduction | Limitation |
|--------------|---------------|----------------|------------|
| SuperScalar | Implementable (no deployment yet) | 5-20x | Participant count limited by coordination |
| Ark (basic) | Yes (mainnet) | Variable | Capital-intensive, interactivity |
| CTV timeout trees | Needs soft fork | 90-99%+ | No activation timeline |
| Traditional factories | Theoretically | ~90% | N-party coordination impractical |
| Batched exits (Ingala) | Needs CTV | ~50% per exit, 99% for groups | No activation timeline |

---

## Relevance to e# (LSP Context)

For an LSP serving miners:
- **SuperScalar** is the most relevant proposal — designed for the LSP topology (one operator + many users), requires no consensus changes, uses existing LN code
- **Ark-as-factory** could batch channel operations but adds ASP complexity
- **Spillman channels** relevant if e# ever pushes one-way liquidity to miners (LSP → miner for payout channels)
- **Covenant opcodes** would be transformative but have no timeline — don't design around them

Practical near-term: individual channel opens (LSPS1/2) + splicing for resizing. Medium-term: SuperScalar if/when someone implements it.
