---
title: "Mining Pool Payout Methods Explained — D-Central Comprehensive Comparison"
source: "https://d-central.tech/mining-pool-payout-methods-explained/"
type: articles
ingested: 2026-06-05
tags: [payout-schemes, PPS, FPPS, PPLNS, fee-comparison, pool-economics, transaction-fees, post-halving]
summary: "Comprehensive 2026 comparison of all major pool payout methods with current fee tables, real earnings calculations, FPPS formula (24-48hr moving average), and post-halving fee economics. Documents how transaction fees rising from 4% to 8% of block value doubles the importance of fee-inclusive payout models."
credibility: medium
---

# Mining Pool Payout Methods — Comprehensive Comparison (2026)

> Practical reference covering all production payout schemes with current fee data, earnings math, and post-halving economic context.

## PPS (Pay-Per-Share)

- **Formula**: `Share Value = (Block Reward / Network Difficulty) × Share Difficulty`
- Deterministic payment per share; no block-finding required
- Pool absorbs ALL variance risk
- **Typical fees**: 2-4% (compensates operator risk)
- Pure PPS excludes transaction fees — miners get subsidy only

## FPPS (Full Pay-Per-Share)

- **Formula**: `Share Value = (Block Subsidy + Avg TX Fees) / Network Difficulty × Share Difficulty`
- Uses **24-48 hour moving average** of recent block fees to smooth volatility
- Pool retains excess when actual fees > average, absorbs loss when actual < average
- Some pools "quietly adjust their effective rate based on pool luck" during treasury stress
- **Typical fees**: 3-4% (highest — pool bears variance on both subsidy AND fees)

### FPPS Lag Problem

- During fee spikes (ordinals, halving events), FPPS moving average lags actual fees by 24-48hrs
- PPLNS/TIDES miners capture actual per-block fees → can earn 50-100% more during major spikes
- April 2024 halving: fees hit 75% of block value for 24hrs; FPPS pools massively underpaid

## PPS+ (PPS Plus)

- **Subsidy**: paid as PPS (deterministic)
- **Transaction fees**: distributed proportionally per block found (like PPLNS)
- Hybrid: miners get subsidy stability + actual fee upside
- **Typical fees**: 2-2.5%

## PPLNS (Pay-Per-Last-N-Shares)

- Reward only when pool finds a block
- Share eligible across multiple blocks (window-based)
- Miner bears variance but captures full upside (actual rewards per block)
- **Typical fees**: 0-2% (lowest — pool bears no variance)
- Window size (N) varies dramatically between pools:
  - Small N → more variance, faster convergence, hopping-vulnerable
  - Large N (TIDES N=8D) → low variance, slow ramp-up, hopping-proof

## Current Fee Table (2026)

| Pool | Model | Fee | Notes |
|------|-------|-----|-------|
| Foundry | FPPS | 0% | Keeps TX fees to compensate (effective ~2% hidden fee) |
| AntPool | FPPS / PPLNS | 4% / 0% | Choice of models |
| Braiins | FPPS / PPLNS | 2% / 0% | LN payouts available |
| Luxor | FPPS | 0-2% tiered | SOC 2 certified |
| OCEAN | TIDES | 2% / 1% DATUM | Non-custodial coinbase direct |
| F2Pool | PPS+ | 2.5% | |
| ViaBTC | PPS+ / PPLNS | 4% / 2% | |

## Post-Halving Economics

- Pre-halving (March 2024): fees = 1-2% of block value (~0.08 BTC/block)
- Halving day spike (April 2024): fees = 75% of block value (1,257 BTC/day in fees)
- Current (2026): fees = 5-10% of block value (~0.15 BTC/block average)
- 2028 projection: fees expected 15-25% of block value
- **Implication**: fee-inclusive model choice becomes 2-4x more economically significant each halving

## Risk/Fee Tradeoff

| Model | Miner Variance | Pool Risk | Fees | Who Benefits |
|-------|---------------|-----------|------|-------------|
| PPS | Zero (subsidy only) | Maximum | High | Risk-averse miners |
| FPPS | Zero (subsidy + fees) | Maximum+ | Highest | Risk-averse miners wanting fee income |
| PPS+ | Zero subsidy, variable fees | High (subsidy only) | Medium | Miners wanting fee upside |
| PPLNS | Full (matches pool luck) | Minimal | Lowest | Long-term miners, variance-tolerant |
| TIDES | Low (8-payout averaging) | None (non-custodial) | Low-Medium | Decentralization-focused miners |

## Real Earnings Comparison

At 200 TH/s:
- Monthly difference between 4% fee pool and 1% fee pool: ~$6/month ($72/year)
- At 2 PH/s scale: $720/year difference
- At 20 PH/s (small farm): $7,200/year — fee model choice becomes material

## Market Concentration (2026)

- Foundry + AntPool: >50% of network hashrate
- Top 5 pools: 65% → 72% since halving
- Hobby miners share: 30% → 10% since halving
- Pool selection now described as "as important as hardware choice"

## Sources

- https://d-central.tech/mining-pool-payout-methods-explained/
- Additional data: https://ecos.am/en/blog/bitcoin-post-halving-economics-20-month-analysis
- Pool data: https://millionminer.com/news/best-bitcoin-mining-pool-2026-comparison
