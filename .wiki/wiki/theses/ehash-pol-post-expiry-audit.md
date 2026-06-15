---
title: "Thesis: ehash post-expiry PoL audit is game-theoretically sound and technically feasible"
type: thesis
status: completed
created: 2026-06-06
updated: 2026-06-06
verdict: supported
confidence: high
core_claim: "An ehash mint achieves full cryptographic auditability by publishing keyset DBs after expiry, with miners voluntarily revealing proofs"
key_variables: [post-expiry-publication, miner-incentive, privacy-safety, game-theory, technical-feasibility]
falsification: "Fails if miners have no rational incentive to reveal, if post-expiry reveal leaks privacy, if mint can cheat undetectably, or if ehash architecture breaks PoL assumptions"
---

# Thesis: ehash post-expiry PoL audit is game-theoretically sound and technically feasible

## Core Claim
An ehash mint can achieve cryptographic accountability by publishing keyset databases after expiry, with miners verifying their proofs are included — and this works both as a game-theoretic incentive structure and as a technically implementable system.

## Verdict

**Status**: Supported
**Confidence**: High

**Summary**: The scheme is game-theoretically sound for ehash's specific architecture and technically trivial to implement (~50-100 lines atop existing infrastructure). ehash's keyset lifecycle maps almost perfectly onto callebtc's PoL epoch concept, and the forfeiture model actually STRENGTHENS auditability by creating closed-form accounting (expected outstanding = 0 after expiry). The claim must be weakened from "full cryptographic auditability" to "cryptographic accountability with high detection probability for systematic fraud" — individual theft via unprovable LN censorship remains an acknowledged gap.

**Strongest supporting evidence**:
- ehash's `Expired` state already tracks `unredeemed_ehash`/`unredeemed_sats` — the audit equation is closed-form
- CDK already stores all blind signatures per keyset with DLEQ proofs (NUT-12) — publication is a query, not new infrastructure
- The "1-of-N" detection property means even 10% verification rate creates near-certain detection for omission fraud
- The iterated game structure (miners mine across many keysets) creates rational cooperation without altruism
- Automated wallet verification converts the game from "will miners bother?" to "will miners run updated software?"
- Block-height-based expiry means Bitcoin blocks themselves serve as timestamps — no OpenTimestamps needed

**Strongest opposing evidence**:
- Free-rider problem is real in the one-shot sense — mitigated by iterated game + automation, but not eliminated
- Privacy leakage on reveal is non-zero: links hpub to mining activity in that epoch (mitigated by disposable hpubs)
- Mint can cheat within the "forfeiture margin" — whatever fraction of tokens historically go unredeemed is the undetectable theft budget
- Unprovable LN theft (callebtc acknowledges): mint can accept burn proofs but never route the LN payment. Invisible to PoL.
- Sybil concern: mint operator can manufacture fake "verifying miners" to create appearance of audit participation
- Rapid keyset rotation creates many small audit reports vs callebtc's monthly cadence

**Key caveats**:
- "Full cryptographic auditability" is too strong a claim — use "cryptographic accountability" or "probabilistic audit"
- ehash's forfeiture model means the undetectable cheating budget = expected forfeiture rate (e.g., if 5% of tokens historically expire unredeemed, mint can steal up to 5% per keyset)
- Privacy is structurally preserved — mint publishes only `C_` values (blinded), never locking scripts or hpubs. Fraud proof reveals `(x, C)` which doesn't link to mining identity.
- The audit is reputational (fraud detected → miners exit), not consensus-enforced (fraud detected → mint stopped)

**What would change this verdict**:
- If forfeiture rates are consistently >20%, the undetectable theft margin becomes uncomfortably large → weaken to "Partially Supported"
- If a formal game-theory proof shows the iterated game doesn't converge → weaken to "Partially Supported"
- Adding a bounty mechanism (forfeit pool → first prover) would strengthen to "Strongly Supported"

## Evidence For

### Technical Feasibility — STRONG

1. **All data already exists in CDK/ehash-mint** (Strong — code analysis):
   - `get_blind_signatures_for_keyset()` retrieves all issued blind sigs with DLEQ proofs
   - Proof state tracking (`Unspent`/`Pending`/`Spent`) gives the burn-proof list
   - `KeysetLifecycle` tracks `total_issued_ehash`, `redeemed_ehash`, `unredeemed_ehash`
   - SQLite tables (`ehash_keysets`, `ehash_keyset_melting`, `ehash_keyset_expired`) are trivially exportable
   - **Implementation estimate**: ~50-100 lines for a `/v1/audit/keyset/{id}` endpoint

2. **Closed-form audit equation** (Strong — architectural):
   ```
   total_issued_ehash == redeemed_ehash + unredeemed_ehash
   available_sats == paid_out_sats + unredeemed_sats
   count(blind_signatures) == total_issued_ehash
   sum(spent_proof_amounts) == redeemed_ehash
   ```
   After expiry, these are STATIC — can be verified by anyone with the published data.

3. **Block-based anchoring** (Strong — architectural):
   - `PayoutTrigger::BlockFound { block_hash }` — verifiable on Bitcoin chain
   - `PayoutTrigger::LnPayment { payment_hash }` — verifiable with preimage
   - Expiry at `entered_at_height + melting_expiry_blocks` — Bitcoin blocks ARE timestamps

4. **Data volume is trivial** (Strong — calculation):
   - 10,000 shares per keyset × ~100 bytes per proof = ~1MB per keyset
   - Even at 144 keysets/day (solo mining, 1 block/10min) = ~144MB/day total publication
   - Merkle trees could reduce verification to O(log n) per miner

5. **DLEQ proofs enable third-party verification** (Strong — NUT-12 spec):
   - Any party with the mint's public key can verify signatures offline
   - No mint cooperation needed for post-hoc verification
   - CDK already generates DLEQ for every blind signature

### Game-Theoretic Soundness — MODERATE-STRONG

6. **1-of-N detection for omission fraud** (Strong — probabilistic):
   - If mint omits fraction f of blind sigs, detection probability = 1-(1-p)^N
   - With N=100 miners checking and f=0.01: P(detection) = 63%
   - With automated verification (p→1 for active miners): P(detection) → 1 - (1-f)^N ≈ 1

7. **Iterated game creates rational cooperation** (Moderate — game theory):
   - Miners have ongoing relationship with mint (future keysets)
   - Catching fraud NOW protects future earnings
   - "Shadow of the future" sustains cooperation (Axelrod 1984)
   - Breaks down only for departing miners — mitigated by tokens still in melt window

8. **Automated verification eliminates human effort** (Strong — technical):
   - `ehash-cli` can verify at startup without miner decision
   - Transforms "will miners bother?" → "will miners update software?"
   - Analogous to Bitcoin full node block verification

9. **Post-expiry reveal has bounded privacy cost** (Moderate — architectural):
   - Reveals hpub → mining activity link for that epoch only
   - hpubs are disposable 33-byte keys (can rotate per keyset)
   - ShareReports contain no external identity (no IP, no LN node ID)
   - Worse case: mint learns "anonymous miner X contributed Y shares during epoch Z"
   - With hpub rotation: links to a dead pseudonym

10. **Forfeiture model strengthens audit** (Strong — unique to ehash):
    - callebtc's scheme: outstanding balance shrinks over 24 months
    - ehash: outstanding balance goes to ZERO at expiry (by definition)
    - "Fully cleared epoch" = the simplest audit state (any non-zero balance = anomaly)

### Supporting Context

11. **Vitalik's analysis validates the "one checker breaks everything" principle** (Moderate):
    - Merkle sum tree analysis shows cheating requires excluding entire cohorts
    - The more users check, the less a cheater can hide
    - Coordinated simultaneous proofs mitigate collateral dual-use

12. **Lightning watchtower analogy** (Moderate):
    - Same "detect and prove fraud" pattern
    - Deterrence through uncertainty (mint can't know who checks)
    - No trust required for the verification itself

## Evidence Against

### Game Theory Weaknesses

13. **Free-rider problem for aggregate fraud (Type B)** (Moderate — game theory):
    - Detecting fake burn proofs requires MULTIPLE miners revealing
    - No individual has sufficient incentive for this coordination
    - Mitigated by: forfeiture model (expected outstanding = 0 makes single-miner proof possible)

14. **Finite-horizon backward induction** (Weak — edge case):
    - Departing miners revert to "don't reveal" strategy
    - Mitigated by: tokens still in melt window create immediate exposure

### Privacy Concerns

15. **Fraud proof reveals (x, C) pair** (Weak — bounded exposure):
    - Proving fraud requires revealing the token `(x, C)` and its DLEQ proof
    - This proves the mint signed a token it didn't list — but does NOT reveal the miner's hpub
    - The mint cannot reverse-link `C_` → hpub without the blinding factor `r` (never shared)
    - Mint only publishes `C_` values (blinded), not locking scripts or identity data
    - **Conclusion**: Privacy is structurally preserved by the blind signature scheme itself

### Mint's Cheating Budget

16. **Undetectable theft within forfeiture margin** (Strong — structural):
    - Mint can inflate burn proofs by the expected forfeiture amount
    - If 5-10% of tokens historically expire unredeemed → mint can steal 5-10% per keyset
    - callebtc explicitly acknowledges: "can only artificially inflate... up to its best guess for ecash that was lost or forgotten"
    - In ehash, forfeiture is EXPECTED (spec calls it "secondary revenue stream") = large cover

17. **Unprovable Lightning theft** (Moderate — acknowledged by scheme author):
    - Mint accepts burn proof, records it, but never routes LN payment
    - PoL report looks clean. Miner got stiffed.
    - No public proof mechanism exists for LN payment non-delivery
    - Partially mitigated by: fraud proofs (mint signs commitment to pay invoice)

### Structural Attacks

18. **Sybil manufacturing** (Moderate — architectural):
    - Mint controls JDC, which generates ShareReports
    - Can create fake hpubs, issue tokens to them, "verify" those tokens publicly
    - No on-chain proof that a hpub corresponds to real hashrate
    - Mitigated by: share hashes are PoW solutions verifiable against difficulty target

19. **Publication refusal** (Weak — behavioral):
    - Mint that never publishes keyset DB is implicitly admitting guilt
    - But has plausible deniability ("server crash", "data loss")
    - Mitigated by: hash pre-commitment at keyset creation (publish H(DB) upfront)

## Nuances & Caveats

### ehash's Architecture STRENGTHENS callebtc's PoL

| Property | Vanilla Cashu PoL | ehash PoL | Impact |
|----------|------------------|-----------|--------|
| Epoch length | Monthly | Per-block/per-payment | Faster detection, more frequent audit |
| Outstanding after expiry | Slowly shrinks over 24 months | Goes to zero (forfeiture) | Simplifies to closed-form check |
| Token recycling | Old→new epoch | Old→forfeited | No cross-epoch flows to track |
| Payout trigger | LN deposit (private) | Block found (public) / LN payment (preimage) | External anchor for liability amount |
| Orphan handling | N/A | Explicit bucketing + tracking | Additional audit trail |
| Ratio calculation | 1:1 (sats) | Deterministic formula from coinbase/total_ehash | Verifiable against on-chain data |

### Privacy Is Structural (No hpub Rotation Needed)

The blind signature scheme already separates identity from proof:
- **Mint publishes**: only `C_` values (blinded signatures). These contain ZERO identity information — blinding is the whole point.
- **Miner verifies**: checks their own `C_` is in the published list. No reveal needed (happy path).
- **Miner proves fraud**: reveals `(x, C)` + DLEQ proof. This proves the mint signed a token it omitted, but does NOT reveal the miner's hpub. The mint cannot reverse `C_` → hpub without the blinding factor `r`, which is never shared.
- **Locking scripts are NOT published**. The audit data is purely: `C_` values (issued) + spent secrets `x` (burned).

Therefore: post-expiry reveal is privacy-safe WITHOUT hpub rotation. The previous caveat about hpub rotation was incorrect.

### Distribution: Nostr + OpenTimestamps

- **Nostr** for broadcast: publish keyset audit DB (all `C_` values + spent secrets + lifecycle state) as Nostr events. Miners subscribe and verify. Decentralized distribution, no server dependency, censorship-resistant.
- **OpenTimestamps** on the DB hash at publication: proves the data existed at the claimed time. Cannot be retroactively modified. Miners verify the OTS proof independently against Bitcoin block headers.

This gives:
1. Decentralized, censorship-resistant data availability (Nostr)
2. Temporal commitment that can't be faked (OTS anchored in Bitcoin)
3. No reliance on mint infrastructure for audit data access

### The Correct Claim Formulation

**Too strong**: "100% cryptographically auditable"
**Correct**: "Cryptographic accountability with high detection probability for systematic fraud, bounded undetectable theft margin equal to the historical forfeiture rate, and no protection against individual LN payment censorship"

### Implementation Roadmap

1. **Phase 1** (trivial): Add `/v1/audit/keyset/{id}` endpoint returning all `C_` values + spent secrets + lifecycle state for expired keysets
2. **Phase 2**: On keyset expiry, automatically publish audit DB to Nostr relay(s) + generate OpenTimestamps proof
3. **Phase 3**: `ehash-cli verify-keysets` command that fetches published DBs from Nostr and checks inclusion of wallet's own `C_` values
4. **Phase 4**: Hash pre-commitment at keyset creation (publish H(future_audit_data) when keyset enters Active — prevents after-the-fact fabrication)
5. **Phase 5**: Bounty mechanism (fraction of forfeiture pool → first fraud prover)

## Suggested Follow-Up Theses

1. "The undetectable theft margin in ehash PoL is bounded to <5% given empirical melt-before-expiry rates of >95%"
2. "A hash pre-commitment scheme (publish H(keyset_DB) at rotation time) eliminates the publication-refusal attack"
3. "Automated ehash-cli verification with a bounty mechanism creates a Nash equilibrium at universal participation"
