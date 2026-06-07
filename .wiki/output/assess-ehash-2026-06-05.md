---
title: "Repo Assessment: e# (ehash) vs Wiki Knowledge vs Market"
type: comparison
sources: [egui-daemon-dashboard-architecture, remote-connectivity-options, rust-process-supervision, multi-slot-orchestration, json-state-persistence, gui-reconnection-architecture, ehash-deployment-playbook, ehash-lnurl-payment-receiving, building-and-packaging-ehash, systemd-units-and-hardening, nixos-deployment, secrets-management, bitcoin-lightning-mint-operations, observability-and-logging, cicd-pipeline, bolt12-vs-lnurl-receive-rails, lnurl-payments-implementation-rust, mining-pool-ln-payout-flows]
generated: 2026-06-05
---

# e# (ehash) vs Wiki Knowledge Base vs Market

## Executive Summary

ehash is a first-mover in "Cashu ecash tokens for Stratum V2 mining shares" with one direct competitor (Hashpool). The repo is technically mature -- 16 E2E tests, a full keyset lifecycle state machine, Lightning melt flow, and solo/pool dual-mode operation. The local wiki covers deployment (DevOps, NixOS, systemd), LNURL payment-receiving, and GUI tooling -- but has **zero coverage** of the core protocol domains: ecash security, Cashu NUT compliance, competitive landscape, mining economics, and regulatory risk.

The most critical gaps are operational: no rate limiting, no CI pipeline for tests, no proof-of-reserves mechanism, and uncertain regulatory classification. The most impactful opportunities are: LSP integration for reliable Lightning melts, BOLT12 offer destinations for automated payouts, and firmware/proxy integration as a distribution channel.

The wiki has researched deployment tooling that the repo hasn't yet implemented (NixOS modules, systemd hardening, sops-nix secrets, CI pipeline), representing concrete "wiki knows it, repo doesn't do it" opportunities ready for implementation.

## Repo Overview

- **What it is**: Cashu ecash mint issuing tokens to Bitcoin miners proportional to their Stratum V2 mining shares, redeemable via Lightning
- **Tech stack**: Rust 1.88, CDK (Cashu Development Kit), LDK-node 0.7, Stratum V2 (SRI-based), tokio/axum, SQLite, Nix flake
- **Key features**:
  1. Sv2 share reporting protocol (5 custom messages over Noise NX)
  2. Keyset lifecycle state machine (Active → Calculating → Melting → Expired)
  3. Orphan detection with double-orphan bucketing
  4. BOLT12 payment-triggered keyset rotation
  5. Lightning melt flow (ehash → sat via LDK)
  6. Solo mining fallback (auto-switches when pool unreachable)
  7. NUT-28-style pubkey-authenticated quote discovery
  8. Difficulty tranches for tiered hashrate accounting
  9. CLI wallet (mint, send, receive, melt)
  10. Dev environment orchestrator (ehash-dev, 9 services)

## Alignment (Repo + Wiki Agree)

| Feature | Repo Implementation | Wiki Research | Assessment |
|---------|-------------------|---------------|------------|
| LDK-node for Lightning | Embedded LDK 0.7 with BOLT12 offers | `bitcoin-lightning-mint-operations` covers LDK operational concerns | Aligned. Wiki notes persistence risks that repo handles via CDK-LDK integration |
| Deployment architecture | ehash-dev orchestrates 9 services | `ehash-deployment-playbook` synthesizes NixOS+systemd path | Aligned. Wiki's recommended approach (Nix module + deploy-rs) is ready to implement |
| Secrets management | Config file with hex keys | `secrets-management` recommends sops-nix + LoadCredential | Wiki ahead. Repo stores secrets in plaintext TOML. Gap identified. |
| Observability | Basic tracing via `tracing` crate | `observability-and-logging` details OTel + Prometheus setup | Wiki ahead. Repo has no structured metrics export. |
| LNURL payment receiving | Not implemented (BOLT12 only) | `ehash-lnurl-payment-receiving` has full implementation recipe | Wiki ahead. Needed for Braiins pool compatibility. |
| Reverse proxy / TLS | HTTP API on localhost only | `reverse-proxy-and-network-exposure` covers Caddy + TLS | Wiki ahead. Production deployments need TLS-terminated API. |
| GUI tooling | ehash-dev TUI via mprocs | `ehash-gui-daemon-manager` topic + playbook | Wiki ahead. Full egui architecture researched, blocked on sv2 0.5.0 rebase. |
| Process supervision | ProcessHandle with SIGTERM/graceful stop | `rust-process-supervision` covers process-wrap + watchexec-supervisor | Wiki ahead. Recommends process-group spawning and log-to-files pattern. |

## Research Gaps (Repo Does It, Wiki Doesn't Cover)

| Repo Feature | What's Missing from Wiki | Suggested Research |
|-------------|--------------------------|-------------------|
| Keyset lifecycle state machine | No wiki coverage of ecash keyset management patterns or state machine design | `/wiki:research "Cashu keyset rotation and lifecycle management patterns"` |
| Orphan detection + double-orphan bucketing | No coverage of Bitcoin chain reorganization handling in ecash mints | `/wiki:research "blockchain reorganization handling in custodial systems"` |
| Difficulty tranches | No coverage of tiered hashrate accounting or mining economics | `/wiki:research "mining pool payout schemes PPLNS PPS FPPS economics"` |
| CDK integration / custom payment method | No wiki coverage of CDK internals or custom Cashu payment method patterns | `/wiki:research "CDK Cashu Development Kit custom payment methods"` |
| Sv2 Noise NX listener | No coverage of Noise protocol implementation, certificate rotation | `/wiki:research "Noise protocol framework NX handshake Stratum V2 security"` |
| NUT-28 Schnorr auth for quotes | No coverage of Cashu NUT specifications or compliance | `/wiki:research "Cashu NUT specifications compliance checklist"` |
| ehash-jdc share buffering | No coverage of JDC architecture, reconnection, fallback file buffer | Low priority -- implementation-specific |
| Solo mining mode + ChainTipUpdate | No coverage of solo mining economics or coinbase tracking | Covered by keyset lifecycle research above |

## Opportunities (Wiki Knows It, Repo Doesn't Do It)

| Wiki Knowledge | Potential Feature | Priority | Complexity |
|---------------|------------------|----------|-----------|
| NixOS module + deploy-rs (`nixos-deployment`) | Declarative production deployment | High | Medium |
| systemd hardening (`systemd-units-and-hardening`) | Hardened service units with StateDirectory + sandboxing | High | Low |
| sops-nix secrets (`secrets-management`) | Encrypted secrets, not plaintext config | High | Low |
| CI pipeline (`cicd-pipeline`) | Automated fmt/clippy/test on push | High | Low |
| OTel + Prometheus (`observability-and-logging`) | Structured metrics, Grafana dashboards | Medium | Medium |
| LNURL/Lightning Address (`ehash-lnurl-payment-receiving`) | Accept Braiins-style pool payouts | Medium | Medium |
| Container/Quadlet packaging (`container-orchestration-options`) | OCI image for non-NixOS deployment | Medium | Medium |
| Stateful backups (`stateful-data-backups-and-custody`) | Automated SQLite + LDK channel backup | Medium | Low |
| egui daemon manager (`ehash-gui-daemon-manager`) | Visual process management with remote control | Low (blocked) | High |
| Reverse proxy + TLS (`reverse-proxy-and-network-exposure`) | Production HTTPS for Cashu API | Medium | Low |

## Market Gaps (Neither Covers, But Market Does)

| Capability | Who Has It | Relevance | Notes |
|-----------|-----------|-----------|-------|
| Rate limiting / DoS protection | Standard practice (NUT-22 BATs) | **Critical** | ehash has zero rate limiting on any endpoint |
| Proof of reserves / audit | Best practice for custodial ecash | **Critical** | Miners need to verify backing exists |
| LN payment retry with idempotency | Standard practice for automated LN | **Important** | Single attempt, no retry on melt failure |
| LSP integration (LSPS2) | Specs finalized, LDK supports | **Important** | Solves inbound liquidity for embedded LDK |
| BOLT12 offer as melt destination | OCEAN uses this pattern | **Important** | Miners register once, get paid automatically |
| NUT-17 WebSocket subscriptions | Cashu standard | **Important** | Eliminates polling for quote/melt status |
| Security audit of CDK fork | Best practice pre-launch | **Critical** | First high-value Cashu deployment |
| Legal opinion on money transmission | FinCEN CVC guidance | **Critical** | Existential risk if classified as MSB |
| Firmware integration (Braiins OS) | Braiins ecosystem | High (distribution) | Plugin for existing mining firmware |
| Enterprise audit trail / SOC 2 | DMND pool has it | Medium | Required for institutional miners |
| Multi-mint interop (NUT-15) | Cashu ecosystem | Low | ehash tokens in broader ecash economy |

## Competitive Landscape

| Competitor/Tool | Overlap with ehash | Unique Features | Weaknesses |
|----------------|------------------|----------------|-----------|
| **Hashpool** (vnprc, active) | Very High -- same concept, same "ehash" name, same CDK/SRI stack | Full pool replacement (forked SRI), web dashboard, proxy-side wallet with blinded messages in shares, luck risk model | Requires modified miner proxy, IS the pool (not pool-agnostic), no standalone wallet, no Lightning melt, less mature lifecycle |
| **OCEAN** (production) | Medium -- same sovereignty goals | Non-custodial (direct coinbase payouts), DATUM templates, BOLT12 payouts, no custody at all | Minimum 0.01 BTC on-chain threshold, no sub-threshold solution, no token transferability |
| **Braiins Pool** (production) | Low -- traditional pool + LN payouts | FPPS (guaranteed payout), firmware ecosystem, massive hashrate, institutional reliability | Full custody, KYC, minimum thresholds, no privacy |
| **DMND Pool** (production Sv2) | Low-Medium -- validates Sv2 approach | First production Sv2 pool, SOC 2 ready, SLICE payouts | Traditional pool model, no ecash innovation |
| **Luxor** (hashrate derivatives) | Conceptual adjacency | OTC hashrate forwards, $500M+ volume | Traditional finance instruments, not ecash, institutional only |
| **Fedimint** (active platform) | Low -- different ecash model | Federated custody (multi-guardian), community governance | Requires federation setup, no mining-specific integration, tokens backed by deposits not work |

## Emerging Trends

| Trend | State | ehash Action |
|-------|-------|-------------|
| **Stratum V2 adoption** | Early production (DMND live) | Continue -- validates the bet. Track DMND compatibility. |
| **BOLT12 ecosystem** | Late beta (Ocean, Phoenix, LDK support) | Prioritize -- add BOLT12 offer as melt destination |
| **LSP specs (LSPS2)** | Finalized, implementations maturing | Plan integration -- solves melt liquidity automatically |
| **Cashu NUT growth** (31 specs) | Moderately mature protocol | Integrate -- ensure NUT-12 DLEQ, NUT-11 P2PK, NUT-17 WS |
| **Ark protocol** | Early production (Arkade live) | Monitor -- potential future melt rail alongside Lightning |
| **Silent Payments (BIP-352)** | Experimental wallet support | Monitor -- relevant if on-chain payouts added |
| **Hashrate tokenization** | ehash is first-mover | Move fast -- no direct competition yet beyond Hashpool |
| **Nostr integration** | Minimal in mining | Monitor -- NUT-27 wallet backup is worth supporting |
| **ZK mining proofs** | Research only | Ignore for now |

## Recommended Actions

### Critical (Pre-Production)

1. **Rate limiting**: Add `tower-governor` on HTTP endpoints + max connections on Sv2 listener. Consider NUT-22 BATs for abuse prevention.
2. **Legal opinion**: Get FinCEN/MSB analysis before public launch. The "miner redeems own work" argument is strong but untested.
3. **Security audit**: CDK fork + ehash-mint should be audited. First high-value Cashu deployment.
4. **Verify DLEQ active**: Confirm CDK mint builder generates DLEQ proofs (NUT-12). Without this, miners can't verify token legitimacy offline.

### Important (Near-Term)

5. **CI pipeline**: `/wiki:research` already done → implement `just ci` in GitHub Actions (fmt + clippy + test + cargo-deny).
6. **sops-nix secrets**: Replace plaintext config hex keys with encrypted secrets via sops-nix.
7. **LN retry logic**: Wrap melt payment in 2-3 attempt retry with exponential backoff + payment-hash deduplication.
8. **Proof of reserves endpoint**: `/v1/audit` returning signed summaries of keyset backing per lifecycle state.
9. **BOLT12 melt destinations**: Let miners register a BOLT12 offer for automated recurring payouts.
10. **NUT-17 WebSockets**: Real-time notifications for quote status, keyset state changes.

### Medium-Term

11. **LNURL payment receiving**: Implement the recipe in `ehash-lnurl-payment-receiving` wiki topic for Braiins pool compatibility.
12. **NixOS deployment module**: Follow `nixos-deployment` wiki article to create a production flake module.
13. **LSP integration**: Add LSPS2 JIT channel support to the embedded LDK node.
14. **Observability**: OTel spans + Prometheus metrics per wiki `observability-and-logging` article.
15. **Hashpool differentiation**: Clarify public messaging on architectural difference (pool-agnostic middleware vs full pool replacement).

### Monitor

16. **Ark protocol**: If CDK adds Ark payment method, evaluate as alternative melt rail.
17. **Firmware integration**: Explore Braiins OS plugin as distribution channel when product is stable.
18. **NUT-15 multi-mint**: Enable ehash tokens to participate in cross-mint payments.
19. **DMND pool compatibility**: Ensure ehash can connect to DMND as a vanilla Sv2 pool.

## Confidence Notes

- **High confidence**: Repo feature inventory (read source directly), wiki coverage map (read all articles), Hashpool as competitor (active repo with public code), Cashu NUT compliance gaps (cross-referenced CDK source with spec).
- **Medium confidence**: Regulatory risk assessment (no legal analysis, based on public FinCEN guidance), DMND pool architecture (limited public docs), market size for hashrate tokenization.
- **Lower confidence**: Timeline estimates for Ark/Silent Payments/LSP production readiness, firmware integration feasibility, institutional miner interest in ecash payouts.
