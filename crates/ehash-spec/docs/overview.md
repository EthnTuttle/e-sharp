# Overview

ehash is a system for issuing ecash tokens (Cashu protocol) for Bitcoin mining
shares using Stratum V2. Miners receive ehash tokens proportional to their
contributed proof-of-work, redeemable for sats when payouts occur.

The mint issues blind-signed tokens against validated shares. Tokens are
bearer instruments — whoever holds them can redeem them. No accounts, no
registration, no minimum withdrawal thresholds.

## Design Goals

- **Privacy**: Blind signatures (Cashu NUT-00) prevent the mint from
  correlating token issuance to redemption. No accounts, no KYC.
- **No minimum withdrawals**: Ecash efficiency allows single-sat payouts.
  Miners are never locked out of their earnings by pool-imposed thresholds.
- **Accountless mining**: No user database to compromise. Identity is a
  disposable keypair (hpub) embedded in the mining connection.
- **Vanilla pool compatibility**: Works with any Stratum V2 pool. The pool
  requires no modifications — all ehash logic lives in the JDC layer.
- **Dual-mode operation**: Pool mining (normal) routes work to a standard
  pool. Solo mining (fallback) connects directly to a template provider
  when the pool is unreachable.
- **Difficulty tranches**: Configurable bands partition the difficulty
  spectrum. Each tranche has its own Cashu unit (`ehash-t{i}`), base reward
  and redemption weight, enabling supply compression at higher tiers (fewer tokens per unit of
  high-difficulty work, but each token redeems for proportionally more).

## Trust Model

The ehash mint is **custodial**. It issues blind-signed tokens backed by
future or realized mining revenue. Miners trust the mint to:

1. Accurately credit shares (verifiable via share difficulty and Sv2 messages)
2. Honor token redemptions when keyset matures
3. Not inflate supply beyond collected revenue

Blind signatures provide **unlinkability**: the mint cannot correlate which
miner received which token at redemption time. The mint knows aggregate
issuance per keyset but cannot build per-miner spending profiles.

The trust boundary is intentionally narrow — a single operator runs the mint
and JDC. This maps to the existing pool operator trust model, but with
cryptographic privacy guarantees that traditional pools lack.

## System Architecture

```text
┌─────────┐    SV1     ┌────────────┐   SV2    ┌─────────┐    SV2    ┌──────┐
│  Miner  │ ────────── │ Translator │ ──────── │   JDC   │ ──────── │ Pool │
│ (ASIC)  │            │ (SV1→SV2)  │          │         │          │      │
└─────────┘            └────────────┘          └────┬────┘          └──────┘
                                                    │
                                          Sv2 Noise │ ext 0x0100
                                     (ShareReport,  │ BlockFoundReport,
                                      ChainTipUpdate)│
                                                    ▼
                                            ┌───────────────┐
                                            │  ehash-mint   │
                                            │               │
                                            │ ┌───────────┐ │
                                            │ │Sv2Listener│ │
                                            │ └─────┬─────┘ │
                                            │       ▼       │
                                            │ ┌───────────┐ │
                                            │ │  Quote    │ │
                                            │ │  Manager  │ │
                                            │ └─────┬─────┘ │
                                            │       ▼       │
                                            │ ┌───────────┐ │
                                            │ │  CDK Mint │ │
                                            │ └─────┬─────┘ │
                                            │       ▼       │
                                            │ ┌───────────┐ │
                                            │ │  Keyset   │ │
                                            │ │ Lifecycle │ │
                                            │ └─────┬─────┘ │
                                            │       ▼       │
                                            │ ┌───────────┐ │
                                            │ │ LDK Node  │ │
                                            │ └───────────┘ │
                                            │               │
                                            │ ┌───────────┐ │
                                            │ │ HTTP API  │◀┼──── ehash-cli
                                            │ └───────────┘ │
                                            └───────────────┘
```

In **pool mining mode**, the JDC forwards work to a vanilla Stratum V2 pool
while simultaneously reporting validated shares to the mint.

In **solo mining mode**, the JDC connects directly to a template provider
(bitcoind). Block-found events trigger keyset maturation via coinbase rewards.

## Crate Map

| Crate | Purpose |
|-------|---------|
| `ehash-core` | Core types: [`EhashPubkey`], hpub bech32 encoding, TLV encoding for Sv2 extension fields |
| `ehash-sv2` | Wire protocol messages (`ShareReport`, `BlockFoundReport`, `ChainTipUpdate`) and Sv2 framing |
| `ehash-mint` | The mint daemon: Sv2 listener, CDK mint integration, keyset lifecycle state machine, LDK node, HTTP API |
| `ehash-cli` | CLI wallet: quote discovery, token minting, melting via Lightning, send/receive |
| `ehash-dev` | Development environment orchestrator (bitcoind, pool, translator, JDC, mint) |
| `ehash-tests` | End-to-end and integration test harness |

## Protocol Flow Summary

The full mining-to-redemption flow:

1. **Connect**: Miner connects through the translator with an
   [hpub identity](identity). The JDC maps the channel to this pubkey.

2. **Report shares**: As the miner submits valid shares, the JDC sends
   `ShareReport` messages to the mint over Sv2 Noise
   (extension channel type `0x0100`).

3. **Create quotes**: The mint creates pre-paid mint quotes
   ([NUT-28](token_economics)) credited to the miner's hpub. Quote amount
   is calculated per the miner's [difficulty tranche](token_economics) —
   the share's difficulty ratio determines which band it falls into, and
   the quote is issued in that tranche's unit using its base reward scaled by
   the share's position inside the band.

4. **Mint tokens**: The miner polls for available quotes via the
   [HTTP API](http_api) and redeems them for blind-signed ehash tokens.

5. **Keyset rotation**: When a [keyset lifecycle](keyset_lifecycle) event
   occurs (block found, LN payment received, or manual trigger), the active
   keyset of every tranche unit closes and a new one opens in each unit. Closed keysets become redeemable.

6. **Melt for sats**: The miner [melts](melt_flow) mature tokens by
   providing a Lightning invoice. The mint pays the invoice using its LDK
   node and destroys the corresponding tokens.

For wire-level details, see [Sv2 Protocol](sv2_protocol). For keyset state
transitions, see [Keyset Lifecycle](keyset_lifecycle). For token value
calculations, see [Token Economics](token_economics).
