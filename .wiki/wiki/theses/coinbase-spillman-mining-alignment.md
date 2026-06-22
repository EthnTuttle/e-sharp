---
title: "Thesis: Spillman channels are perfect for mining since creating a coinbase Spillman channel helps account for the 100 block coinbase lockup"
type: thesis
status: completed
created: 2026-06-21
updated: 2026-06-21
verdict: partially-supported
confidence: medium
core_claim: "Coinbase outputs naturally fund Spillman channels at zero additional lockup cost because the 100-block maturity rule already enforces the minimum nLockTime the channel needs"
key_variables: [spillman-channel, coinbase-maturity-100-blocks, mining-pool-payout-topology, nLockTime-alignment]
falsification: "If coinbase outputs cannot fund 2-of-2 multisig, if the 100-block window is unusable for state updates, or if the construction is strictly dominated by existing alternatives"
---

# Thesis: Coinbase Spillman Channels for Mining

## Core Claim

Spillman channels are a natural fit for mining pool payouts because a coinbase output paying to a 2-of-2 multisig creates a payment channel where the refund timelock (nLockTime ≥ height+100) is costless — the 100-block coinbase maturity already prevents spending, so the Spillman lockup adds zero additional opportunity cost.

## Key Variables

1. **Spillman channel**: One-way (sender→receiver), time-bounded, nLockTime refund
2. **Coinbase maturity**: 100-block consensus rule preventing coinbase output spending
3. **Mining payout topology**: Pool→miner, one-way value flow, per-share incremental
4. **nLockTime alignment**: Refund timelock ≤ maturity period = zero additional lockup cost

## Testable Prediction

If true: the 100-block maturity maps directly to a Spillman refund timelock (costless), the one-way direction matches payouts, and the construction should be more capital-efficient than standard alternatives.

## Falsification Criteria

- Coinbase outputs cannot fund 2-of-2 multisig scripts ❌ (FALSIFIED — they can)
- The 100-block window is too short for meaningful operation ⚠️ (PARTIALLY TRUE)
- Standard alternatives (direct coinbase, Lightning) are strictly superior ⚠️ (CONTEXT-DEPENDENT)
- The construction has fatal implementation barriers ⚠️ (SIGNIFICANT but not fatal)

---

## Evidence For

### Strong (Specification/Implementation Level)

1. **BOLT #2 specifies coinbase-funded channels** (Quality 5/5): The Lightning specification explicitly handles coinbase-funded channels: "MUST wait for at least 100 blocks if the funding transaction is the coinbase transaction." Validates the construct exists in production specs.

2. **LND implemented coinbase maturity detection** (Quality 5/5): PR #7925 (merged Oct 2023, v0.18.0) detects coinbase-funded channels and delays `channel_ready` 100 blocks. Working production code.

3. **No consensus restriction on coinbase output scripts** (Quality 5/5): Bitcoin Core `tx_check.cpp` places NO restrictions on coinbase output scripts. Any valid scriptPubKey (P2WSH, P2TR, bare multisig) can appear in coinbase outputs.

4. **Malleability is NOT a problem** (Quality 5/5): The coinbase txid is committed to via the block's merkle root (PoW). No mempool exposure, no third-party malleation vector. SegWit makes spending txs safe. Coinbase Spillman is actually SAFER than normal Spillman.

5. **Bitcoin Wiki lists mining payouts as canonical Spillman use case** (Quality 4/5): "Rapidly-adjusted micropayments to a pre-determined party" — mining pool payouts are the motivating example.

### Moderate (Proposal/Expert Level)

6. **Luke Childs' "constraints-as-features" pattern** (Quality 4/5): Demonstrated that Spillman's limitations (unidirectional, time-bounded) become advantages in the right context. Thesis applies identical reasoning to mining.

7. **OP_CSV = 100 perfectly subsumes coinbase maturity** (Quality 4/5): A relative timelock of 100 blocks on the refund clause makes maturity and refund spendability coincide exactly. Cleaner than absolute nLockTime.

8. **SV2 Job Declaration enables miner-controlled coinbase outputs** (Quality 4/5): Under DATUM/SV2, miners construct their own block templates and can embed arbitrary scripts in coinbase outputs. Infrastructure exists.

9. **MuSig2/Taproot makes Spillman outputs indistinguishable from regular P2TR** (Quality 4/5): No on-chain privacy cost. A coinbase with Spillman channel outputs looks identical to one with regular payouts.

10. **Zero additional opportunity cost is mechanically correct** (Quality 4/5): nLockTime ≤ height+100 is redundant with the maturity rule. The lockup IS free in time-value terms. The economic argument holds at the individual-channel level.

---

## Evidence Against

### Strong (Fatal or Near-Fatal)

1. **Reorg risk during maturation window** (Quality 5/5, Severity: HIGH): If the block containing the coinbase is reorged, the channel ceases to exist. All state updates become worthless. The 100-block maturity exists BECAUSE of reorg risk. Counterparties accepting state updates during this window face real loss exposure. The channel is not safely operable until AFTER the "free" period ends.

2. **Pool mining topology mismatch** (Quality 5/5, Severity: HIGH): A single coinbase must pay thousands of miners. One Spillman output per miner in the coinbase creates hundreds of multisig outputs, exploding block weight. OCEAN already hits practical limits with ~62 direct outputs per coinbase. Spillman outputs are the same size as direct outputs BUT require individual state management (O(N) complexity).

3. **BOLT #2 already captures the same benefit with Lightning** (Quality 5/5, Severity: HIGH): Standard Lightning channels can be coinbase-funded too, with the same 100-block wait. Lightning is strictly superior: bidirectional, penalty-enforced, fee-bumpable, routable. The thesis's insight isn't unique to Spillman.

### Moderate (Significant Weaknesses)

4. **100 blocks is quantitatively too short** (Quality 4/5): Only 3-30 pool payouts fit in 100 blocks depending on pool size. Per-miner amounts often below dust. Channel overhead (1,100 sats settlement) may exceed the UTXO consolidation benefit.

5. **Opportunity cost of counterparty commitment** (Quality 4/5): Committing to a specific pool at coinbase creation burns optionality. Plain maturity-wait preserves full flexibility. "Free" conflates time-cost (zero) with optionality-cost (nonzero).

6. **Pre-mining key exchange required** (Quality 4/5): The 2-of-2 multisig and refund pre-signing must happen BEFORE mining. Adds protocol complexity (key exchange + refund signing per template). No existing mining stack supports this.

7. **OCEAN direct coinbase is strictly simpler and cheaper** (Quality 4/5): Zero additional fees, zero state management, zero protocol changes. The "problem" (coinbase maturity) is one the industry has largely accepted rather than engineered around.

8. **No fee-bumping mechanism** (Quality 3/5): Spillman lacks anchor outputs. Settlement tx fee set at creation may be insufficient during fee spikes.

---

## Nuances & Caveats

### The Thesis Holds Under These Conditions

- **Direction**: Pool→miner (reverse-Spillman). Pool funds, miner receives incrementally.
- **Channel lifetime > 100 blocks**: The "free" first 100 blocks provide a bonus; the channel's real utility comes from extended operation (e.g., nLockTime = height+1000 for ~1 week).
- **Large miners only**: Per-block earnings must exceed dust threshold (546+ sats for P2WSH, 330 for P2TR).
- **Pool controls coinbase**: Either solo mining or cooperative pool (SV2/DATUM).
- **Post-maturity operation is the real value**: The channel becomes a conventional Spillman after 100 blocks, with the first 100 blocks as "free runway" for setup.

### The Thesis Fails Under These Conditions

- **"Perfect" is claimed**: The alignment is elegant but not a complete solution.
- **Small/medium miners**: Per-block earnings too low for viable channel capacity.
- **Standard pool mining mode**: Pool controls coinbase without miner input.
- **Short-lived relationships**: Pool switching invalidates channels.
- **Compared to OCEAN direct**: Spillman adds complexity for marginal UTXO consolidation benefit.
- **Compared to ecash (ehash model)**: Ecash tokens are transferable during maturity; Spillman funds are locked.

### Novel Synthesis (Not Previously Proposed)

This specific combination — coinbase output AS Spillman funding with maturity-aligned refund — has **never been explicitly proposed** in any discoverable source. The closest precedents:
- BOLT #1011 (2022): Noted the interaction as a "vulnerability to patch"
- Luke Childs (2024): Applied identical "constraints-as-features" pattern to ecash
- vnprc CTV-coinbase (2025): Recognized 100-block window as productive time for off-chain settlement
- bitcoinj (2013): Implemented Spillman with mining as stated motivating use case

---

## Verdict

**Status**: Partially Supported
**Confidence**: Medium

**Summary**: The mechanical alignment between coinbase maturity and Spillman refund timelocks is genuine and novel — nLockTime ≤ height+100 is truly costless, the construction is consensus-valid, and the directionality (pool→miner) is correct. However, "perfect" overstates the fit. The construction faces significant practical challenges (reorg risk during maturation, topology scaling, pre-mining protocol requirements) and is dominated by existing alternatives (Lightning with coinbase funding captures the same benefit; OCEAN direct coinbase is simpler; ehash ecash is more flexible).

**Strongest supporting evidence**:
- BOLT #2 specifying coinbase-funded channels as valid
- Zero additional opportunity cost is mechanically provable
- Bitcoin Wiki listing mining as canonical Spillman use case
- Luke Childs' precedent: "Spillman constraints become features in the right context"

**Strongest opposing evidence**:
- Reorg risk makes the 100-block "free" window operationally risky
- Lightning already captures the same coinbase-maturity alignment while being strictly superior
- Pool topology (one coinbase, many miners) doesn't scale without factory-like structures
- OCEAN direct coinbase is simpler and cheaper

**Key caveats**:
- The thesis is most valid as: "coinbase maturity provides free runway for a Spillman channel whose total lifetime exceeds 100 blocks" — not as "100 blocks IS the channel lifetime"
- SuperScalar (ZmnSCPxj) already includes Spillman-style simplex channels in its factory design for exactly this one-way LSP→user topology
- The insight's real value may be in a HYBRID: coinbase funds a factory/tree that contains Spillman leaves to individual miners

**What would change this verdict**:
- A working implementation demonstrating practical benefits over OCEAN-style direct coinbase
- SuperScalar or similar factory using coinbase-funded Spillman leaves at scale
- Evidence that UTXO consolidation savings materially exceed channel management costs

**Suggested follow-up theses**:
1. "A SuperScalar factory funded from a coinbase output could onboard hundreds of miners from a single UTXO while providing Spillman-style payout channels during the maturity window"
2. "OP_CSV = 100 on a coinbase-funded channel creates identical security properties to standard maturity wait while enabling off-chain settlement accumulation"
3. "For solo miners with SV2 Job Declaration, a coinbase Spillman to an ecash mint eliminates custodial risk during the 100-block maturity window"
