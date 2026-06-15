---
title: "MuSig2 Security Analysis: Nonce Management and Concurrent Session Risks"
source: https://medium.com/blockstream/musig2-simple-two-round-schnorr-multisignatures-bf9582e99295
type: article
author: Blockstream (Jonas Nick, Tim Ruffing)
tags: [MuSig2, security, nonce-reuse, concurrent-sessions, BIP-327, cryptography]
summary: "Critical security analysis of MuSig2 nonce management: catastrophic nonce reuse extracts secret keys, concurrent session attacks (Drijvers et al.) enable forgery, and stateful operation is mandatory."
ingested: 2026-06-06
confidence: high
---

# MuSig2 Security: Nonce Management and Concurrent Session Risks

## Critical Vulnerabilities

### 1. Catastrophic Nonce Reuse

From BIP-327: "The Sign algorithm must NOT be executed twice with the same secnonce. Otherwise, it is possible to extract the secret signing key from the two partial signatures."

If a signing session "gets saved to disk, backed up, then later restored and completed twice," the result is two signatures with the same nonce — complete key extraction.

### 2. Concurrent Session Attack (Drijvers et al.)

"An attacker opens many sessions with a victim signer and is able to obtain a signature on a message that the victim did not intend to sign."

Directly applicable to a mint running many concurrent user sessions simultaneously.

### 3. Deterministic Nonces Forbidden

BIP-327: "the values k1 and k2 must not be derived deterministically from the session parameters because otherwise active adversaries can trick the victim into reusing a nonce."

A mint cannot simplify nonce generation — must use secure random generation for every session.

### 4. Stateful Operation Required

"MuSig2 signers are stateful in the sense that they first generate secnonce and then need to store it until they receive the other signers' pubnonces or the aggnonce."

Crash recovery during signing is dangerous — stale nonce state risks reuse.

## Implications for Spillman Ecash Mints

A mint handling hundreds of concurrent users must:
- Never reuse a secnonce across sessions
- Never derive nonces deterministically
- Maintain perfect state isolation between concurrent sessions
- Handle crash recovery without replaying nonces
- Defend against concurrent session attacks from malicious users

### Generalized Birthday Attack

BIP-327 identifies that if a signer (the mint) signs with multiple tweaked keys, a generalized birthday attack enables forgery. A mint managing N user channels with N different key configurations could be vulnerable.

### Mitigation: MuSig-DN

MuSig-DN eliminates session attacks but is "significantly more complex to implement." Luke Childs' proposal does not specify which variant to use.

## Defenses Available

- **Dual-nonce mechanism**: "If any signer changes any of their nonces, every other signer will use a different, random linear combination of their two nonces"
- **PartialSigVerify**: Enables identifiable aborts — honest signers can identify who is disrupting the protocol
- **Session isolation**: Each channel operation must maintain completely independent nonce state

## See Also

- [[spillman-ecash-non-custodial-protocol]] — protocol relying on MuSig2
- [[spillman-ecash-security-analysis]] — broader security assessment
