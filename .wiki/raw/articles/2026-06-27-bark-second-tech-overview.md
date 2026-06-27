---
title: "Bark by Second.tech — Ark Protocol Implementation"
source: https://second.tech/docs
type: article
tags: [bark, ark, second-tech, layer-2, vtxo, payments]
summary: "Bark is Second's Rust-based Ark implementation — a Bitcoin L2 offering instant, low-cost, self-custodial payments. Mainnet June 9, 2026. Single Rust core with UniFFI bindings for every platform. Server (captaind) + client daemon (barkd) + CLI (bark). REST API with 60+ endpoints."
credibility: high
ingested: 2026-06-27
---

# Bark by Second.tech — Comprehensive Overview

## Company

Second provides simple solutions to integrate Ark and Lightning payments into apps. Tagline: "fast, low-cost, self-custodial bitcoin payments with a painless API." Single integration supporting Ark, Lightning, and on-chain payments with no channel management.

- Team of 11 includes former Blockstream engineers: Steven Roose (CEO), Erik De Smedt (CTO), Neil Woodfine (CMO)
- Raised $5.1M in funding (early 2026)
- Mainnet launch: June 9, 2026

## Architecture

**captaind (ASP Server):**
- Coordinates rounds (perpetual loop, 1-2hr on mainnet)
- Manages shared UTXO trees (radix-4 quad tree)
- Cooperative signing for instant OOR transfers
- Runs Core Lightning node for Lightning gateway
- PostgreSQL persistence
- gRPC API
- Deployed on Azure Confidential VMs (SEV-SNP TEE)

**bark-wallet (Client Library):**
- BIP39 mnemonic wallet creation
- Sync with server via gRPC (tonic)
- Round participation (5-phase MuSig2 signing)
- Send/receive VTXOs (OOR arkoor transfers)
- Pay Lightning invoices (server-mediated)
- Unilateral exit
- Automatic VTXO renewal before expiration
- Key deps: bitcoin ^0.32.7, bdk_wallet ^3.0.0, lightning ^0.2.0, tokio ^1.35

**barkd (Daemon Wallet):**
- REST/HTTP API (OpenAPI spec), 60+ endpoints
- Bearer token auth (Base64url-encoded)
- Default bind: http://localhost:3000
- WebSocket notifications gateway
- Client libraries: TypeScript (@secondts/barkd), C# (Second.Barkd), Python (barkd-client)

**bark-cli:** CLI wallet for development and signet testing

## SDK Bindings (via UniFFI + bark-ffi)

React Native, WASM, Swift, Kotlin, Flutter/Dart, Go, Python, Rust (native)

## Key API Endpoints (barkd)

| Category | Method | Endpoint | Purpose |
|----------|--------|----------|---------|
| Wallet | POST | /api/v1/wallet/create | Create wallet |
| Wallet | GET | /api/v1/wallet/balance | Get balance |
| Wallet | POST | /api/v1/wallet/sync | Full sync |
| Addresses | POST | /api/v1/wallet/addresses/next | New Ark address |
| Send | POST | /api/v1/wallet/send | Send (Ark/LN/BOLT11/BOLT12) |
| Lightning | POST | /api/v1/lightning/receives/invoice | Generate BOLT11 |
| Lightning | POST | /api/v1/lightning/pay | Pay BOLT11/BOLT12 |
| Board | POST | /api/v1/boards/board-all | Board on-chain funds |
| VTXOs | GET | /api/v1/wallet/vtxos | List VTXOs |
| Refresh | POST | /api/v1/wallet/refresh/all | Refresh all VTXOs |
| Exit | POST | /api/v1/exits/start/all | Emergency unilateral exit |
| Fees | GET | /api/v1/fees/lightning/receive | Estimate fee |
| Notify | GET | /api/v1/notifications/ws | WebSocket events |

## CLI Commands

```
bark create --mainnet --ark ark.second.tech
bark balance
bark address
bark ln invoice "10000 sats"
bark send <bolt11-invoice>
bark send <ark-address> "<amount> sats"
bark vtxos
bark refresh --all
bark offboard --all
bark history
```

## Server Infrastructure

- Mainnet: ark.second.tech (esplora: mempool.second.tech/api)
- Signet: ark.signet.2nd.dev (esplora: esplora.signet.2nd.dev)
- Self-hosting available (Docker Compose or manual)
- Database: PostgreSQL
- Configuration: TOML + BARK_* env vars
- Requires bitcoind v29.0+ (txindex) or Esplora as chain source

## Applications Built on Bark

- Noah: React Native + Rust full-stack mobile wallet
- Arke: Native iOS wallet (bitcoin.design UX)
- Bark Wallet: Umbrel one-click app
- BTCPay Server Plugin: self-custodial Lightning via Ark
- Alby Hub integration via NWC (Nostr Wallet Connect)
- Mutiny Wallet: PWA browser wallet

## Pricing (Second.tech ASP)

| Operation | Fee |
|-----------|-----|
| Ark-to-Ark (same ASP) | 0% |
| Lightning send | 0.2-0.5% (min 20 sats) |
| Lightning receive | 0% |
| On-chain withdrawal | 0.2-0.5% + miner fees |
| Refresh (within 2 days of expiry) | 0% |
| Refresh (2-7 days) | 0.2% |
| Refresh (7-14 days) | 0.4% |
| Refresh (14+ days) | 0.5% |

## Version History

Current: 0.2.5. Notable features:
- Slim VTXO storage (20-100x memory reduction)
- hArk protocol (non-interactive rounds)
- Pay2Anchor integration
- IndexedDB persistence for browser wallets
- Tor connectivity (SOCKS5 proxy)
- BOLT-12 offers support
- BIP-321 payment URI standard
- Delegated refresh for mobile
- Crash-safe Lightning sends
- WebSocket notifications
- Fee estimation (3 tiers)

## Key Links

- Docs: https://second.tech/docs
- LLM docs index: https://second.tech/docs/llms.txt
- Source: https://gitlab.com/ark-bitcoin/bark
- Community: https://community.second.tech
- Blog: https://blog.second.tech
