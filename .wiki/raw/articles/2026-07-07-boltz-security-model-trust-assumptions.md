---
title: "Boltz Security Model & Trust Assumptions"
source: https://api.docs.boltz.exchange/dont-trust-verify
type: article
tags: [boltz, security, trust-model, non-custodial, verification, limitations]
ingested: 2026-07-07
confidence: high
summary: "Security model analysis of Boltz.exchange — non-custodial guarantees via HTLC enforcement, client-side verification requirements, counterparty risks (API availability, fee accuracy), production bug history (race conditions, double-spend, timing attacks), and fundamental limitations of swap-based liquidity management."
---

# Boltz Security Model & Trust Assumptions

## Non-Custodial Guarantee

Boltz swaps are **non-custodial** — users retain ultimate control via cryptographic script enforcement:
- Funds locked in HTLCs with user-controlled refund paths
- Preimage revelation enables atomic claims
- Timelock expiry enables trustless refunds regardless of Boltz availability
- No point during the swap where only Boltz can access funds without user cooperation

## Client-Side Verification ("Don't Trust, Verify")

Users/integrators MUST independently verify:

| What to Verify | How |
|---------------|-----|
| Lockup addresses | Reconstruct HTLC from parameters, derive Taproot address, compare |
| Lightning invoices | Decode to confirm matching preimage hash and correct amount |
| EVM contracts | Compare bytecode against verified versions (prevent malicious swaps) |
| Swap amounts | Calculate expected outputs accounting for fees independently |

**SDK mandate**: Direct API integration discouraged — must use official SDKs (Boltz Client, Breez SDK) to prevent fund loss from verification bugs.

## Counterparty Risks (What CAN Go Wrong)

Even with non-custodial design, Boltz as counterparty introduces risks:

### Availability Risk
- Boltz API/nodes go offline → cannot initiate new swaps
- Mitigation: script-path refund still works after timelock
- Impact: stuck liquidity during outage (up to 7 days worst case)

### Fee Accuracy Risk
- Boltz provides fee estimates that may be incorrect
- Too-low fees → unconfirmed transactions, delayed swaps
- Mitigation: use self-hosted or third-party blockchain infrastructure (Mempool.space, Blockstream)

### Timing Attacks
- Clock drift between user and Boltz could exploit timelock boundaries
- CLTV expiry windows must account for block time variance
- Invoice expiry set to 50% of swap expiry as safety margin

### Griefing Attacks
- Boltz could refuse to cooperatively sign refunds (forces timelock wait)
- Not profitable for Boltz (loses reputation, doesn't gain funds)
- Mitigation: Taproot cooperative refund is convenience, not security requirement

## Production Bug History (from Changelog)

Real vulnerabilities discovered and fixed in production:

| Bug Category | Example | Impact |
|-------------|---------|--------|
| **Race conditions** | Double-spend during state transitions | Potential fund loss |
| **State management** | "Submarine going back in time" | Incorrect swap progression |
| **Asset confusion** | Wrong asset sent in chain swaps | Funds locked in wrong chain |
| **EVM double lockups** | Duplicate lockup transactions on EVM chains | Excess funds locked |
| **Timing issues** | Premature claim attempts, expired invoices | Failed swaps |

## Fundamental Limitations of Swap-Based Liquidity

### Swaps Are Workarounds, Not Solutions
- Lightning's liquidity problem is structural (channels are bounded)
- Swaps move liquidity between layers — they don't create new capacity
- Ongoing management required: thresholds, budgets, monitoring
- Each swap has fee overhead (0.1-0.5% + miner fees)

### On-Chain Footprint
- Every swap touches the base layer (lockup + claim = 2 transactions minimum)
- High-fee environments make swaps expensive (except via Liquid)
- Bitcoin mainnet 0-conf disabled → minimum 10-minute confirmation wait

### Liquidity Fragmentation
- Funds split across Lightning, Liquid, mainchain wallets
- Triangle rebalancing requires managing three balance pools
- Automated systems help but add operational complexity

### Centralization Concerns
- Boltz is a single counterparty (even if non-custodial)
- Service disruption affects all users simultaneously
- No decentralized swap marketplace (yet) — PeerSwap exists but limited
- Concentration risk if Boltz handles majority of swap volume

### Privacy Leakage (Non-Cooperative Path)
- Script-path claims reveal HTLC structure on-chain
- Preimage visible in both Lightning payment and on-chain claim
- Correlation possible between Lightning payment and on-chain transaction
- Cooperative path (Taproot) mitigates but only when Boltz cooperates

## Comparison: Swap vs Alternative Liquidity Solutions

| Approach | Trust Model | On-Chain Cost | Automation | Ongoing Fees |
|----------|------------|---------------|------------|--------------|
| **Boltz swaps** | Non-custodial (HTLC) | 2 txns/swap | Yes (autoswap) | 0.1-0.5%/swap |
| **Splicing** | Trustless (channel op) | 1 txn | Partial (Phoenix) | Miner fee only |
| **LSP/JIT** | Varies (trust LSP) | 0-1 txn | Yes | Setup fee + routing |
| **PeerSwap** | P2P trustless | 1 txn | Manual | Miner fee only |
| **Loop** | Semi-custodial (LL) | 2 txns/swap | Yes | 0.5-1% |

## Recommendations for Integrators

1. **Always use SDKs** — never raw API integration
2. **Self-host blockchain nodes** — don't rely solely on Boltz for chain data
3. **Set conservative budgets** — autoswap can drain funds via fees during volatility
4. **Monitor swap success rates** — persistent failures indicate routing/capacity problems
5. **Have manual fallback** — if autoswap fails, refund paths work but require intervention
6. **Prefer Liquid** — dramatically lower costs, faster confirmation, 0-conf available

## See Also
- Boltz swap lifecycle protocol
- Boltz Taproot architecture
- Lightning channel capacity sizing (existing wiki)
- LSP landscape and market (existing wiki)
