---
title: "Repo Assessment: e# (ehash) vs Wiki Knowledge vs Market — June 2026"
type: comparison
sources:
  - wiki/concepts/cashu-nut-compliance-checklist
  - wiki/concepts/share-tokenization-landscape
  - wiki/concepts/ecash-mint-dos-threat-model
  - wiki/concepts/ecash-mint-rate-limiting-implementation
  - wiki/concepts/mining-pool-payout-scheme-mathematics
  - wiki/concepts/mining-pool-payout-attacks-and-risks
  - wiki/concepts/bolt12-vs-lnurl-receive-rails
  - wiki/concepts/remote-connectivity-options
  - wiki/concepts/tranche-configuration-ui-patterns
  - wiki/concepts/ehash-regulatory-classification
  - wiki/topics/ehash-deployment-playbook
  - wiki/topics/ehash-lnurl-payment-receiving
  - wiki/topics/ehash-gui-daemon-manager
  - output/adr-ehash-mobile-app-2026-06-06
  - output/plan-iroh-transport-ehash-2026-06-02
  - output/spec-sv2-apps-fork-rewrite-2026-06-04
  - ~/.wiki/topics/ehash (hub: domain concepts)
generated: 2026-06-06
delta_from: assess-ehash-2026-06-05
---

# e# (ehash) vs Wiki Knowledge Base vs Market — June 2026

## Executive Summary

One day after the last assessment, the repo and wiki have both advanced. The repo
gained **block-height-based keyset expiry** (2016 blocks = one difficulty epoch),
replacing time-based expiry. The wiki gained a **mobile app ADR** (6 architecture
decisions for a Kotlin+Rust/UniFFI companion app), **tranche configuration UI
research** (3 articles), a **regulatory classification analysis**, and a
**self-custody hashrate thesis**. The competitive landscape is unchanged — Hashpool
(vnprc) remains the sole direct competitor, now at v0.1.1 (May 22, 2026). DMND
released v0.3.28 on the same day as this assessment.

The critical pre-production gaps identified yesterday remain: no rate limiting, no
CI pipeline, no proof-of-reserves, no security audit, uncertain regulatory
classification. The most significant new development is the mobile app ADR
formalizing the architecture decision (Rust core via UniFFI + native Kotlin +
Iroh transport) — this is now the highest-leverage greenfield opportunity.

The repo's unique competitive advantage (difficulty-tranche keyset system + 
block-height-aligned expiry + pool-agnostic middleware design) remains
unduplicated in the market.

## Repo Overview

- **What it is**: Cashu ecash mint issuing tokens to Bitcoin miners proportional to their Stratum V2 shares, redeemable via Lightning
- **Tech stack**: Rust 1.88, CDK (Cashu Development Kit), LDK-node 0.7, Stratum V2 (SRI-based), tokio/axum, SQLite, Nix flake
- **Key features** (12):
  1. Sv2 share reporting protocol (5 custom messages over Noise NX)
  2. Keyset lifecycle state machine (Active → Calculating → Melting → Expired)
  3. Block-height-based expiry (2016 blocks per difficulty epoch) ← NEW
  4. Orphan detection with double-orphan bucketing
  5. BOLT12 payment-triggered keyset rotation
  6. Lightning melt flow (ehash → sat via LDK)
  7. Solo mining fallback (auto-switches when pool unreachable)
  8. NUT-28-style pubkey-authenticated quote discovery
  9. Difficulty tranches for tiered hashrate accounting
  10. CLI wallet (mint, send, receive, melt)
  11. Dev environment orchestrator (ehash-dev, 7 services)
  12. 16 E2E tests covering full mining-to-redemption pipeline

## Delta from Previous Assessment (2026-06-05)

| Change | Type | Impact |
|--------|------|--------|
| Block-height keyset expiry (2016 blocks) | Repo code | Aligns expiry with difficulty epochs; deterministic vs wall-clock |
| Mobile app ADR (6 decisions) | Wiki output | Formalizes architecture: Rust core + UniFFI + Kotlin + Iroh |
| Tranche config UI research (3 articles) | Wiki concepts | Informs egui/mobile tranche interface design |
| Regulatory classification article | Wiki concept | FinCEN MSB analysis for ehash's legal posture |
| Self-custody hashrate thesis | Wiki thesis | Frames ehash's philosophical position |

## Alignment (Repo + Wiki Agree)

| Feature | Repo Implementation | Wiki Research | Assessment |
|---------|-------------------|---------------|------------|
| LDK-node for Lightning | Embedded LDK 0.7 with BOLT12 offers | `bitcoin-lightning-mint-operations` covers LDK persistence | Aligned |
| Deployment architecture | ehash-dev orchestrates 7 services | `ehash-deployment-playbook` synthesizes NixOS+systemd path | Wiki ahead — ready to implement |
| Difficulty tranches | Per-tranche keysets with weighted ratio calc | `share-tokenization-landscape` maps 3-layer model | Aligned — repo implements Layer 2 |
| Cashu NUT compliance | CDK handles NUTs 00-12,14,17,19-20,29 | `cashu-nut-compliance-checklist` documents full matrix | Aligned — CDK auto-covers most |
| BOLT12 receive | BOLT12 offer for inbound payments | `bolt12-vs-lnurl-receive-rails` explains dual-rail need | Aligned — OCEAN path covered |
| Keyset lifecycle | 5-state machine with block-based expiry | `share-tokenization-landscape` documents design rationale | Aligned (fresh — just committed) |
| Mining economics | TIDES-inspired proportional payout | `mining-pool-payout-scheme-mathematics` covers formal math | Aligned — repo implements simplified variant |
| Security threat model | No rate limiting implemented | `ecash-mint-dos-threat-model` identifies 8 attack vectors | Wiki ahead — gap identified |
| Iroh transport | Planned (iroh transport plan exists) | `remote-connectivity-options` covers Iroh architecture | Wiki ahead — plan written, not yet implemented |
| Mobile architecture | Not implemented | `adr-ehash-mobile-app-2026-06-06` formalizes 6 ADRs | Wiki far ahead — architecture decided, build not started |
| GUI daemon manager | Not implemented (blocked on sv2 rebase) | `ehash-gui-daemon-manager` + playbook complete | Wiki ahead — blocked on upstream |
| Regulatory posture | No legal opinion obtained | `ehash-regulatory-classification` analyzes FinCEN MSB risk | Wiki ahead — analysis done, action needed |

## Research Gaps (Repo Does It, Wiki Doesn't Cover)

| Repo Feature | What's Missing from Wiki | Suggested Research |
|-------------|--------------------------|-------------------|
| Block-height expiry (2016 blocks) | No article on block-height vs time-based expiry tradeoffs | Low priority — decision is made, code is canonical |
| ehash-dev process orchestration | No article on dev environment patterns (mprocs, process supervision for dev) | `/wiki:research "development environment orchestration mprocs devimint patterns"` |
| portalloc cooperative port allocation | No coverage of parallel test isolation patterns | Low priority — utility crate |
| E2E test harness design | No article on the test infrastructure architecture | Low priority — internal tooling |
| Quote amount formula | No article on `difficulty_ratio * base_reward * multiplier` economics | `/wiki:research "mining share valuation formulas difficulty-weighted token issuance"` |
| CDK custom payment method integration | No detailed article on CDK's `MintPayment` trait implementation | `/wiki:research "CDK custom payment method implementation patterns"` |

## Opportunities (Wiki Knows It, Repo Doesn't Do It)

| Wiki Knowledge | Potential Feature | Priority | Complexity |
|---------------|------------------|----------|-----------|
| `ecash-mint-rate-limiting-implementation` | tower-governor HTTP rate limiting + Sv2 connection limits | **Critical** | Low |
| `ehash-regulatory-classification` | Obtain actual legal opinion on MSB status | **Critical** | External |
| `cicd-pipeline` | fmt/clippy/test + Nix cache + cargo-deny in GitHub Actions | **High** | Low |
| `secrets-management` | sops-nix + LoadCredential for hex keys in config | **High** | Low |
| `ehash-lnurl-payment-receiving` | Lightning Address for Braiins pool payouts | **High** | Medium |
| `adr-ehash-mobile-app-2026-06-06` | Build ehash-mobile-core crate + Android app | **High** | High |
| `plan-iroh-transport-ehash-2026-06-02` | Iroh NAT-traversing transport for home miners | **High** | Medium |
| `observability-and-logging` | OTel + Prometheus structured metrics | Medium | Medium |
| `systemd-units-and-hardening` | Hardened service units with StateDirectory | Medium | Low |
| `nixos-deployment` | Declarative production NixOS module | Medium | Medium |
| `stateful-data-backups-and-custody` | Automated SQLite + LDK channel backup | Medium | Low |
| `reverse-proxy-and-network-exposure` | Production TLS for Cashu API (Caddy) | Medium | Low |
| `tranche-configuration-ui-patterns` | Visual tranche config in GUI/mobile app | Medium | Medium |
| `cashu-blind-authentication` | NUT-22 BATs for abuse prevention | Medium | Medium |
| `spec-sv2-apps-fork-rewrite-2026-06-04` | Port 9 fork features onto sv2-apps v0.5.0 | **High** (blocker) | High |

## Market Gaps (Neither Covers, But Market/Competitors Do)

| Capability | Who Has It | Relevance | Notes |
|-----------|-----------|-----------|-------|
| Proof of reserves / audit | Best practice for custodial ecash | **Critical** | No NUT standardizes this; must be custom |
| LN payment retry with idempotency | Standard practice | **Important** | Single attempt on melt; no retry logic |
| LSP integration (LSPS2) | LDK-node v0.7 (experimental) | **Important** | Solves inbound liquidity for embedded LDK |
| BOLT12 offer as melt destination | OCEAN uses this | **Important** | Miners register once, auto-paid |
| NUT-17 WebSocket subscriptions | Cashu standard, CDK supports | **Important** | Eliminates polling for state changes |
| Security audit of CDK fork | Best practice pre-launch | **Critical** | First high-value Cashu deployment |
| Firmware integration (Braiins OS) | Braiins ecosystem | High (distribution) | Plugin for existing mining firmware |
| Web dashboard / monitoring UI | Hashpool has one; DMND has CLI client | Medium | Operator visibility |
| Multi-pool support | No competitor has this | Medium (differentiator) | ehash is pool-agnostic by design but untested |
| SOC 2 compliance | OCEAN (Type 1), DMND (Type 2 ready) | Low (future) | Required for institutional miners |
| Silent Payments (BIP-352) | Experimental wallet support | Low (monitor) | On-chain melt destination alternative |

## Competitive Landscape

| Competitor | Overlap | Unique Features | Weaknesses |
|-----------|---------|----------------|-----------|
| **Hashpool** (vnprc, v0.1.1) | Very High — same concept, same CDK/SRI | Monolithic pool, web dashboard, "value accrual" token model | No difficulty tranches, no standalone wallet, no LN melt, less modular |
| **OCEAN** (production) | Medium — sovereignty goals | Non-custodial coinbase-direct, DATUM templates, BOLT12, SOC 1+2 | No ecash, no sub-threshold instant settlement, proprietary DATUM |
| **Braiins** (production, 13.9 EH/s) | Low — traditional pool + LN payouts | FPPS guaranteed, firmware ecosystem, "Hashpower" spot market (Jan 2026) | Full custody, KYC, no Sv2 production |
| **DMND** (production, v0.3.28) | Low-Medium — validates Sv2 | First production Sv2, SLICE payout, miner-selected templates, SOC 2 | Traditional pool model, no ecash |
| **Luxor** (derivatives) | Conceptual adjacency | OTC hashrate forwards, $500M+ volume, Hashprice Index | Institutional-only, not ecash |
| **Braidpool** (pre-release) | Low — P2P pool research | FROST threshold sigs, DAG share tracking | Pre-release (8 stars), no ecash |
| **Fedimint** (v0.11.2-alpha) | Low — different ecash model | Federated custody, community governance | No mining integration, no Sv2 |

## Emerging Trends

| Trend | State (June 2026) | ehash Action |
|-------|-------------------|--------------|
| **Stratum V2 adoption** | DMND production (v0.3.28), SRI still alpha | Continue — validates the bet |
| **BOLT12 ecosystem** | Phoenix, Strike, CoinOS, Alby Hub, CLN, LDK, Eclair | Prioritize — add BOLT12 offer as melt destination |
| **LSP specs (LSPS2)** | LDK-node v0.7 (experimental, alpha) | Monitor — not production-ready yet |
| **Cashu NUT growth** | 31 NUTs, CDK v0.16, NUT-30 unimplemented | Integrate — ensure NUT-12 DLEQ, NUT-17 WS active |
| **Ark protocol** | Alpha, Go implementation, "DO NOT USE IN PRODUCTION" | Ignore — years from relevance |
| **Silent Payments** | BIP-352 finalized, wallet support minimal | Monitor — future on-chain melt alternative |
| **UniFFI** | v0.31.1 (April 2026), LDK-Node uses it | Confirmed — ADR chose this correctly |
| **CDK mobile (cdk-ffi)** | Kotlin+Swift bindings, updated June 2026 | Build on — mobile app ADR leverages this |
| **Braiins Hashpower** (spot market) | Launched Jan 2026 | Monitor — different approach to hashrate liquidity |
| **NiceHash model** (hashrate marketplace) | Established but custodial | Differentiate — ehash is bearer, not custodial order book |

## Recommended Actions

### Critical (Pre-Production)

1. **Rate limiting**: Implement `tower-governor` on HTTP + max connections on Sv2 listener.
2. **Legal opinion**: Get FinCEN/MSB analysis before public launch (wiki analysis supports "not MSB" argument but it's untested).
3. **Security audit**: CDK fork + ehash-mint — first high-value Cashu deployment needs third-party review.
4. **CI pipeline**: GitHub Actions with fmt/clippy/test/cargo-deny. Wiki has the recipe (`cicd-pipeline`).
5. **sv2-apps v0.5.0 rebase**: The rewrite spec is written (`spec-sv2-apps-fork-rewrite-2026-06-04`); execution unblocks GUI and iroh work.

### High Priority (Near-Term)

6. **Iroh transport**: Follow the 6-phase plan (`plan-iroh-transport-ehash-2026-06-02`) — enables home miners behind NAT.
7. **sops-nix secrets**: Replace plaintext hex keys in config with encrypted secrets.
8. **LNURL payment receiving**: Implement per wiki recipe for Braiins pool compatibility.
9. **Proof of reserves**: Custom `/v1/audit` endpoint returning signed keyset backing summaries.
10. **BOLT12 melt destinations**: Let miners register offers for automated recurring payouts.
11. **Mobile app Phase 1**: Create `ehash-mobile-core` crate per ADR.

### Medium Priority

12. **NUT-17 WebSocket**: Real-time keyset state + token notifications (CDK supports it).
13. **NixOS deployment module**: Follow `nixos-deployment` wiki article.
14. **Observability**: OTel spans + Prometheus metrics per wiki article.
15. **LN retry logic**: 2-3 attempt retry with exponential backoff on melt payment.
16. **Tranche config UI**: Build egui interface per wiki research.

### Monitor

17. **Ark protocol**: If it matures, evaluate as alternative melt rail (2+ years out).
18. **LSPS2**: When LDK-node labels it production-ready, add for auto liquidity.
19. **DMND compatibility**: Test ehash as vanilla Sv2 client against DMND pool.
20. **Hashpool differentiation**: Watch vnprc's architectural choices; clarify public messaging on differences.
21. **NUT-30 onchain**: When implementations emerge, add as on-chain melt method.

## Confidence Notes

- **High confidence**: Repo feature inventory (read source), wiki coverage map (read all articles), Hashpool comparison (public repo), CDK ecosystem state (verified repos), block-based expiry (just committed and tested)
- **Medium confidence**: Regulatory risk (wiki analysis, no legal opinion), DMND architecture (limited public docs), Braiins Hashpower marketplace details, mobile app feasibility (ADR written, not validated)
- **Lower confidence**: Timeline estimates for Ark/Silent Payments/LSPS2, institutional miner interest, firmware integration feasibility, hashpool's roadmap intentions
