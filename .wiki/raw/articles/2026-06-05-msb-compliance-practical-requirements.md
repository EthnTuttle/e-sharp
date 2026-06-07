---
title: "MSB Compliance: Practical Requirements and Costs for Crypto Startups"
source: https://coincenter.org/education/policy-and-regulation/money-transmission/ + https://www.irs.gov/businesses/small-businesses-self-employed/money-services-business-msb-information-center + https://www.dfs.ny.gov/virtual_currency_businesses
type: article
tags: [MSB, compliance, FinCEN, BitLicense, costs, registration, AML]
ingested: 2026-06-05
quality: 5
summary: "Federal MSB registration is trivial (Form 107, free, 180 days). State licensing is the killer ($500K+ bonds, 50 jurisdictions, seven-figure costs). Criminal liability under 18 USC 1960 requires no intent. Practical options for startups."
---

# MSB Compliance: Practical Requirements and Costs

## Federal Registration (FinCEN)

- **Form**: FinCEN Form 107, filed electronically via BSA E-Filing System
- **Deadline**: Within 180 days of establishment
- **Renewal**: Every 2 calendar years (by December 31)
- **Cost**: No registration fee mentioned in guidance
- **Requirements after registration**:
  - Designate compliance officer
  - Written AML policies/internal controls
  - Staff training program
  - Independent program reviews (audits)
  - SAR filing (Form 111) for suspicious transactions $2,000+
  - CTR filing (Form 112) for cash transactions exceeding $10,000/person/day

**Money transmitters have NO dollar threshold** — any amount of transmission makes you an MSB (unlike other MSB categories with $1,000/day limits).

## State Licensing (The Killer)

- **Surety bonds**: Minimum $500,000 (NY BitLicense); varies by state (~2% annual renewal)
- **Capitalization**: Six-figure minimum per state
- **Total compliance cost**: Approaching seven figures annually for nationwide operation
- **Application requirements**: 15-year employment/litigation history, fingerprints, audited financials, personal records of all control persons (directors, officers, 10%+ shareholders)
- **Jurisdictions**: ~47 states require separate licensing (only 3 states lack regimes)
- **Processing time**: Months to years per state
- **Practical reality**: "At least ten bitcoin companies announced they were stopping all business in New York State" after BitLicense implementation (2015)

### NY BitLicense Specifics
- 5 regulated activities: receiving/transmitting, custodying, buying/selling, exchanging, controlling/administering/issuing VC
- **Mining exemption**: "In itself, Virtual Currency mining does not require a BitLicense"
- Alternative: NY limited purpose trust company charter (Paxos, Gemini route)
- Minimum $500,000 surety bond

## Criminal Exposure: 18 USC 1960

- **Penalty**: Up to 5 years imprisonment + fines + forfeiture
- **General intent crime**: NO knowledge/criminal intent requirement (Patriot Act amendment)
- **"Almost unfettered prosecutorial discretion"** (DOJ characterization)
- Three triggers: (1) state licensing failures, (2) federal registration failures, (3) transmitting criminal proceeds
- **"On behalf of the public"** is the key qualifier — private/internal transfers may not qualify

## Practical Options for ehash

### Option A: Register Proactively with FinCEN
- Cost: Effectively free (Form 107)
- Benefit: Shows good faith, creates defense against 18 USC 1960 prosecution
- Downside: Triggers AML/SAR obligations

### Option B: Get Formal Legal Opinion Letter
- Cost: $10K-50K from qualified crypto counsel
- Benefit: Establishes good faith defense even if ultimately wrong
- Enables operating while legal question remains ambiguous
- Industry standard approach for gray-area crypto businesses

### Option C: Wyoming / Sandbox Jurisdiction
- Wyoming explicitly exempted virtual currency from money transmission (HB 74, 2019)
- 6 states offer regulatory sandbox frameworks: Arizona, Florida, Nevada, Utah, West Virginia, Wyoming
- Incorporate in friendly jurisdiction, limit initial operations geographically

### Option D: Limit Features to Strengthen Defenses
- Disable `ehash send` (P2P transfers) initially → strengthens closed-loop argument
- Require melt only to the miner's own Lightning wallet → strengthens "own benefit" argument
- Avoid secondary market facilitation → avoids "exchanger" classification

## Real-World Enforcement Context

- **Coinbase**: $50M NY DFS penalty (2023) for AML violations (100K unprocessed alerts)
- **BitMEX**: $10M fine + 6 months home detention for BSA violations
- **Tornado Cash (Roman Storm)**: Criminal charges pending despite protocol being non-custodial
- **"Great Bitcoin Exodus"** (2015): Companies fled NY rather than comply with BitLicense
- **River, Strike**: Hold MTLs in 44+ states (seven-figure ongoing compliance spend)

## 2025 Political Climate

- Trump 2025 executive order promotes "digital asset leadership"
- Regulatory shift potentially favorable to crypto innovation
- But FinCEN guidance and BSA statute remain unchanged
- Criminal liability under 1960 persists regardless of administration
