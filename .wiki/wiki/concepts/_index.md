# Concepts Index

> Bounded ideas, each explainable in 1-3 pages.

Last updated: 2026-07-29

## Contents

### Tor / SOCKS5 onion dialing for LDK (2026-07-29)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [ldk-node-socks5-onion-dialing](ldk-node-socks5-onion-dialing.md) | ldk-node 0.7 can't dial .onion (to_socket_addrs rejects OnionV3, no upstream SOCKS); vendored-fork patch dials via tokio-socks → setup_outbound in do_connect_peer | ldk-node, tor, socks5, setup_outbound, tokio-socks | 2026-07-29 |
| [lightning-over-tor](lightning-over-tor.md) | Three modes (outbound/full/hybrid); pure-Tor reliability & force-close risks; Tor hides only node IP, not scid→UTXO/gossip/probing | tor, lightning, hybrid-mode, reliability, privacy | 2026-07-29 |

### LN node key backup — LDK & Core Lightning (2026-07-23)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [ldk-key-and-seed-management](ldk-key-and-seed-management.md) | ldk-node 64-byte seed sourcing (BIP39/raw/keys_seed/auto), derivation to BDK BIP84 wallet + KeysManager; auto-generated seeds are not BIP39-recoverable | ldk, seed, bip39, keys_seed, keysmanager | 2026-07-23 |
| [cln-hsm-secret-and-recovery](cln-hsm-secret-and-recovery.md) | CLN 32-byte hsm_secret = first 32 bytes of the BIP39 seed; round-trips to a 12/24-word mnemonic via hsmtool; recovers on-chain funds only | core-lightning, hsm_secret, hsmtool, bip39, codex32 | 2026-07-23 |
| [ldk-channel-state-persistence](ldk-channel-state-persistence.md) | LDK Persist/KVStore monitor persistence; SqliteStore/FS/VSS backends; monitor is source of truth, stale monitor = penalty loss | ldk, channel-monitor, persist, kvstore, vss | 2026-07-23 |
| [cln-channel-state-backup](cln-channel-state-backup.md) | CLN DB replication tiers (sqlite dual-file, backup plugin, postgres) + emergencyrecover/staticbackup last resort | core-lightning, backup, db-replication, emergency-recover | 2026-07-23 |
| [seed-backup-is-not-enough](seed-backup-is-not-enough.md) | Why the seed recovers on-chain only and stale channel state is toxic (penalty tx); SCB limits; seed-splitting is orthogonal | lightning, backup, stale-state, penalty, scb, contrarian | 2026-07-23 |

### Boltz.exchange — LN liquidity swaps & channel management (2026-07-07)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [boltz-exchange-liquidity-swaps](boltz-exchange-liquidity-swaps.md) | Boltz.exchange non-custodial atomic swap service for LN liquidity management. Three swap types (Submarine, Reverse, Chain), Taproot/MuSig2 architecture, Liquid Rebalancing Triangle, automated Boltz Client for CLN/LND, Boltz Pro negative-fee marketplace. | boltz, submarine-swap, channel-management, taproot, autoswap | 2026-07-07 |

### Ark/Bark integration — melt to VTXO (2026-06-27)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [ark-protocol-and-vtxos](ark-protocol-and-vtxos.md) | Ark L2 protocol: VTXOs as pre-signed off-chain transactions, round-based settlement, MuSig2, unilateral exit, clArk covenantless variant. Two implementations: Bark (Second, Rust, mainnet Jun 2026) and Arkade (Ark Labs, Go, alpha). | ark, vtxo, layer-2, musig2, bark | 2026-06-27 |
| [bark-melt-integration](bark-melt-integration.md) | How ehash users melt ecash into Bark VTXOs. CDK's MintPayment trait + cdk-bark-payment-processor (gRPC). barkd REST API. 0% fee same-ASP arkoor transfers. Mint holds VTXOs, miners hold ecash (no expiry). | bark, cashu, cdk, melt, ehash | 2026-06-27 |
| [ark-lightning-interop](ark-lightning-interop.md) | Ark↔Lightning via HTLC atomic swaps. Three models: native gateway (CLN on ASP), Boltz submarine swaps, channel factory. Supports pay+receive LN from Ark. BIP-321 unified URI. | ark, lightning, interop, htlc | 2026-06-27 |

### Lightning Service Providers (2026-06-22)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [lsps-protocol-stack](lsps-protocol-stack.md) | LSPS0/1/2/5 specification family: transport (JSON-RPC over BOLT8), channel purchase, JIT channels, webhooks. Finalized as bLIPs Dec 2024. | lsp, lsps, protocol, specifications | 2026-06-21 |
| [zero-conf-jit-channel-mechanics](zero-conf-jit-channel-mechanics.md) | How JIT channels work: HTLC interception, zero-conf trust model, LDK API (HTLCIntercepted event), MPP handling, fee calculation | zero-conf, jit-channels, htlc, ldk | 2026-06-21 |
| [lsp-economics-and-fee-models](lsp-economics-and-fee-models.md) | Fee comparison (Phoenix/Zeus/LSPS2), capital economics, sustainability evidence (Voltage/Mutiny shutdowns), two dominant pricing models | lsp, economics, fees, sustainability | 2026-06-21 |
| [lsp-landscape-and-market](lsp-landscape-and-market.md) | Historical arc 2018-2026, five competing approaches, ACINQ vs LSPS split, adjacent technologies (liquidity ads, splicing, channel factories) | lsp, market, history, evolution | 2026-06-21 |
| [lsp-trust-privacy-tradeoffs](lsp-trust-privacy-tradeoffs.md) | Eight criticisms: privacy erosion, centralization, vendor lock-in, SPOF, operational trust, zero-conf risk, capital inefficiency, censorship surface | lsp, privacy, trust, centralization | 2026-06-21 |
| [ldk-node-lsps-integration](ldk-node-lsps-integration.md) | LDK Node v0.7.0 LSPS1/2 client API, cdk-ldk-node integration gap (~50 lines), LSPS1 recommendation for ehash-mint | ldk-node, lsps, cdk-ldk-node, integration | 2026-06-21 |
| [lsp-selection-criteria](lsp-selection-criteria.md) | LSP evaluation framework (4 tiers), provider assessment (Olympus recommended, Blocktank uncertain, C= offline), capacity sizing (5-10M sat), multi-LSP strategy, alternatives comparison | lsp, selection, evaluation, zeus, capacity | 2026-06-22 |
| [ldk-splicing-status](ldk-splicing-status.md) | Splicing shipped LDK v0.2 (Nov 2025), splice_in/splice_out in LDK Node v0.7.0 (experimental), interop in progress, v0.3 hardening | ldk, splicing, channel-management | 2026-06-21 |
| [channel-factories-and-scaling](channel-factories-and-scaling.md) | Spillman channels (2013 one-way), SuperScalar (no-soft-fork LSP factory), Ark (mainnet), CTV timeout trees, covenant status | channel-factories, spillman, superscalar, scaling | 2026-06-21 |

### Regulatory classification (2026-06-05)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [ehash-regulatory-classification](ehash-regulatory-classification.md) | FinCEN money transmission analysis: administrator definition fit, integral-to-services defense, practical mitigation strategy, risk assessment | regulatory, FinCEN, MSB, compliance | 2026-06-05 |

### Mining pool payout economics & share tokenization (2026-06-05)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [mining-pool-payout-scheme-mathematics](mining-pool-payout-scheme-mathematics.md) | Formal math of PPS/FPPS/PPLNS/TIDES/SLICE/geometric/RPPLNS scoring; variance-maturity invariant; fee/risk spectrum | payout-schemes, mathematics, scoring | 2026-06-05 |
| [mining-pool-payout-attacks-and-risks](mining-pool-payout-attacks-and-risks.md) | Pool hopping, BWH, selfish mining, PPS bankruptcy, tokenization-specific attack vectors (short+BWH, stale replay, securities risk) | pool-attacks, security, game-theory | 2026-06-05 |
| [share-tokenization-landscape](share-tokenization-landscape.md) | Three layers (internal accounting → ecash tokens → institutional derivatives); scoring→token translation; hashpool vs ehash comparison | share-tokenization, ecash, landscape | 2026-06-05 |

### Ecash mint security / rate limiting / DoS protection (2026-06-05)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [ecash-mint-dos-threat-model](ecash-mint-dos-threat-model.md) | 8 attack vectors across 4 layers; privacy-rate-limiting impossibility; defense-in-depth architecture | security, DoS, threat-model | 2026-06-05 |
| [ecash-mint-rate-limiting-implementation](ecash-mint-rate-limiting-implementation.md) | Concrete tower-governor implementation guide mapping Nutshell defaults to axum middleware | rate-limiting, axum, tower-governor | 2026-06-05 |
| [cashu-blind-authentication](cashu-blind-authentication.md) | NUT-21/22 blind auth: protocol-native rate limiting via single-use anonymous tokens | cashu, NUT-22, authentication | 2026-06-05 |

### Cashu NUT compliance (2026-06-05)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [cashu-nut-compliance-checklist](cashu-nut-compliance-checklist.md) | Complete NUT compliance checklist for ecash mints: mandatory/optional classification, CDK auto-handling, pitfalls, testing paths | cashu, NUT, compliance, ecash | 2026-06-05 |

### Tranche difficulty calibration & economics (2026-06-17)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [tranche-difficulty-band-calibration](tranche-difficulty-band-calibration.md) | Share probability math, SV2 difficulty semantics, absolute vs relative bands, balanced issuance calibration, 5-tranche design (Iron/Bronze/Silver/Gold/Firstfruit), attack surfaces, concrete hardware-class share rates | tranche, difficulty, calibration, share-probability, balanced-issuance, sv2 | 2026-06-17 |

### Tranche configuration UI/UX patterns (2026-06-06)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [tranche-configuration-ui-patterns](tranche-configuration-ui-patterns.md) | Two-mode architecture (wizard for setup, table+panel for management), component patterns, cognitive constraints, mobile adaptation, quantitative benchmarks | ui-patterns, tranche, configuration, ux | 2026-06-06 |
| [tranche-configuration-mobile-patterns](tranche-configuration-mobile-patterns.md) | Mobile-specific: card stacks, bottom-sheet editing, numeric steppers over sliders, touch-optimized validation, bottom-anchored actions | mobile, tranche, touch, responsive | 2026-06-06 |
| [financial-modeling-interface-evolution](financial-modeling-interface-evolution.md) | VisiCalc→Lotus→Excel→Bloomberg→embedded fintech arc; lessons for ehash tranche UI | history, financial-ui, evolution | 2026-06-06 |

### egui Theming & Modern UI Patterns (2026-07-07)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [egui-theming-and-style-system](egui-theming-and-style-system.md) | Style→Visuals→Widgets hierarchy, 5 states × 6 properties, ThemePreference API, Frame container, crate landscape comparison | egui, theming, style, visuals | 2026-07-07 |
| [egui-css-styling-roadmap-and-future](egui-css-styling-roadmap-and-future.md) | emilk's roadmap: per-widget WidgetStyle (done), Classes (0.35), ThemePlugin (PR #8153), CSS rule engine (future). Pre-interaction paradigm shift | egui, css, roadmap, theme-plugin, classes | 2026-07-07 |
| [egui-modern-ui-design-patterns](egui-modern-ui-design-patterns.md) | Cards (Frame+shadow+radius), flexbox (egui_flex), typography, spacing, dynamic state styling, dashboard composition, component libraries | egui, ui-design, cards, dashboard | 2026-07-07 |
| [egui-styling-limitations-and-workarounds](egui-styling-limitations-and-workarounds.md) | Seven limitations (no per-widget types, no cascading, primitive animations, no effects). Iced comparison. Workaround strategy | egui, limitations, workarounds | 2026-07-07 |
| [egui-theming-ehash-forge-guide](egui-theming-ehash-forge-guide.md) | Integration guide: catppuccin-egui for immediate palette, card Frame helpers, egui-elegance for progressive widget replacement. Per-widget mapping | egui, ehash-forge, integration | 2026-07-07 |

### ehash-gui daemon manager (2026-06-02)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [egui-daemon-dashboard-architecture](egui-daemon-dashboard-architecture.md) | egui app structure, worker-channel pattern, tokio integration, panel layout for daemon dashboard | egui, eframe, tokio, architecture | 2026-06-02 |
| [remote-connectivity-options](remote-connectivity-options.md) | SSH (openssh) vs Iroh (irpc) for remote daemon control; DaemonController trait design | ssh, iroh, remote, networking | 2026-06-02 |
| [rust-process-supervision](rust-process-supervision.md) | process-wrap spawning, watchexec-supervisor state machine, graceful shutdown ordering, log streaming | process-management, supervision | 2026-06-02 |
| [multi-slot-orchestration](multi-slot-orchestration.md) | 4-slot parallel stacks: port allocation (portalloc blocks), data isolation, dependency DAG, shared resources | orchestration, slots, ports | 2026-06-02 |
| [json-state-persistence](json-state-persistence.md) | config.json + state.json schema, atomic writes (tempfile), startup recovery, keyring credentials | persistence, json, config | 2026-06-02 |
| [gui-reconnection-architecture](gui-reconnection-architecture.md) | GUI as client not owner; logs to files, PID validation, optional supervisor, phased reconnection | reconnection, supervisor, logs | 2026-06-02 |

### LNURL gap-closing follow-ups (2026-05-28, round 3)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [bip-322-signing-for-ocean](bip-322-signing-for-ocean.md) | OCEAN registration: bip322 crate covers BIP-322+BIP-137; ldk-node has no usable signer — upstream PR or side-channel seed | bip322, ocean, signing | 2026-05-28 |
| [lud-21-payment-verification](lud-21-payment-verification.md) | Optional verify URL on the callback; desc_hash-binding prevents cross-invoice probing; Alby & Phoenix call it | lnurl, lud-21, verify | 2026-05-28 |
| [lightning-address-domain-and-https](lightning-address-domain-and-https.md) | NixOS+Caddy+ACME wiring; staging during bring-up; stock NixOS Caddy lacks DNS plugins | nixos, caddy, acme, letsencrypt | 2026-05-28 |
| [ldk-node-payment-event-glue](ldk-node-payment-event-glue.md) | One Event::PaymentReceived for both BOLT11+BOLT12; cdk-ldk-node already broadcasts a unified PaymentIdentifier | ldk-node, cdk-ldk-node, event-handler | 2026-05-28 |
| [mint-liquidity-threshold-tuning](mint-liquidity-threshold-tuning.md) | Calle's ecash-pol monthly epochs + 1% LN float; OCEAN 2^20-sat dust anchor; Braiins UI default not public | mint-operations, threshold, ecash-pol | 2026-05-28 |

### LNURL / Lightning Address / payment-receiving (2026-05-28, round 2)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [lnurl-pay-spec](lnurl-pay-spec.md) | LUD-06 wire flow + description_hash binding (load-bearing security property) | lnurl, lud-06, spec | 2026-05-28 |
| [lightning-address](lightning-address.md) | LUD-16: user@domain → .well-known/lnurlp; the format Braiins payouts use | lnurl, lud-16, lightning-address | 2026-05-28 |
| [lnurl-payments-implementation-rust](lnurl-payments-implementation-rust.md) | Rust recipe over cdk-ldk-node: axum + lnurl-rs + Bolt11InvoiceDescription::Hash | rust, ldk-node, implementation | 2026-05-28 |
| [bolt12-vs-lnurl-receive-rails](bolt12-vs-lnurl-receive-rails.md) | Why e# needs both rails: OCEAN=BOLT12-only, Braiins=Lightning-Address-only | bolt12, lnurl, decision | 2026-05-28 |
| [mining-pool-ln-payout-flows](mining-pool-ln-payout-flows.md) | OCEAN per-block BOLT12+BIP-322 vs Braiins threshold Lightning Address (via Voltage) | mining-pool, ocean, braiins | 2026-05-28 |
| [lnurl-extensions-and-pitfalls](lnurl-extensions-and-pitfalls.md) | LUD-09/12/18, LUD-03 k1-bearer, common implementation traps (hash byte-identity, msat) | lnurl, extensions, pitfalls | 2026-05-28 |

### Deployment tooling (2026-05-27, round 1)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [building-and-packaging-ehash](building-and-packaging-ehash.md) | Three artifact strategies (Nix OCI, Dockerfile, cargo-dist) for the multi-binary Rust+Nix workspace | nix, rust, packaging | 2026-05-27 |
| [systemd-units-and-hardening](systemd-units-and-hardening.md) | Running the e# daemons as hardened systemd services: StateDirectory, sandboxing, SIGTERM/crash-loop pitfalls | systemd, hardening | 2026-05-27 |
| [container-orchestration-options](container-orchestration-options.md) | Quadlet vs Compose vs Kubernetes; native systemd/Quadlet is the right tier, K8s over-provisioned | orchestration, quadlet | 2026-05-27 |
| [nixos-deployment](nixos-deployment.md) | NixOS module (package+options+unit) + deploy-rs/colmena/nixos-rebuild + nix copy for non-NixOS | nix, nixos, deploy-rs | 2026-05-27 |
| [secrets-management](secrets-management.md) | Keep Noise key/mint seed/RPC password out of the world-readable Nix store via sops-nix + LoadCredential | secrets, sops-nix | 2026-05-27 |
| [bitcoin-lightning-mint-operations](bitcoin-lightning-mint-operations.md) | Running bitcoind, the CDK mint, and the LDK node in production (units, config, RPC, keyset rotation) | bitcoind, cdk, ldk | 2026-05-27 |
| [stateful-data-backups-and-custody](stateful-data-backups-and-custody.md) | Three loss domains: bitcoind (rederivable), SQLite keyset DB, LDK channel state (atomic persistence) | backups, ldk, sqlite | 2026-05-27 |
| [observability-and-logging](observability-and-logging.md) | tracing JSON logs → OpenTelemetry + Prometheus/Grafana; pin OTel crate versions | observability, tracing | 2026-05-27 |
| [cicd-pipeline](cicd-pipeline.md) | The missing CI: fmt/clippy/test + Nix cache + cargo-deny + cargo-dist release, with submodules | ci-cd, github-actions | 2026-05-27 |
| [reverse-proxy-and-network-exposure](reverse-proxy-and-network-exposure.md) | TLS-proxy the HTTP Cashu API + LNURL endpoints; the Noise Sv2 port isn't HTTP and must be firewalled | reverse-proxy, tls | 2026-05-27 |

### Machine migration via Iroh (2026-06-17)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [machine-migration-via-iroh](machine-migration-via-iroh.md) | Full migration playbook: copy Iroh key + state, clients auto-reconnect via discovery. ~15-25s LAN downtime. JDC solo-mines during gap. 10K share buffer prevents loss. | migration, iroh, ldk, sv2, operations | 2026-06-17 |

### Fork management & maintenance (2026-06-17)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [fork-submodule-maintenance-patterns](fork-submodule-maintenance-patterns.md) | Five established patterns for maintaining forked dependencies: merging-rebase, vendor branch, trunk+LTS fork, graduated integration, classify+track | fork-management, git-submodules, patterns | 2026-06-17 |
| [fork-sync-automation](fork-sync-automation.md) | Automating the fork sync lifecycle from detection through rebase to PR creation, with Gitea-compatible tooling | automation, renovate, gitea-actions | 2026-06-17 |
| [llm-assisted-fork-rebase](llm-assisted-fork-rebase.md) | Using Claude Code for rebasing forked dependencies onto restructured upstreams: understand-spec-port-verify cycle | llm, claude-code, rebase | 2026-06-17 |
| [cargo-patch-failure-modes](cargo-patch-failure-modes.md) | Six failure modes when maintaining Rust forks via [patch]: silent bypass, diamond deps, trait coherence, API drift, feature unification, FFI ODR | cargo, rust, diagnostics | 2026-06-17 |

## Categories

- **ark-bark**: ark-protocol-and-vtxos, bark-melt-integration, ark-lightning-interop
- **lsp**: lsps-protocol-stack, zero-conf-jit-channel-mechanics, lsp-economics-and-fee-models, lsp-landscape-and-market, lsp-trust-privacy-tradeoffs, ldk-node-lsps-integration, ldk-splicing-status, channel-factories-and-scaling
- **machine-migration**: machine-migration-via-iroh
- **fork-management**: fork-submodule-maintenance-patterns, fork-sync-automation, llm-assisted-fork-rebase, cargo-patch-failure-modes
- **mining-economics**: mining-pool-payout-scheme-mathematics, mining-pool-payout-attacks-and-risks, share-tokenization-landscape
- **lnurl-spec**: lnurl-pay-spec, lightning-address, lnurl-extensions-and-pitfalls, lud-21-payment-verification
- **lnurl-impl-and-decision**: lnurl-payments-implementation-rust, bolt12-vs-lnurl-receive-rails, mining-pool-ln-payout-flows, ldk-node-payment-event-glue, mint-liquidity-threshold-tuning, bip-322-signing-for-ocean
- **lnurl-hosting**: lightning-address-domain-and-https
- **build-release**: building-and-packaging-ehash, cicd-pipeline
- **service-runtime**: systemd-units-and-hardening, container-orchestration-options, nixos-deployment
- **security**: secrets-management, reverse-proxy-and-network-exposure, ecash-mint-dos-threat-model, ecash-mint-rate-limiting-implementation, cashu-blind-authentication
- **domain-ops**: bitcoin-lightning-mint-operations, stateful-data-backups-and-custody
- **observability**: observability-and-logging
- **tranche-calibration**: tranche-difficulty-band-calibration
- **tranche-ui**: tranche-configuration-ui-patterns, tranche-configuration-mobile-patterns, financial-modeling-interface-evolution

## Recent Changes

- 2026-06-27: 3 new concept articles — Ark protocol/VTXOs, Bark melt integration for ehash, Ark↔Lightning interop (8 deep agents, 5 sources ingested from ~40 found)
- 2026-06-21: 8 new concept articles — LSPS protocol stack, zero-conf/JIT mechanics, LSP economics, LSP landscape/market, LSP trust/privacy trade-offs, LDK Node LSPS integration, LDK splicing status, channel factories/Spillman/SuperScalar (8 deep + 3 gap-closing agents, 10 sources ingested)
- 2026-06-17: 1 new concept article — machine migration via Iroh playbook (5 research agents, 5 sources ingested)
- 2026-06-17: 4 new concept articles — fork submodule maintenance patterns, fork sync automation, LLM-assisted fork rebase, cargo [patch] failure modes (5 research agents, 8 sources ingested)
- 2026-06-17: 1 new concept article — tranche difficulty band calibration (5 research agents, 5 sources ingested: Rosenfeld 2011, Schrijvers et al. 2016, OCEAN DATUM vardiff, SV2 target formulas, Chang SWH 2020)
- 2026-06-06: 3 new concept articles — tranche configuration UI patterns, mobile patterns, financial interface evolution (8 deep agents, 10 sources ingested)
- 2026-06-05: 3 new concept articles — mining pool payout mathematics, payout attacks & risks, share tokenization landscape (5 agents, 8 sources)
- 2026-06-05: 3 new concept articles — ecash mint DoS threat model, rate limiting implementation guide, Cashu blind authentication (NUT-21/22)
- 2026-06-05: 1 new concept article — Cashu NUT compliance checklist (deep research: 8 parallel agents, 6 sources ingested)
- 2026-05-28 (round 3 / gap-closing): 5 new concept articles closing the LNURL playbook's remaining gaps; bidirectional See Also updates into secrets-management, mining-pool-ln-payout-flows, lnurl-payments-implementation-rust, reverse-proxy-and-network-exposure
- 2026-05-28 (round 2): 6 concept articles for the LNURL / Lightning Address research
- 2026-05-27 (round 1): 10 concept articles for the deployment-tooling research
