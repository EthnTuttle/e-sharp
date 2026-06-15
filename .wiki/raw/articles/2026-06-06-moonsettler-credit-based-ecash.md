---
title: "Bitcoin denominated ecash without custodial risk"
source: https://gist.github.com/moonsettler/42b588fa97a1da3ac0adea0dd16dadf2
type: article
author: moonsettler
tags: [ecash, credit-based, non-custodial, prior-art, 2-of-2-multisig, settlement]
summary: "Prior art proposing credit-based ecash where spent tokens represent user liability to mint rather than IOUs, using 2-of-2 multisig escrow with monthly settlement cycles."
ingested: 2026-06-06
confidence: high
---

# Bitcoin denominated ecash without custodial risk

## Overview

Proposes credit-based ecash where "spent ecash notes represent the User's liability towards the Mint" rather than the traditional IOU model. This inverts the trust relationship: instead of the mint owing the user, the user accumulates liability that is settled periodically.

## Key Design Elements

- **Inverted trust model**: Spent tokens = user's liability to mint (not mint's liability to user)
- **2-of-2 multisig escrow**: Funds held in escrow with pre-signed arbitration transactions for dispute resolution
- **Monthly settlement cycle**: Users return unspent tokens and settle variance via Lightning
- **Privacy preserved**: Mint cannot learn individual spending patterns because users always return full balance amounts
- **SIGHASH SINGLE|ANYONECANPAY**: Used for flexible fee-rate negotiation in settlement transactions

## Relationship to Spillman Channel Approach

This gist is explicitly credited by Luke Childs as prior art that "helped connect the dots" for his Spillman channel proposal. Both share:
- The goal of removing persistent custody from ecash mints
- Monthly settlement/renewal cycles
- 2-of-2 multisig as the trust anchor

The key difference: moonsettler's approach uses a liability/credit model with periodic settlement, while Childs' approach uses Spillman unidirectional channels with incremental state updates and MuSig2 key-path spends.

## See Also

- [[spillman-ecash-non-custodial-protocol]] — the successor proposal building on this work
- [[ecash-mint-dos-threat-model]] — mint security context
