---
title: "ehash Regulatory Classification: Money Transmission Analysis"
type: concept
tags: [regulatory, FinCEN, money-transmission, MSB, compliance, legal]
created: 2026-06-05
updated: 2026-06-05
confidence: medium
sources:
  - 2026-06-05-fincen-2019-cvc-guidance-mining
  - 2026-06-05-money-transmission-exemptions-defenses
  - 2026-06-05-msb-compliance-practical-requirements
  - 2026-06-05-tornado-cash-precedent-and-mixer-rule
---

# ehash Regulatory Classification: Money Transmission Analysis

The central question: does operating an ecash mint that issues tokens to miners for shares, redeemable via Lightning, constitute money transmission?

## The Administrator Problem

FinCEN defines an **administrator** as "a person engaged as a business in issuing (putting into circulation) a virtual currency, and who has the authority to redeem (to withdraw from circulation) such virtual currency." Administrators ARE money transmitters.

ehash-mint:
1. **Issues** ehash tokens (puts into circulation) ✓
2. **Has authority to redeem** them (melt = withdraw from circulation) ✓

This fits the administrator definition **literally**.

## The Mining Pool Defense

FinCEN 2019 guidance Section 5.4 explicitly states:

> When the leader of the pool... transfer CVC to the pool members... to distribute the amount earned, this distribution does not qualify as money transmission under the BSA, as these transfers are **integral to the provision of services**.

**The critical distinction**: This exemption covers distributing the **same CVC that was mined** (Bitcoin). ehash issues a **separate token** — not Bitcoin — which complicates the analogy.

## Strongest Defense: "Integral to Services"

31 CFR 1010.100 exempts entities that "accept and transmit funds only integral to the sale of goods or the provision of services, other than money transmission services."

**The argument**: Mining IS a service. ehash tokens are the compensation mechanism for that service. The token issuance is integral to the mining service relationship, not a standalone money transmission business.

**Why it might work**: The substance matches FinCEN's pool exemption (compensating miners for work). The form differs (separate token vs direct Bitcoin distribution).

## Risk Assessment

| Factor | Risk Level | Notes |
|--------|-----------|-------|
| Administrator definition fit | High | Literally matches "issue + redeem" |
| Integral-to-services defense | Medium-Strong | Substantively similar to exempted pool distributions |
| P2P token transfers (`ehash send`) | Elevates risk | Makes tokens look like general-purpose CVC, not service compensation |
| Tornado Cash precedent | Uncertain | Custody may no longer be the bright-line test |
| Mixer rule exposure | Low-Medium | "Swapping" definition is broad but ehash isn't a mixer |
| Criminal liability (18 USC 1960) | Severe if wrong | General intent crime, no knowledge requirement |

## The Custody Paradox

ehash IS custodial (the mint holds Lightning liquidity backing tokens). Paradoxically, this is **simpler** than the Tornado Cash situation:
- Tornado Cash was non-custodial, yet developers were charged
- ehash's custodial nature means the regulatory hooks are clear
- The question isn't WHETHER regulation applies, but WHICH classification fits

## Practical Mitigation Strategy

### Phase 1 (Pre-Launch)
1. **Formal legal opinion letter** ($10-50K) establishing good faith interpretation
2. **Proactive FinCEN registration** (Form 107, free) — shows good faith
3. **Basic AML program** at melt boundary (compliance officer, written policies)
4. **Limit P2P transfers** initially — strengthens closed-loop/integral-to-services argument

### Phase 2 (If Classified as MSB)
- State licensing in friendly jurisdictions first (Wyoming, Texas)
- Implement NUT-21/22 authentication for rate limiting (satisfies "know your customer" at melt)
- SAR filing for suspicious melt patterns (>$2,000 threshold)

### Phase 3 (Architecture for Defensibility)
- Melt only to miner's own wallet (not third-party payments) → "own benefit" argument
- No secondary market facilitation → avoids "exchanger" classification
- Transparent keyset accounting → enables audit if required
- AML at melt boundary only (preserve internal privacy via blind signatures)

## Key Unknowns

1. **No published legal analysis** exists for the exact "mining-pool-issues-ecash" pattern
2. The Tornado Cash case may change the custody bright-line test
3. 2025 political climate (Trump executive order) may ease enforcement but doesn't change statute
4. EU MiCA explicitly exempts mining rewards — US may follow or diverge

## See Also

- [[ecash-mint-dos-threat-model]] — security requirements regardless of classification
- [[cashu-blind-authentication]] — NUT-22 BATs could serve compliance purposes
- [[mining-pool-payout-attacks-and-risks]] — securities risk from tokenization
