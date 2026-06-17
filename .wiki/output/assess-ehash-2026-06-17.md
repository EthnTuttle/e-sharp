---
title: "Repo Assessment: e-sharp vs Wiki Knowledge vs Market (2026-06-17)"
type: assessment
sources:
  - mining-pool-payout-scheme-mathematics
  - share-tokenization-landscape
  - tranche-difficulty-band-calibration
  - ecash-mint-dos-threat-model
  - cashu-nut-compliance-checklist
  - egui-daemon-dashboard-architecture
  - remote-connectivity-options
  - lnurl-pay-spec
  - bolt12-vs-lnurl-receive-rails
  - building-and-packaging-ehash
  - systemd-units-and-hardening
  - fork-submodule-maintenance-patterns
  - ehash-regulatory-classification
  - spec-ehash-pol-implementation-2026-06-15
  - spec-iroh-unified-connectivity-2026-06-07
generated: 2026-06-17
supersedes: assess-ehash-2026-06-05.md
---

# e-sharp vs Wiki Knowledge Base vs Market

## Executive Summary

e-sharp has matured significantly since the June 5 assessment. The repo now ships 16 crates (34 features) spanning mining tokenization, Lightning settlement, P2P connectivity, desktop/mobile GUIs, and development tooling. The wiki has grown to 33 concept articles, 4 topic syntheses, and 19 output artifacts covering mining economics, ecash security, LNURL integration, deployment operations, GUI architecture, and fork management.

Key findings: ehash remains the **only production-grade implementation** of ecash-for-mining-shares. Hashpool (vnprc) shares lineage but lacks ehash's architectural maturity (no GUI, no mobile, no LNURL, no Iroh P2P, no solo fallback). The competitive landscape is philosophical rather than technical -- OCEAN offers transparency without privacy, Braidpool/P2Pool v2 offer decentralization without instant liquidity. ehash's unique value is **privacy + instant settlement** via bearer ecash tokens.

Critical near-term actions: (1) upgrade to Iroh 1.0.0 (just released June 15), (2) adopt NUT-20 signed mint quotes for security, (3) implement NUT-29 batch minting for efficient share payouts, (4) continue PoL implementation as a market differentiator with no competition.

## Repo Overview

- **What it is**: Non-custodial Cashu ecash mining distribution system integrating Stratum V2 with Lightning settlement
- **Tech stack**: Rust 1.91.0, Tokio, Axum, egui, LDK Node, Iroh 1.0.0-rc.1, SQLite, Nix
- **Key features**:
  1. Sv2 share → ecash token issuance (blinded signatures, privacy-preserving)
  2. Lightning melt (BOLT11/BOLT12 via embedded LDK node)
  3. Multi-tranche difficulty bands with weighted payout ratios
  4. Pool mode (JDC sub-pool) + solo fallback (direct Bitcoin Core)
  5. LNURL-pay proxy with Lightning Address support
  6. Iroh P2P connectivity (NAT traversal for translator/mint/mobile)
  7. Desktop GUI: hashboard (operator), ehash-forge (miner wallet)
  8. Mobile companion app (Kotlin + Rust FFI via Iroh)
  9. CLI wallet (quote/mint/melt/send/receive)
  10. Development orchestrator (mprocs-based full-stack regtest)
  11. E2E test suite (12 integration tests)
  12. Protocol spec crate (hostable via cargo doc)

## Alignment (Repo + Wiki Agree)

| Feature | Repo Implementation | Wiki Research | Notes |
|---------|-------------------|---------------|-------|
| Share tokenization model | ehash-mint issues tokens per share_difficulty/network_difficulty formula | `share-tokenization-landscape`: three-layer model (accounting → ecash → derivatives) | Wiki's formal model matches repo's concrete implementation |
| Tranche difficulty bands | 5 tranches (Iron/Bronze/Silver/Gold/Firstfruit) with power-of-2 boundaries | `tranche-difficulty-band-calibration`: hardware-class share rates, absolute vs relative analysis | Direct alignment; wiki informed the design |
| LNURL Lightning Address | ehash-lnurl-proxy implements LUD-06/09/11/16 with Iroh tunnel to mint | `lnurl-pay-spec`, `lightning-address`, `bolt12-vs-lnurl-receive-rails` | Repo implements the dual-rail approach wiki recommends |
| egui daemon management | hashboard with process supervision, file watching, sync gate | `egui-daemon-dashboard-architecture`, `multi-slot-orchestration` | Architecture matches 4-slot, worker-channel pattern |
| Noise-encrypted Sv2 | ehash-mint sv2/noise_listener.rs as NX responder | Noise NX handshake documented in deployment concepts | Standard SRI pattern correctly applied |
| Systemd deployment | docs/mainnet-hashboard.md covers unit files, StateDirectory, hardening | `systemd-units-and-hardening`: sandboxing, SIGTERM, crash-loop | Repo docs align with wiki research |
| Fork management | 4 forks: stratum (3 commits), cdk (2), sv2-apps (15+), mujina (auto) | `fork-submodule-maintenance-patterns`: classification, automation tiers | Wiki's classify+track model matches repo reality |
| Secrets/credentials | OS keyring integration (secret-service), LoadCredential pattern | `secrets-management`: sops-nix + LoadCredential + keyring | Desktop uses keyring; server path uses sops-nix |
| Ecash DoS defense | Sv2 Noise authentication provides natural identity layer | `ecash-mint-dos-threat-model`: ehash advantage via pre-authenticated transport | Wiki correctly identifies ehash's structural advantage |
| Regulatory posture | Non-custodial bearer instrument, no KYC, integral-to-mining defense | `ehash-regulatory-classification`: FinCEN MSB analysis, mitigation strategy | Wiki's legal analysis informs design decisions |

## Research Gaps (Repo Does It, Wiki Doesn't Cover)

| Repo Feature | What's Missing from Wiki | Suggested Research |
|-------------|------------------------|-------------------|
| Iroh 1.0.0 stable API | Wiki references rc.1; 1.0.0 released June 15 with breaking changes (Discovery→AddressLookup) | `/wiki:research "Iroh 1.0.0 stable release breaking changes migration"` |
| NUT-20 signed mint quotes | Repo doesn't implement yet but should; wiki silent on quote authentication | `/wiki:research "Cashu NUT-20 signature on mint quote security"` |
| NUT-29 batch minting | Not in repo or wiki; directly relevant to share payout batching | `/wiki:research "Cashu NUT-29 batch minting implementation"` |
| ehash-forge standalone wallet | New crate (last 2 weeks) with settings, melt form, tranche visualization | Wiki covers GUI concepts but not forge-specific patterns |
| LDK splicing | Experimental in LDK; would solve channel capacity management for mint | `/wiki:research "LDK splicing channel capacity dynamic adjustment"` |
| Async Lightning payments | LDK supports offline-peer payments; relevant for miner wallets | `/wiki:research "LDK async payments offline peer BOLT12"` |
| E2E test harness architecture | 12 tests with portalloc, multi-binary orchestration | Internal documentation; no external research needed |
| SQLite hot backup | Critical operational need; no backup strategy documented | `/wiki:research "SQLite online backup API for Cashu mint operations"` |

## Opportunities (Wiki Knows It, Repo Doesn't Do It)

| Wiki Knowledge | Potential Feature | Priority | Complexity |
|---------------|------------------|----------|-----------|
| `cashu-nut-compliance-checklist`: NUT-13 deterministic derivation | Miner wallet recovery from 12-word seed | P1 | Medium |
| `cashu-blind-authentication`: NUT-22 blind auth tokens | Gate mint access to authorized miners without breaking privacy | P2 | Medium |
| `spec-ehash-pol-implementation`: PoL with SMT + Nostr | Proof of Liabilities publication (spec exists, not yet built) | P1 | High |
| `observability-and-logging`: tracing → OTel pipeline | Structured telemetry with Prometheus/Grafana dashboards | P2 | Medium |
| `cicd-pipeline`: cargo-deny + cargo-dist | Automated supply-chain audit + binary release pipeline | P2 | Low |
| `bip-322-signing-for-ocean`: BIP-322 registration | Register with OCEAN pool via message signing | P3 | Medium |
| `mint-liquidity-threshold-tuning`: monthly epochs | Configurable payout thresholds with LN float management | P2 | Medium |
| `nixos-deployment`: NixOS module + deploy-rs | Declarative server deployment with rollback | P2 | Medium |
| `cashu-nut-compliance-checklist`: NUT-17 WebSocket subscriptions | Real-time token state push to miner wallets | P2 | Medium |
| `gui-reconnection-architecture`: phased reconnection | GUI as client, not owner; survives daemon restarts | P1 | Medium |

## Market Gaps (Neither Covers, But Market Does)

| Capability | Who Has It | Relevance | Notes |
|-----------|-----------|-----------|-------|
| DATUM template construction | OCEAN (22 EH/s) | High | Alternative to Sv2 Job Declaration for miner sovereignty; consider adapter |
| Federated ecash (k-of-n custody) | Fedimint | Medium | Distributed trust model; overkill for single-operator but interesting for multi-pool |
| NIP-60 Nostr ecash wallets | Cashu ecosystem (Minibits, Cashu.me) | Medium | Portable wallet state via encrypted Nostr events; distribution channel for ehash tokens |
| NIP-61 Nutzaps | Nostr ecosystem | Low | P2PK ecash as Nostr events; niche but potential viral distribution mechanism |
| StartOS appliance packaging | average-gary/sv2-startos | Medium | Turn-key mining appliance; parallel distribution channel for ehash |
| Watchtower integration | LND ecosystem | High | Unattended mint needs justice transaction protection; no LDK watchtower solution yet |
| Channel autopilot / LSP | Lightning Labs, ACINQ | High | Automated liquidity management for mint's LDK node |
| Proof of reserves (Lightning) | Exchange industry | Medium | Complement to PoL; prove mint holds sufficient BTC for outstanding ecash |
| Cross-mint atomic swaps | Cashu NUT-14 (HTLCs) | Low | Multi-pool ecash interoperability; ecosystem not ready yet |
| Hardware-backed mint signing | CDK cdk-signatory | Medium | Key isolation for production mint; HSM or separate process |
| BIP-353 DNS payment instructions | LNDK v0.4.0 (planned) | Low | DNS-based BOLT12 offer discovery; future alternative to LNURL |

## Competitive Landscape

| Competitor/Tool | Overlap with Repo | Unique Features | Weaknesses vs ehash |
|----------------|------------------|----------------|-----------|
| **Hashpool** (vnprc) | Near-identical concept; same "eHash" token, CDK, SRI fork | Public website, conference presence, "mining futures" marketing | No GUI, no mobile, no LNURL, no Iroh P2P, no solo fallback, monolithic architecture |
| **OCEAN** (ocean.xyz) | Non-custodial pool, BOLT12 Lightning, miner sovereignty | 22 EH/s production hashrate, DATUM protocol, TIDES transparency, SOC compliance | No privacy (transparent by design), no bearer tokens, no instant micro-payouts, minimum thresholds |
| **Demand Pool** (DMND) | Stratum V2 native, miner-side templates, open source | First production Sv2 pool, SOC 2 Type 2, enterprise-ready | No privacy, no ecash, no Lightning payouts, traditional custodial accounting |
| **Braidpool** | Decentralized pool, Rust, hashrate futures vision | Fully P2P (no operator), FROST threshold signatures, academic crypto design | No privacy, no ecash, no Lightning, early design phase, complex consensus |
| **P2Pool v2** | Decentralized, non-custodial, miner templates | Trustless (no operator), uncle-inclusive share chain, atomic swap payouts | No privacy, no ecash, no Lightning, no instant payouts, pre-production |
| **Fedimint** | Ecash-based privacy for Bitcoin, Lightning settlement, Rust | Federation model (distributed trust), large ecosystem, production wallets | No mining integration, heavyweight federation setup, not per-share issuance |

## Emerging Trends

### Immediate Impact (Act Now)

- **Iroh 1.0.0 released** (June 15, 2026): First stable release. Breaking API changes from rc.1. ehash should upgrade immediately — the API churn stops here. Custom transports, embeddable relay with bearer tokens, multipath support.
- **NUT-20 signed mint quotes**: Available now in CDK. Prevents quote-sniping attacks where an interceptor steals tokens. Critical security improvement.
- **NUT-29 batch minting**: Atomic batch minting of multiple quotes in one request. Directly aligned with per-share payout batching.
- **BOLT12 ecosystem maturity**: CLN v26.06 + LDK v0.2.1 + LNDK v0.3.0 all support BOLT12 offers. Reusable offers eliminate per-payout invoice generation.

### Near-Term (Q3 2026)

- **LDK async payments**: Payments to often-offline peers (miners). Solves the "miner wallet not always online" problem for Lightning settlement.
- **NUT-22 blind auth**: Privacy-preserving access control. Gate mint access without breaking unlinkability.
- **LDK splicing** (experimental): Dynamic channel capacity without close/reopen. Critical for mints where capacity needs fluctuate with hashrate.
- **CDK v0.17+ consolidation**: cdk-signatory for separated signing, Redis cluster cache, saga recovery. ehash's CDK fork should track these.

### Medium-Term (H2 2026)

- **NIP-60/61 Nostr ecash distribution**: Wallet state on relays + P2PK tokens as events. Potential viral distribution for ehash tokens.
- **DATUM adoption trajectory**: If OCEAN grows significantly, a DATUM adapter expands ehash's addressable market beyond Sv2 pools.
- **Proof of Reserves for Lightning mints**: Open research problem. Complements PoL. Periodic attestations that channel balances >= outstanding ecash.

### Long-Term (2027+)

- **Hardware ecash wallets**: No hardware supports BDHKE today. NUT-20 Schnorr signing could work with existing devices for quote auth.
- **Regulatory evolution**: Low risk near-term for BTC-denominated mining ecash. Medium risk if ecash grows large enough for attention.
- **Cross-mint atomic swaps** (NUT-14): Multi-pool interoperability. Ecosystem not ready — requires multiple pools issuing ecash.

## Recommended Actions

### Research (Fill Wiki Gaps)

1. `/wiki:research "Iroh 1.0.0 stable release API changes migration from rc.1" --local`
2. `/wiki:research "Cashu NUT-20 NUT-29 signed quotes batch minting security" --local`
3. `/wiki:research "LDK async payments splicing channel management for ecash mints" --local`
4. `/wiki:research "SQLite online backup strategy for Cashu mint operations" --local`
5. `/wiki:research "proof of reserves for Lightning-backed ecash mints" --local`

### Build (Feature Candidates)

| Priority | Feature | Impact | Effort |
|----------|---------|--------|--------|
| P0 | Upgrade Iroh to 1.0.0 stable | Eliminates API churn, unlocks bearer token relay | Medium |
| P0 | NUT-20 signed mint quotes | Prevents token theft | Low |
| P1 | NUT-29 batch minting | Efficient share payout batching | Low |
| P1 | NUT-13 deterministic wallet derivation | Miner wallet recovery from seed | Medium |
| P1 | PoL implementation (per spec) | Market differentiator, trust/transparency | High |
| P1 | GUI phased reconnection | Resilient operator experience | Medium |
| P2 | BOLT12 melt (NUT-25) | Reusable payment offers, no invoice churn | Medium |
| P2 | Observability pipeline (tracing → OTel) | Production readiness | Medium |
| P2 | SQLite hot backup automation | Data safety | Low |
| P2 | NUT-22 blind auth for miner gating | Privacy-preserving access control | Medium |
| P3 | Async Lightning payments | Offline miner wallets | Medium |
| P3 | DATUM adapter | Expand beyond Sv2 pools | High |

### Monitor (Watch List)

- OCEAN ecash exploration (direct competition or collaboration)
- LDK splicing stabilization (channel management solution)
- NIP-60/61 adoption (Nostr distribution channel)
- Regulatory signals on ecash/mining pool classification
- Braidpool/P2Pool v2 progress (potential integration partners)
- CDK cdk-signatory maturity (hardware-backed mint signing)

## Confidence Notes

**High confidence**: Competitive landscape (hashpool lineage confirmed via shared developer repos), Cashu NUT ecosystem (spec-based), Iroh 1.0.0 release (official changelog), LDK/BOLT12 status (release notes verified).

**Medium confidence**: OCEAN hashrate figures (from web sources, may fluctuate), regulatory assessment (legal analysis not legal advice), DATUM vs Sv2 positioning (market still early).

**Speculative**: Cross-mint atomic swap timeline, hardware ecash wallet feasibility, NIP-60/61 adoption trajectory, whether OCEAN would ever add ecash.

## Delta from Previous Assessment (2026-06-05)

| Metric | Jun 5 | Jun 17 | Change |
|--------|--------|--------|--------|
| Repo crates | 12 | 16 | +4 (ehash-forge, ehash-spec, ehash-lnurl-proxy, refiner-fire) |
| Wiki concepts | 21 | 33 | +12 (fork mgmt, tranche calibration, PoL) |
| Wiki outputs | 8 | 19 | +11 (plans, specs, playbooks) |
| E2E tests | 8 | 12 | +4 (LNURL, Iroh admission, mobile) |
| Alignments | 8 | 10 | +2 (fork mgmt, regulatory posture) |
| Research gaps | 8 | 8 | Same count, different items (old gaps closed, new emerged) |
| Opportunities | 10 | 10 | Stable (some shipped, new identified) |
| Market gaps | 11 | 11 | Stable (new: Iroh 1.0.0, NUT-20/29, BOLT12 maturity) |
