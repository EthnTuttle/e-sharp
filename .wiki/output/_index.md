# Outputs Index

> Generated artifacts (playbooks, reports, summaries).

Last updated: 2026-06-17

## Contents

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [assess-ehash-2026-06-05.md](assess-ehash-2026-06-05.md) | Full gap analysis: repo vs wiki vs market. 8 alignments, 8 research gaps, 10 opportunities, 11 market gaps | assessment, gap-analysis, competitive | 2026-06-05 |
| [playbook-ehash-gui-daemon-manager-2026-06-02.md](playbook-ehash-gui-daemon-manager-2026-06-02.md) | Implementation playbook: egui daemon manager with SSH/Iroh, 4 slots, JSON persistence | playbook, egui, gui, orchestration | 2026-06-02 |
| [plan-ehash-rustdoc-spec-2026-06-02.md](plan-ehash-rustdoc-spec-2026-06-02.md) | Spec plan: document ehash as a hostable rustdoc specification | plan, spec, rustdoc | 2026-06-02 |
| [plan-iroh-transport-ehash-2026-06-02.md](plan-iroh-transport-ehash-2026-06-02.md) | Integration plan: cherry-pick iroh QUIC transport from average-gary/sv2-apps into ehash (6 phases) | plan, iroh, transport, sv2 | 2026-06-02 |
| [spec-sv2-apps-fork-rewrite-2026-06-04.md](spec-sv2-apps-fork-rewrite-2026-06-04.md) | Rewrite spec: all 9 fork features documented for clean port onto sv2-apps v0.5.0 | spec, sv2, rewrite, ehash-mint, iroh | 2026-06-04 |
| [adr-ehash-mobile-app-2026-06-06.md](adr-ehash-mobile-app-2026-06-06.md) | ADR: 6 decisions for e# mobile companion app — Rust core (CDK+Iroh) via UniFFI, native Kotlin/Compose, QR onboarding, daemon-as-proxy | adr, mobile, android, iroh, cdk, uniffi | 2026-06-06 |
| [playbook-tranche-config-ui-2026-06-06.md](playbook-tranche-config-ui-2026-06-06.md) | Playbook: tranche configuration UI design — two-mode architecture, component patterns, cognitive constraints, mobile adaptation, benchmarks | playbook, ui, tranche, egui, mobile | 2026-06-06 |
| [plan-shared-state-hermes-phone-control-2026-06-07.md](plan-shared-state-hermes-phone-control-2026-06-07.md) | Plan: shared state layer between egui GUI + Hermes phone agent — state schema v2, nono profile, ehash-ops skill, health cron | plan, hermes, agentnoise, gui, shared-state | 2026-06-07 |
| [spec-iroh-unified-connectivity-2026-06-07.md](spec-iroh-unified-connectivity-2026-06-07.md) | Spec: unified Iroh connectivity — JDC, Mint, Translator, Hashboard, Mobile. irpc services, ALPN routing, admission, QR pairing, SV2-over-Iroh | spec, iroh, connectivity, irpc, mobile, hashboard | 2026-06-07 |
| [plan-lnurl-ehash-mint-2026-06-08.md](plan-lnurl-ehash-mint-2026-06-08.md) | Plan: add Lightning Address (LNURL-pay LUD-06/16) to ehash-mint for Braiins payouts. 5 phases: core endpoints, event glue, LUD-21 verify, deployment, E2E test | plan, lnurl, lightning-address, ehash-mint, braiins | 2026-06-08 |
| [plan-lnurl-iroh-proxy-e2e-2026-06-08.md](plan-lnurl-iroh-proxy-e2e-2026-06-08.md) | Plan: standalone ehash-lnurl-proxy on VPS connects to home mint via Iroh for invoice generation. Decouples HTTPS from home network. Full-stack E2E tests. | plan, lnurl, iroh, proxy, e2e, deployment | 2026-06-08 |
| [plan-tranche-config-endpoint-2026-06-13.md](plan-tranche-config-endpoint-2026-06-13.md) | Plan: read-only GET /v1/tranches endpoint exposing difficulty-band config (raw + computed display values), plus tranche_index in lifecycle response. Wire GUI forge to real data. | plan, api, tranche, ehash-mint, gui | 2026-06-13 |
| [plan-mainnet-hashboard-stack-orchestration-2026-06-13.md](plan-mainnet-hashboard-stack-orchestration-2026-06-13.md) | Plan: mainnet Hashboard stack orchestration — external bitcoind (Nix user systemd), CDK-LDK as critical wallet service, OS keyring credentials, sync-gated startup, no-blind-restart policy, graceful LDK shutdown | plan, mainnet, orchestration, ldk, wallet, systemd, credentials | 2026-06-13 |
| [spec-ehash-pol-implementation-2026-06-15.md](spec-ehash-pol-implementation-2026-06-15.md) | Spec: ehash PoL implementation — AuditBundle data model, Nostr kind:38383 publication, /v1/audit endpoint, ehash-cli verification, DLEQ checking, pre-commitment events | spec, pol, proof-of-liabilities, nostr, audit, verification | 2026-06-15 |
| [plan-close-deployment-gaps-2026-06-16.md](plan-close-deployment-gaps-2026-06-16.md) | Plan: close mainnet deployment gaps — Iroh accept loop (keystone), SV2-over-Iroh for Translator, GUI LN channel management, LNURL proxy deployment. 5 phases. | plan, iroh, sv2, lnurl, gui, lightning, deployment | 2026-06-16 |
| [spec-ehash-pol-tranches-2026-06-16.md](spec-ehash-pol-tranches-2026-06-16.md) | Spec: PoL for multi-tranche ehash — one SMT per keyset, rotation envelope (kind:38386), share-log commitments for weighted-ratio verification, orphan dual-publication | spec, pol, tranches, nostr, share-log, verification | 2026-06-16 |
| [plan-gui-features-review-roadmap-2026-06-17.md](plan-gui-features-review-roadmap-2026-06-17.md) | Plan: Hashboard GUI comprehensive review — current state audit (what's done vs planned), 6-phase roadmap for miner-side Iroh experience | plan, gui, hashboard, review, roadmap, iroh | 2026-06-17 |
| [plan-setup-wizard-2026-06-17.md](plan-setup-wizard-2026-06-17.md) | Plan: Setup wizard for first-run daemon configuration — 5-step guided setup when ehash-mint/translator not detected, binary discovery, unit generation, credential setup | plan, gui, wizard, setup, systemd, onboarding | 2026-06-17 |
| [playbook-fork-submodule-maintenance-2026-06-17.md](playbook-fork-submodule-maintenance-2026-06-17.md) | Playbook: maintaining forked submodules with LLM tooling — classification, detection automation, four-phase rebase workflow, verification pipeline | playbook, fork-management, llm, rebase, automation | 2026-06-17 |
