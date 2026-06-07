---
title: "Ecash TIDES Using Cashu and Stratum V2 — Delving Bitcoin Proposal"
source: "https://delvingbitcoin.org/t/ecash-tides-using-cashu-and-stratum-v2/870"
type: articles
ingested: 2026-06-05
tags: [ecash, TIDES, cashu, stratum-v2, share-tokenization, BDHKE, difficulty-tranches, ehash, hashpool]
summary: "The canonical design document proposing 'eHash' tokens: Cashu ecash issued via BDHKE where difficulty targets become denomination values in keysets. Defines the share tokenization architecture that both hashpool and ehash implement. Covers issuance, multi-payout tension, swap-based redemption, and secondary market via NUT-11."
credibility: high
---

# Ecash TIDES Using Cashu and Stratum V2

> The foundational proposal posted on Delving Bitcoin that defines how mining shares can be represented as Cashu ecash tokens. This is the design document that spawned both the hashpool and ehash projects.

## Core Concept: eHash Tokens

- Mining shares represented as **Cashu ecash tokens** issued via Blind Diffie-Hellman Key Exchange (BDHKE)
- **Difficulty targets as denominations**: instead of satoshi amounts, keyset denominations represent difficulty levels
  - A share at difficulty 1024 → token with denomination "1024"
  - Keyset public keys are difficulty-keyed, not sat-keyed
- Token issuance flow:
  1. Miner finds valid share at assigned difficulty target
  2. Miner generates blinded message
  3. Pool signs with the difficulty-keyed public key for that target
  4. Miner unblinds → holds ecash token as cryptographic proof of contribution

## Multi-Payout Tension

- **TIDES property**: shares are rewarded across multiple blocks (average 8 payouts per share in OCEAN's N=8D window)
- **Ecash property**: tokens are single-spend (standard Cashu token can only be redeemed once)
- **Tension**: a share that should receive 8 payouts cannot be a single-spend token redeemed once

### Resolution: Swap-Based Redemption

- After each block is found, the pool publishes the full `share_log` with associated blinded signatures
- Token holders present their tokens for **swap** (not burn):
  - Input: difficulty-weighted share token(s)
  - Output: (a) proportional BTC-backed ecash for this block's reward + (b) replacement share token(s) for remaining eligibility in the window
- This continues until the share exits the TIDES window (after ~8 blocks on average)
- Alternative: one-shot redemption at any point (forfeiting remaining window eligibility) for immediate liquidity

## Secondary Market

- Tokens are **bearer instruments** — whoever holds the token holds the mining share claim
- **NUT-11 atomic swaps** enable trustless exchange of share tokens before maturation
- Creates a **share derivatives market**:
  - Miners can sell future block reward claims for immediate liquidity
  - Speculators can buy share tokens betting on above-average block rewards (fee spikes)
  - Market price of share tokens reflects expected remaining TIDES window value

## Architecture Components

- **Pool (Mint)**: Cashu mint with difficulty-keyed keysets; validates Sv2 shares and issues ecash
- **Miner (Wallet)**: Cashu wallet holding share tokens; can hold, trade, or redeem
- **Share Log**: published after each block; maps blinded signatures to window positions
- **Swap Endpoint**: converts share tokens → (reward ecash + replacement tokens) per block

## Difficulty Tranches

- Multiple keysets active simultaneously, one per difficulty tier
- Allows miners of different hashrates to receive appropriately-weighted tokens
- Keyset rotation at epoch boundaries (block events or time-based)
- Each keyset = one "mining epoch" with unique currency semantics

## Unresolved Design Questions (from discussion)

1. How to handle the multi-payout / single-spend tension efficiently at scale
2. Whether swap-based redemption introduces unacceptable latency vs block-time
3. Privacy implications of the share log (public log vs private redemption)
4. How to price replacement tokens when difficulty adjusts mid-window
5. Whether NUT-11 swap market creates new attack vectors (e.g., buying claims on lucky blocks after the fact)

## Relationship to hashpool and ehash

- **hashpool** (vnprc): implements the block-triggered epoch model with accumulating melt quotes
- **ehash**: implements difficulty-tranche keysets, Sv2 share validation, Lightning melt flow
- Both derive directly from this proposal; they differ in settlement mechanics:
  - hashpool: coinbase-direct settlement + accumulating quotes
  - ehash: Lightning melt via LDK + keyset lifecycle state machine

## Sources

- https://delvingbitcoin.org/t/ecash-tides-using-cashu-and-stratum-v2/870
