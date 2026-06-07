---
title: "Money Transmission Exemptions and Defense Arguments for Ecash Mining Mints"
source: https://www.law.cornell.edu/cfr/text/31/1010.100 + https://coincenter.org/electronic-cash-decentralized-exchange-and-the-constitution/ + https://eur-lex.europa.eu/legal-content/EN/TXT/?uri=CELEX:32023R1114
type: article
tags: [money-transmission, exemptions, defenses, MiCA, EU, integral-services, closed-loop]
ingested: 2026-06-05
quality: 5
summary: "8 defense arguments: integral-to-services exemption, not accepting/transmitting (miners earn their own work), closed-loop prepaid, payment processor exemption, miner exemption extended, EU MiCA mining reward exemption, decentralization argument, privacy-preserving coexistence."
---

# Money Transmission Exemptions and Defense Arguments

## 31 CFR 1010.100 — Key Exemptions

### Payment Processor Exemption
Entities that "act as a payment processor to facilitate the purchase of, or payment of a bill for, a good or service through a clearance and settlement system by agreement with the creditor or seller" are NOT money transmitters.

### Goods/Services Integration Exemption (Strongest for ehash)
Entities that "accept and transmit funds only integral to the sale of goods or the provision of services, other than money transmission services" are exempt.

### Prepaid Access / Closed-Loop
Properly structured closed-loop prepaid access (usable only within one system/limited merchant network) receives separate, lighter treatment.

## The 8 Defense Arguments for ehash

### 1. "Not Accepting and Transmitting" (Structural)
Money transmission requires accepting value "from one person" and transmitting "to another person." In ehash, miners perform computational work and earn tokens — the mint creates new value in exchange for services rendered, not transmitting value between third parties. No party "sends" value through the mint to another party.

### 2. "Integral to the Sale of Goods/Services" (Strongest)
Mining IS a service (IRS treats mining income as taxable). ehash tokens are compensation integral to the mining service relationship. FinCEN 2019 guidance Section 5.4 explicitly says pool distributions are "integral to the provision of services" and NOT money transmission.

### 3. "Payment Processor" Exemption
The mint facilitates payment from the pool/coinbase to the miner for services rendered. Under the payment processor exemption, entities facilitating payment for goods/services are exempt.

### 4. "Closed Loop" / Prepaid Access
If tokens can ONLY be redeemed back to the issuing mint (not transferred on secondary markets), the closed-loop argument has force. However, Cashu tokens are bearer instruments that CAN be sent to others — weakening this defense.

### 5. "Miner Exemption Extended" / Wages
FinCEN says miners mining for themselves are "users" not MSBs (FIN-2014-R001). NY BitLicense explicitly exempts "mining alone." If mining is exempt, issuing tokens representing mining shares is arguably derivative of that exempt activity.

### 6. EU MiCA Comparison
MiCA Recital 22: "no requirements of this Regulation should apply to offers to the public of crypto-assets...that are automatically created as a reward for the maintenance of a distributed ledger or the validation of transactions." MiCA explicitly exempts mining rewards from white-paper/notification requirements and does NOT require mining pools to register as CASPs.

### 7. Decentralization Argument
MiCA: services "provided in a fully decentralised manner without any intermediary" fall outside regulatory scope. If the ehash protocol can operate without a single controlling administrator, no single entity meets the MSB definition.

### 8. Privacy-Preserving Coexistence
Coin Center argues ecash can coexist with AML by regulating integration points (on/off-ramps) rather than requiring transaction-level surveillance. The mint's blind signatures don't prevent compliance — AML obligations can attach at the redemption/melt boundary (where tokens convert back to Bitcoin/Lightning).

## Counter-Arguments (Why These May Fail)

- The **administrator definition** is broad: ehash issues tokens AND redeems them → fits "administrator" literally
- The **integral-to-services** exemption was written for pool operators distributing the SAME CVC they mined (Bitcoin) — ehash issues a SEPARATE token
- **Closed-loop** weakens if `ehash send` enables P2P transfers
- The **Tornado Cash precedent** (Roman Storm) suggests courts may not require custody as a necessary element of money transmission
- **No published legal analysis** exists for the exact "mining-pool-issues-ecash" pattern — this is genuinely novel territory
