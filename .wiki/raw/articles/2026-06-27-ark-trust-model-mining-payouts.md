---
title: "Ark Trust Model and Mining Payout Tradeoffs"
source: https://docs.arkadeos.com/learn/core-concepts/security-and-trust-model
type: article
tags: [ark, trust-model, mining, payouts, tradeoffs, comparison, lightning]
summary: "Analysis of Ark/Bark vs Lightning for mining ecash payout use case. Ark eliminates inbound liquidity and routing failures but introduces VTXO expiry liveness, single-ASP dependency, and 18-day mainnet maturity. Recommended architecture: mint holds VTXOs (always online), miners hold ecash (no expiry)."
credibility: high
ingested: 2026-06-27
---

# Ark Trust Model and Mining Payout Tradeoffs

## Trust Properties

| Property | Trustless? | Mechanism |
|----------|-----------|-----------|
| ASP cannot steal (before expiry) | Yes | 2-of-2 multisig; user key required |
| Unilateral exit without ASP | Yes | Pre-signed exit path (24h CSV) |
| ASP cannot reverse settled rounds | Yes | On-chain finality |
| ASP will include you in rounds | No | ASP can censor |
| OOR won't be double-spent | No | Collusion possible before settlement |
| Funds safe if offline >30 days | No | ASP sweeps expired VTXOs |

## Comparison: Ark vs Lightning for Mining Payouts

| Dimension | Ark/Bark | Lightning | Winner |
|-----------|----------|-----------|--------|
| Recipient onboarding | Zero (just address) | Channel + inbound liquidity | Ark |
| Payment reliability | ~100% (same-ASP) | ~85-95% (routing failures) | Ark |
| Latency | OOR: instant; Round: 1-2hr | Sub-second | Lightning |
| Fee (same ASP) | 0% | ~0.0026%/hop + base | Ark |
| Batch efficiency | Native (1 on-chain TX/round) | Individual payments | Ark |
| Minimum payment | 1 sat (sub-dust preserved) | ~294-546 sats (below = lost) | Ark |
| Recipient online? | No | Yes | Ark |
| Proof of Reserves | Trivial (VTXO self-spend) | Not provable | Ark |
| Maturity | 18 days mainnet | 7+ years | Lightning |
| Resilience | Single ASP | Mesh network | Lightning |
| Capital efficiency | 3-10x more locked | Lower requirement | Lightning |
| Self-hosting | Not production-ready | Mature (LDK, CLN, LND) | Lightning |
| Ecosystem/wallets | ~7 wallets | Hundreds | Lightning |

## Why Ark Fits Mining Payouts

1. **No per-miner inbound liquidity** — Lightning requires channel capacity toward each miner
2. **No routing failures** — same-ASP transfers always succeed
3. **Natural batching** — rounds batch all payouts into one on-chain TX
4. **Zero-cost intra-ASP** — 0% fee for mint→miner
5. **Offline receive** — miners don't need online wallets
6. **Sub-dust preservation** — small shares preserved, not trimmed
7. **PoR** — VTXO self-spends trivially prove solvency

## Why Ark is Risky

1. **18 days mainnet** — two critical vulns found June 13 (nonce reuse + inverted HTLC expiry, fixed v0.2.5)
2. **Single point of failure** — one ASP down = no Ark transactions
3. **Capital inefficiency** — ASP locks 3-10x more capital
4. **No self-hosted production** — only Second's managed ASP is prod-ready
5. **VTXO expiry** — mint must refresh within 30 days or ASP sweeps reserves
6. **Small VTXO exit cost** — during fee spikes, unilateral exit uneconomical for dust
7. **Ecosystem lock-in** — if Second raises fees, migration is disruptive

## Failure Modes

| Failure | Impact | Mitigation |
|---------|--------|------------|
| ASP goes down | Round fails; no funds lost | Multi-ASP (future); LN fallback |
| Mint fails to refresh | ASP sweeps after 30 days | Auto-refresh at 3-day threshold; alerts |
| ASP censors mint | Cannot transact on Ark | Unilateral exit; multi-ASP |
| Mass exit fee spike | Small VTXOs uneconomical | Consolidate above-dust minimums |
| OOR double-spend | Receiver loses funds | Only accept from trusted; wait for round |
| Implementation bugs | Key extraction, theft | Small amounts; wait for audits |

## Recommended Architecture

```
[Miners] <--Sv2--> [Pool/ehash] <--ecash--> [Mint]
                                              |
                                         [VTXO reserves on ASP]
                                              |
                                 [Miner redeems ecash → VTXO or LN]
```

**Key insight:** Mint holds VTXOs (always online, handles refresh). Miners hold ecash tokens (NO expiry, NO liveness requirement). This eliminates Ark's primary UX concern.

## Timing Recommendation

- **Short-term (next 6 months):** Keep Lightning primary. Maturity gap too large.
- **Medium-term (6-12 months):** Begin integration via cdk-bark-payment-processor. Monitor: security audits, self-hosted server readiness, CTV progress, Second uptime track record.
- **Hybrid:** Run both rails. Lightning for existing users, Ark for new miners (zero onboarding).

## Existing Reference Work

- **cdk-bark-payment-processor** (thesimplekid): CDK gRPC backend using bark-wallet
- **Minerva Mint**: Ark-backed Cashu mint with PoR invariant
- **Hashpool** (vnprc): Mining shares as Cashu ecash (Bitcoin Optech #346)
- **Delving Bitcoin thread**: Erik De Smedt (Second CTO) proposes Ark for mining consolidation

## Second.tech Fee Tiers

| Operation | Fee |
|-----------|-----|
| Ark-to-Ark (same ASP) | 0% |
| Lightning send | 0.2-0.5% (min 20 sats) |
| Refresh within 2 days of expiry | 0% (free) |
| Refresh 2-7 days early | 0.2% |

Optimal: always refresh within 2-day window = zero ongoing cost.

## Scalability

- ~2.6M passive users per ASP (weekly refresh)
- ~370K active daily transactors
- Each round = 1 on-chain TX (~40k WU)
- Capital requirement: ~10 BTC for 10K users × 100K sats average

## Sources

- https://docs.arkadeos.com/learn/core-concepts/security-and-trust-model
- https://bitcoinops.org/en/newsletters/2023/05/31/
- https://bitcoinops.org/en/newsletters/2026/06/19/
- https://second.tech/pricing
- https://uncensoredtech.substack.com/p/2-vulnerabilities-in-bark-to-steal
- https://delvingbitcoin.org/t/scaling-noncustodial-mining-payouts-with-ctv/1753
- https://github.com/thesimplekid/cdk-bark-payment-procssor
- https://github.com/Z0rlord/minervamnt
