---
title: "Tornado Cash Precedent and Treasury Mixer Rule: Implications for Privacy-Preserving Ecash"
source: https://www.coincenter.org/analysis-the-disappointing-denial-of-tornado-devs-motion-to-dismiss/ + https://en.wikipedia.org/wiki/Tornado_Cash
type: article
tags: [tornado-cash, mixer-rule, privacy, sanctions, precedent, regulatory-risk]
ingested: 2026-06-05
quality: 4
summary: "Tornado Cash case suggests custody may no longer be bright-line test for money transmission. Fifth Circuit ruled smart contracts ≠ 'property' (sanctions lifted March 2025). Treasury mixer rule broadly defines mixing (splitting, rotating, swapping, delaying) — could theoretically catch ecash."
---

# Tornado Cash Precedent and Treasury Mixer Rule

## Roman Storm Case (Money Transmission Charges)

- Charged with conspiracy to conduct **unlicensed money transmission**, sanctions evasion, and money laundering
- Court **declined to definitively rule** that custody/control over user funds is a necessary element of money transmission
- Previously, FinCEN's 2019 guidance led industry to believe control over customer funds was the decisive factor
- Coin Center warns: "If control over customer funds isn't the determining factor... then what is?"
- Post-*Loper Bright* (2024): government interpretive guidance receives no binding deference from courts
- Trial scheduled July 2025; money transmission charges still pending despite sanctions being lifted

## Fifth Circuit Ruling (Nov 26, 2024)

- Ruled that immutable smart contracts do NOT qualify as "property" under IEEPA
- OFAC "lacked authority to sanction Tornado Cash software directly, as opposed to the rogue persons and entities who abuse it"
- **Sanctions lifted** (March 21, 2025): Treasury Department removed Tornado Cash from OFAC SDN list
- Key distinction: protocols/software are distinct from people who operate them

## Treasury Mixer Rule (Advancing 2025)

Uses Section 311 of USA PATRIOT Act "special measures" to designate CVC mixing as a "class of transactions of primary money laundering concern."

**Broad definition of mixing**: "splitting transfers, rotating wallets, swapping coins, and delaying transactions"

- Financial institutions must file SAR-like reports within 30 days of detecting mixer transactions
- Could theoretically catch privacy-preserving ecash protocols if regulators characterize token operations as "mixing"
- Cashu blind signature redemption involves: receiving tokens (splitting), issuing new tokens (swapping), potential time delay between issuance and redemption

## Implications for ehash

### Risks
1. If custody isn't the bright-line test, even non-custodial designs face money transmission risk
2. The mixer rule's broad "splitting, rotating, swapping" definition could characterize Cashu swap operations as mixing
3. Regulatory posture suggests: even if decentralized, if a protocol facilitates laundering at scale, regulators will pursue operators
4. Alexey Pertsev conviction (Netherlands, 5y 4m) shows EU also prosecutes privacy protocol developers

### Mitigations
1. ehash is custodial (mint holds backing) — paradoxically simpler than Tornado Cash's non-custodial ambiguity
2. The Fifth Circuit ruling protects the protocol itself; risk attaches to the operator
3. ehash's use case (mining payout) has legitimate economic purpose unlike Tornado Cash's general mixing
4. Implementing AML at the melt boundary (where ecash → Lightning) could satisfy regulators while preserving internal privacy
5. ehash tokens represent work performed, not deposited funds being mixed
