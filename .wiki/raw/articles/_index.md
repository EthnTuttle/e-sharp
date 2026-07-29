# Articles Index

> Guides, official docs, blog posts, and industry reports.

Last updated: 2026-07-29

## Contents

### Tor / SOCKS5 Onion Dialing for LDK (2026-07-29)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [2026-07-29-ldk-server-tor-config](2026-07-29-ldk-server-tor-config.md) | ldk-server's official [tor] proxy_address: onion-only SOCKS5 routing + external hidden service inbound | ldk-server, tor, socks5, proxy | 2026-07-29 |
| [2026-07-29-ldk-node-tor-issues-178-834](2026-07-29-ldk-node-tor-issues-178-834.md) | ldk-node has no native Tor (#178 open); #834 fork adds TorConfig but leaks HTTP over clearnet | ldk-node, tor, feature-request, fork | 2026-07-29 |
| [2026-07-29-tokio-socks-and-net-tokio-seam](2026-07-29-tokio-socks-and-net-tokio-seam.md) | tokio-socks Socks5Stream remote resolution + lightning-net-tokio setup_outbound(std TcpStream) seam | tokio-socks, lightning-net-tokio, setup_outbound | 2026-07-29 |
| [2026-07-29-bolt7-onion-addr-socks5-rfc1928](2026-07-29-bolt7-onion-addr-socks5-rfc1928.md) | BOLT #7 addr descriptor types, Tor v3 base32 encoding, SOCKS5 RFC 1928 ATYP 0x03 remote resolution | bolt7, onion-v3, socks5, rfc1928 | 2026-07-29 |
| [2026-07-29-lightning-over-tor-reliability-critique](2026-07-29-lightning-over-tor-reliability-critique.md) | Pure-Tor reliability/latency/force-close risks; hybrid consensus; Tor hides only IP | tor, reliability, hybrid-mode, privacy | 2026-07-29 |

### egui Theming & Modern UI Patterns (2026-07-07)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [egui-style-visuals-api-reference](2026-07-07-egui-style-visuals-api-reference.md) | Complete reference for egui Style/Visuals/Widgets/Spacing/Frame APIs, ThemePreference (0.31+), Classes (0.35+), Shadow (CSS-like) | egui, style, visuals, theming, api-reference | 2026-07-07 |
| [egui-theming-crates-landscape](2026-07-07-egui-theming-crates-landscape.md) | Survey: catppuccin-egui, egui-aesthetix, egui_colors, egui-elegance, egui-shadcn, egui-themer, egui-theme-lerp | egui, theming, catppuccin, crates | 2026-07-07 |
| [egui-css-styling-roadmap](2026-07-07-egui-css-styling-roadmap.md) | emilk's CSS-like styling roadmap: per-widget styles (done), Classes (done), ThemePlugin (in progress), CSS rule engine (future) | egui, css, roadmap, theme-plugin | 2026-07-07 |
| [egui-modern-ui-patterns](2026-07-07-egui-modern-ui-patterns.md) | Cards, flexbox (egui_flex), typography hierarchy, spacing systems, dynamic state styling, dashboard composition, component libraries | egui, ui-patterns, cards, dashboard | 2026-07-07 |
| [egui-styling-limitations](2026-07-07-egui-styling-limitations.md) | Seven limitations: no per-widget types, no cascading, primitive animations, no responsive sizing, no effects. Comparison with Iced. Workarounds | egui, limitations, immediate-mode | 2026-07-07 |
| [egui-theming-ehash-forge-integration](2026-07-07-egui-theming-ehash-forge-integration.md) | Hands-on integration guide: catppuccin-egui setup, palette expansion, card frames, tab styling, migration path to egui-elegance | egui, ehash-forge, integration | 2026-07-07 |
| [egui-elegance-vs-shadcn-comparison](2026-07-07-egui-elegance-vs-shadcn-comparison.md) | Per-widget comparison for ehash-forge needs: StatCard, ProgressRing, Modal, Toast, Table. egui-elegance recommended | egui, comparison, egui-elegance, egui-shadcn | 2026-07-07 |

### Boltz.exchange — LN liquidity swaps & channel management (2026-07-07)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [boltz-swap-lifecycle-protocol](2026-07-07-boltz-swap-lifecycle-protocol.md) | Complete protocol spec for Boltz's three atomic swap types — Submarine, Reverse, Chain. State machines, Taproot/MuSig2, timelocks, renegotiation, zero-conf | boltz, submarine-swap, reverse-swap, chain-swap, taproot, musig2 | 2026-07-07 |
| [boltz-client-autoswap-channel-management](2026-07-07-boltz-client-autoswap-channel-management.md) | Boltz Client autoswap: Liquid Rebalancing Triangle, threshold config, budget controls, CLN/LND integration, cost analysis | boltz, autoswap, channel-management, liquidity, rebalancing | 2026-07-07 |
| [boltz-taproot-swaps-architecture](2026-07-07-boltz-taproot-swaps-architecture.md) | Taproot swap architecture: MuSig2 key-path spending, immediate cooperative refunds, 7-day timeouts, ~10% fee savings, privacy model | boltz, taproot, musig2, schnorr, privacy | 2026-07-07 |
| [boltz-security-model-trust-assumptions](2026-07-07-boltz-security-model-trust-assumptions.md) | Security model: non-custodial guarantees, client-side verification, counterparty risks, production bug history, fundamental swap limitations | boltz, security, trust-model, limitations | 2026-07-07 |
| [boltz-pro-liquidity-marketplace](2026-07-07-boltz-pro-liquidity-marketplace.md) | Boltz Pro: negative fee marketplace where operators earn by rebalancing Boltz's liquidity. gRPC access, dynamic rates, launched June 2025 | boltz, liquidity-marketplace, negative-fees | 2026-07-07 |
| [boltz-sdk-integration-patterns](2026-07-07-boltz-sdk-integration-patterns.md) | Complete SDK landscape: boltz-client Go gRPC (40+ RPCs), boltz-rust (Rust/WASM), boltz-core (TS), boltz-dart (Flutter), Breez SDK. Code examples for each | boltz, sdk, grpc, rust, integration | 2026-07-07 |
| [boltz-ldk-node-integration-path](2026-07-07-boltz-ldk-node-integration-path.md) | Proven LDK Node compatibility — Alby Hub production reference. Required primitives, reverse swap flow, integration estimate (~500-800 LoC) | boltz, ldk, ldk-node, integration, alby | 2026-07-07 |

### Ark/Bark — melt to VTXO (2026-06-27)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [bark-second-tech-overview](2026-06-27-bark-second-tech-overview.md) | Bark by Second.tech: Rust Ark implementation, mainnet Jun 9 2026, barkd REST API (60+ endpoints), captaind ASP server, CLI, UniFFI bindings, pricing model | bark, ark, second-tech, layer-2 | 2026-06-27 |
| [ark-protocol-technical-deep-dive](2026-06-27-ark-protocol-technical-deep-dive.md) | Ark protocol: VTXOs, round protocol (6 phases), MuSig2 signing, connectors, forfeits, unilateral exit, clArk variant, Bark vs Arkade | ark, vtxo, protocol, musig2, forfeits | 2026-06-27 |
| [cdk-bark-cashu-ark-integration](2026-06-27-cdk-bark-cashu-ark-integration.md) | Cashu↔Ark integration: cdk-bark-payment-processor, NUT method extensibility, Minerva Mint, atomicity challenges, ecosystem PRs | cashu, cdk, bark, melt, integration | 2026-06-27 |
| [ark-lightning-interop-mechanisms](2026-06-27-ark-lightning-interop-mechanisms.md) | Ark↔Lightning: native gateway (CLN on ASP), Boltz swaps, VHTLC tapscript, offline receive, BIP-321 unified URI | ark, lightning, interop, htlc, swap | 2026-06-27 |
| [ark-trust-model-mining-payouts](2026-06-27-ark-trust-model-mining-payouts.md) | Ark vs Lightning for mining payouts: trust model, fee comparison, failure modes, timing recommendation, existing cdk-bark reference implementations | ark, trust-model, mining, tradeoffs | 2026-06-27 |
| [bark-rust-crates-integration](2026-06-27-bark-rust-crates-integration.md) | Rust crates: bark-wallet (Second, v0.2.5) vs ark-rs (Arkade, v0.9.3), barkd REST API, integration code samples, operational notes | bark, rust, crates, sdk, barkd | 2026-06-27 |

### Lightning Service Providers (2026-06-21)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [lsps-specification-family](2026-06-21-lsps-specification-family.md) | LSPS0/1/2/5 bLIP specifications: transport, channel purchase, JIT channels, webhooks | lsp, lsps, specifications, protocol | 2026-06-21 |
| [lightning-liquidity-crate](2026-06-21-lightning-liquidity-crate.md) | LDK's reference LSPS implementation: LiquidityManager, HTLC interception API, module structure | ldk, lsps, rust, implementation | 2026-06-21 |
| [phoenix-splicing-lsp-architecture](2026-06-21-phoenix-splicing-lsp-architecture.md) | ACINQ's 3rd-gen wallet: splicing, single-channel-per-user, BLIP36 on-the-fly funding, fee structure | phoenix, acinq, splicing, lsp | 2026-06-21 |
| [lsp-criticisms-trust-privacy](2026-06-21-lsp-criticisms-trust-privacy.md) | Eight criticism dimensions: privacy, centralization, lock-in, SPOF, trust, zero-conf, capital, censorship | lsp, privacy, centralization, criticism | 2026-06-21 |
| [lsp-landscape-evolution](2026-06-21-lsp-landscape-evolution.md) | Timeline 2018-2026: manual era → first LSPs → LSPS standardization → splicing → market consolidation | lsp, history, evolution, market | 2026-06-21 |
| [liquidity-ads-bolt-878](2026-06-21-liquidity-ads-bolt-878.md) | BOLT PR #878 option_will_fund: decentralized liquidity via gossip, CSV enforcement, dual-funding integration | liquidity-ads, bolt, decentralized | 2026-06-21 |
| [lsp-economics-fee-models](2026-06-21-lsp-economics-fee-models.md) | Fee comparison (Phoenix/Zeus/LSPS2), capital requirements, sustainability evidence, pricing model analysis | lsp, economics, fees, sustainability | 2026-06-21 |
| [zero-conf-channels-jit-mechanics](2026-06-21-zero-conf-channels-jit-mechanics.md) | Zero-conf trust model, JIT channel full flow, HTLC interception in LDK, MPP handling, challenges | zero-conf, jit-channels, trust-model, ldk | 2026-06-21 |
| [ldk-node-lsps-client-api](2026-06-21-ldk-node-lsps-client-api.md) | LDK Node v0.7.0 LSPS1/2 builder config + runtime APIs, cdk-ldk-node gap analysis, integration recipe | ldk-node, lsps, cdk-ldk-node, api | 2026-06-21 |
| [ldk-splicing-implementation](2026-06-21-ldk-splicing-implementation.md) | LDK splicing: shipped v0.2, LDK Node v0.7.0 APIs, tracking issue #4284, interop status, v0.3 hardening | ldk, splicing, implementation, interop | 2026-06-21 |
| [channel-factories-spillman-superscalar](2026-06-21-channel-factories-spillman-superscalar.md) | Spillman one-way channels, factory architecture, SuperScalar (no soft-fork LSP factory), Ark, CTV timeout trees | channel-factories, spillman, superscalar, ark | 2026-06-21 |

### FinCEN money transmission / mining / ecash regulatory (2026-06-05)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [fincen-2019-cvc-guidance-mining](2026-06-05-fincen-2019-cvc-guidance-mining.md) | FIN-2019-G001 + FIN-2014-R001: miner exemption, pool operator exemption (integral to services), administrator definition | fincen, mining, administrator | 2026-06-05 |
| [money-transmission-exemptions-defenses](2026-06-05-money-transmission-exemptions-defenses.md) | 8 defense arguments: integral-to-services, not accepting/transmitting, closed-loop, MiCA comparison, miner exemption extended | exemptions, defenses, MiCA | 2026-06-05 |
| [msb-compliance-practical-requirements](2026-06-05-msb-compliance-practical-requirements.md) | Federal registration (free), state licensing ($500K+ bonds, 50 jurisdictions), criminal liability (18 USC 1960), practical options | MSB, compliance, costs | 2026-06-05 |
| [tornado-cash-precedent-and-mixer-rule](2026-06-05-tornado-cash-precedent-and-mixer-rule.md) | Tornado Cash: custody not bright-line test; Fifth Circuit: code ≠ property; mixer rule: broad "splitting/swapping" definition | tornado-cash, mixer, precedent | 2026-06-05 |

### Cashu NUT specifications compliance (2026-06-05)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [cashu-nuts-mandatory-specs-00-06](2026-06-05-cashu-nuts-mandatory-specs-00-06.md) | Complete requirements for 7 mandatory NUTs: crypto primitives, key exchange, keysets/fees, swap, mint, melt, info | cashu, NUT, mandatory | 2026-06-05 |
| [cashu-nuts-optional-specs-07-17](2026-06-05-cashu-nuts-optional-specs-07-17.md) | Requirements for NUTs 07-17: state check, fee return, restore, spending conditions, P2PK, DLEQ, HTLCs, MPP, WebSocket | cashu, NUT, optional | 2026-06-05 |
| [cashu-nuts-optional-specs-18-30](2026-06-05-cashu-nuts-optional-specs-18-30.md) | Requirements for NUTs 18-30: payment requests, cached responses, auth, BOLT11/12, batch mint, onchain | cashu, NUT, recent | 2026-06-05 |
| [cashu-cdk-nut-compliance-matrix](2026-06-05-cashu-cdk-nut-compliance-matrix.md) | CDK auto vs configured vs wallet-only NUT classification based on source code analysis | cashu, CDK, compliance | 2026-06-05 |
| [cashu-nut-compliance-pitfalls](2026-06-05-cashu-nut-compliance-pitfalls.md) | Documented bugs and spec ambiguities from cashubtc GitHub issues: ordering, serialization, state machine | cashu, pitfalls, bugs | 2026-06-05 |
| [cashu-nut-testing-conformance](2026-06-05-cashu-nut-testing-conformance.md) | Official test vectors (12 NUTs), CDK integration tests, cross-implementation CI, testing gaps | cashu, testing, conformance | 2026-06-05 |

### Ecash mint security / rate limiting / DoS protection (2026-06-05)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [nut21-nut22-clear-blind-authentication](2026-06-05-nut21-nut22-clear-blind-authentication.md) | NUT-21/22 specs: OAuth clear auth + blind auth tokens for privacy-preserving rate limiting | cashu, authentication, rate-limiting | 2026-06-05 |
| [cloudflare-arc-private-rate-limiting](2026-06-05-cloudflare-arc-private-rate-limiting.md) | ARC/ACT anonymous credentials for private rate limiting (IETF Privacy Pass WG) | rate-limiting, privacy, IETF | 2026-06-05 |
| [nutshell-rate-limiting-implementation](2026-06-05-nutshell-rate-limiting-implementation.md) | Nutshell reference impl: two-tier IP rate limiting (60/min global, 20/min tx), proxy-aware | cashu, nutshell, rate-limiting | 2026-06-05 |
| [cashu-vulnerability-disclosure-conduition](2026-06-05-cashu-vulnerability-disclosure-conduition.md) | First Cashu vuln disclosure: NUT-13 keyset ID collisions enable poisonous airdrop attacks | cashu, vulnerability, keyset | 2026-06-05 |
| [cdk-dos-protection-changelog](2026-06-05-cdk-dos-protection-changelog.md) | CDK v0.12-v0.16 security timeline: max_inputs/outputs, auth, pool exhaustion fixes | cdk, DoS-protection, changelog | 2026-06-05 |
| [ecash-privacy-rate-limiting-impossibility](2026-06-05-ecash-privacy-rate-limiting-impossibility.md) | Fundamental trilemma: anonymity + abuse prevention + scalability cannot coexist | ecash, privacy, impossibility | 2026-06-05 |
| [nut24-http-402-payment-gating](2026-06-05-nut24-http-402-payment-gating.md) | NUT-24 HTTP 402: economic DoS prevention via ecash payment per request | cashu, nut-24, payment-gating | 2026-06-05 |
| [tower-governor-axum-rate-limiting](2026-06-05-tower-governor-axum-rate-limiting.md) | tower-governor crate: token bucket rate limiting middleware for axum with per-route layering | rust, axum, tower-governor | 2026-06-05 |

### Tranche configuration UI/UX patterns (2026-06-06)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [nngroup-progressive-disclosure](2026-06-06-nngroup-progressive-disclosure.md) | Progressive disclosure: show essential first, reveal advanced on demand; max 2 levels | ux, progressive-disclosure | 2026-06-06 |
| [nngroup-complex-application-design](2026-06-06-nngroup-complex-application-design.md) | 8 guidelines for complex apps: learning by doing, flexible workflows, staged disclosure | ux, complex-apps, guidelines | 2026-06-06 |
| [nngroup-wizard-design-pattern](2026-06-06-nngroup-wizard-design-pattern.md) | Wizard pattern: step-by-step for infrequent complex tasks; state preservation critical | ux, wizard, multi-step | 2026-06-06 |
| [nngroup-data-tables-design](2026-06-06-nngroup-data-tables-design.md) | Data table design: find, compare, edit, act; nonmodal panels preferred over modals | ux, data-tables, editing | 2026-06-06 |
| [baymard-inline-validation](2026-06-06-baymard-inline-validation.md) | Inline validation: validate on blur, remove errors immediately, positive feedback | ux, validation, forms | 2026-06-06 |
| [baymard-form-benchmarks](2026-06-06-baymard-form-benchmarks.md) | Benchmarks: 5.1 steps/11.3 fields avg, 17% complexity abandon, Expedia $12M/1 field | ux, benchmarks, conversion | 2026-06-06 |
| [multi-thumb-slider-patterns](2026-06-06-multi-thumb-slider-patterns.md) | W3C + library patterns: 50% misinterpret sliders, need text fallback, log scale for difficulty | ux, slider, range-input | 2026-06-06 |
| [cognitive-load-financial-config](2026-06-06-cognitive-load-financial-config.md) | Cognitive limits: 7±2 items, satisficing, Hick's Law, aesthetic-usability masking | ux, cognitive-load, psychology | 2026-06-06 |
| [stripe-pricing-table-patterns](2026-06-06-stripe-pricing-table-patterns.md) | Stripe pricing table: max 4 products × 3 prices, recommended badge, responsive web component | fintech, pricing-tiers | 2026-06-06 |
| [financial-ui-history-spreadsheet-to-web](2026-06-06-financial-ui-history-spreadsheet-to-web.md) | VisiCalc→Lotus→Excel→Bloomberg→embedded fintech evolution; paradigm transition lessons | financial-ui, history | 2026-06-06 |
| [hidden-disabled-states-config-ux](2026-06-06-hidden-disabled-states-config-ux.md) | Disable when users should know feature exists; hide when irrelevant; always explain why | ux, disabled-states, config | 2026-06-06 |

### ehash-gui daemon manager research (2026-06-02)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [egui-eframe-app-architecture](2026-06-02-egui-eframe-app-architecture.md) | eframe App trait, panel system, tokio integration pattern, egui_dock tabs | egui, eframe, tokio, async | 2026-06-02 |
| [rust-ssh-crates-comparison](2026-06-02-rust-ssh-crates-comparison.md) | russh vs openssh vs ssh2-rs for remote process management from GUI | ssh, russh, openssh, remote | 2026-06-02 |
| [iroh-p2p-networking-for-remote-control](2026-06-02-iroh-p2p-networking-for-remote-control.md) | Iroh v1.0-rc.1: QUIC P2P, NAT traversal, irpc typed RPC, mutual NodeId auth | iroh, p2p, quic, rpc | 2026-06-02 |
| [rust-process-supervision-patterns](2026-06-02-rust-process-supervision-patterns.md) | process-wrap, watchexec-supervisor Job pattern, signal handling, executor trait | process-management, supervision | 2026-06-02 |
| [egui-daemon-manager-prior-art](2026-06-02-egui-daemon-manager-prior-art.md) | dockeye, horizon, liana, mprocs -- architectural patterns from real projects | egui, iced, prior-art | 2026-06-02 |
| [json-persistence-patterns-rust-gui](2026-06-02-json-persistence-patterns-rust-gui.md) | XDG dirs, atomic writes, serde defaults, keyring credentials, hot-reload | persistence, json, serde | 2026-06-02 |
| [multi-instance-slot-orchestration](2026-06-02-multi-instance-slot-orchestration.md) | fedimint port blocks, dependency DAG, data isolation, Docker project model | orchestration, slots, fedimint | 2026-06-02 |
| [rust-gui-framework-comparison](2026-06-02-rust-gui-framework-comparison.md) | egui vs iced vs Dioxus vs Tauri vs Slint vs axum+htmx for daemon dashboard | gui, comparison | 2026-06-02 |
| [iroh-endpoint-embedding-vs-agent](2026-06-02-iroh-endpoint-embedding-vs-agent.md) | Iroh is an embedded library; embed one Endpoint per daemon, not a standalone agent | iroh, architecture, embedded | 2026-06-02 |
| [gui-reconnection-to-running-daemons](2026-06-02-gui-reconnection-to-running-daemons.md) | Logs to files (not pipes), PID validation via /proc, optional persistent supervisor, phased approach | reconnection, supervisor, logs | 2026-06-02 |

### LNURL gap-closing follow-ups (2026-05-28, round 3)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [bip322-specification](2026-05-28-bip322-specification.md) | BIP-0322 spec: Simple/Full/PoF variants + Legacy BIP-137; address coverage; verification semantics | bip322, bip137, spec | 2026-05-28 |
| [bip322-ldk-node-signing-gap](2026-05-28-bip322-ldk-node-signing-gap.md) | Negative result: ldk-node has no usable signer for BIP-322; two paths (upstream PR or side-channel seed) | ldk-node, bip322, integration-gap | 2026-05-28 |
| [bip322-ocean-registration-message](2026-05-28-bip322-ocean-registration-message.md) | OCEAN dashboard's literal message template + base64/Electrum signature format | ocean, bip322, registration | 2026-05-28 |
| [lud21-spec](2026-05-28-lud21-spec.md) | Optional verify URL added to LNURL-pay callback; {settled, preimage, pr} JSON shape | lnurl, lud-21, spec | 2026-05-28 |
| [lud21-implementation-and-ldk-node](2026-05-28-lud21-implementation-and-ldk-node.md) | lnurl-server route pattern + ldk-node Bolt11Payment::payment mapping; desc_hash-binding gotcha | lud-21, lnurl-server, ldk-node | 2026-05-28 |
| [domain-nixos-caddy-acme](2026-05-28-domain-nixos-caddy-acme.md) | NixOS Caddy + automatic HTTPS via HTTP-01/TLS-ALPN-01; stock NixOS Caddy has no DNS plugins | nixos, caddy, acme | 2026-05-28 |
| [domain-letsencrypt-rate-limits](2026-05-28-domain-letsencrypt-rate-limits.md) | LE rate limits — 5 duplicate certs / 7 days bites during redeploys; use staging during bring-up | letsencrypt, rate-limits | 2026-05-28 |
| [domain-lightning-address-reverse-proxy](2026-05-28-domain-lightning-address-reverse-proxy.md) | Apex-domain Lightning Address via handle_path /.well-known/lnurlp/*; one domain, N addresses | lightning-address, caddy | 2026-05-28 |
| [domain-nixos-caddy-dns01-wildcard](2026-05-28-domain-nixos-caddy-dns01-wildcard.md) | DNS-01 escape hatch when wildcards needed; security.acme + Caddy with PEM paths | nixos, dns-01, wildcard | 2026-05-28 |
| [glue-ldk-node-event-and-paymentkind](2026-05-28-glue-ldk-node-event-and-paymentkind.md) | Event::PaymentReceived unified for BOLT11+BOLT12; PaymentKind enum is the discriminator | ldk-node, event, paymentkind | 2026-05-28 |
| [threshold-ecash-pol-calle](2026-05-28-threshold-ecash-pol-calle.md) | Calle's monthly epochs + 1% LN float + rebalance-aligned-with-rotation principles | cashu, ecash-pol, threshold | 2026-05-28 |
| [threshold-ocean-dust-anchor](2026-05-28-threshold-ocean-dust-anchor.md) | OCEAN's 1,048,576-sat dust threshold as order-of-magnitude reference | ocean, threshold, dust | 2026-05-28 |

### LNURL / Lightning Address / payment-receiving (2026-05-28, round 2)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [lud-06-lnurl-pay-spec](2026-05-28-lud-06-lnurl-pay-spec.md) | Canonical LNURL-pay wire format: payRequest → callback returning BOLT11 with sha256(metadata) description_hash | lnurl, lud-06, payrequest | 2026-05-28 |
| [lud-16-lightning-address-spec](2026-05-28-lud-16-lightning-address-spec.md) | Lightning Address = LNURL-pay behind .well-known/lnurlp/<user>; no new protocol | lnurl, lud-16, lightning-address | 2026-05-28 |
| [lud-01-bech32-and-lud-index](2026-05-28-lud-01-bech32-and-lud-index.md) | bech32 'lnurl' encoding + tag dispatch + LUD project index; community spec, not a BOLT | lnurl, lud-01, bech32 | 2026-05-28 |
| [lud-03-lnurl-withdraw-spec](2026-05-28-lud-03-lnurl-withdraw-spec.md) | LNURL-withdraw pull model; k1 nonce is bearer authorization | lnurl, lud-03, withdraw | 2026-05-28 |
| [lnurl-pay-extensions-09-12-18](2026-05-28-lnurl-pay-extensions-09-12-18.md) | LUD-09 successActions, LUD-12 comments, LUD-18 payerData (with hash-modification gotcha) | lnurl, extensions | 2026-05-28 |
| [lightningaddress-com-adoption](2026-05-28-lightningaddress-com-adoption.md) | Canonical site: broad sender/receiver adoption, endorsed self-hosting servers | lightning-address, adoption | 2026-05-28 |
| [phlip9-lightning-address-notes](2026-05-28-phlip9-lightning-address-notes.md) | Concise engineering checklist for hosting a Lightning Address (CORS, HTTPS, description_hash) | lightning-address, engineering | 2026-05-28 |
| [bitcoin-magazine-bolt12-vs-lnurl](2026-05-28-bitcoin-magazine-bolt12-vs-lnurl.md) | Canonical BOLT12 vs LNURL framing; DNS centralization vs server burden | bolt12, lnurl, comparison | 2026-05-28 |
| [bitcoin-optech-bolt12-offers](2026-05-28-bitcoin-optech-bolt12-offers.md) | BOLT12 spec merged Oct 2024, CLN default Nov 2024; LDK/Eclair since 2023 | bolt12, offers, spec-status | 2026-05-28 |
| [ocean-bolt12-payouts](2026-05-28-ocean-bolt12-payouts.md) | OCEAN pays BOLT12-only with BIP-322 signed-message binding; not LNURL | ocean, bolt12, mining-pool | 2026-05-28 |
| [braiins-pool-lightning-address-payouts](2026-05-28-braiins-pool-lightning-address-payouts.md) | Braiins pays out to Lightning Address (via Voltage); threshold trigger | braiins, lightning-address, mining-pool | 2026-05-28 |
| [phoenix-bolt12-release](2026-05-28-phoenix-bolt12-release.md) | Phoenix added BOLT12 offers but still defaults to BOLT11; ecosystem incomplete | phoenix, bolt12, adoption | 2026-05-28 |

### Deployment tooling (2026-05-27, round 1)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [nixpkgs-dockertools-oci-images](2026-05-27-nixpkgs-dockertools-oci-images.md) | Build reproducible minimal OCI images from Nix (buildImage/buildLayeredImage/streamLayeredImage) | nix, oci-images, packaging | 2026-05-27 |
| [cargo-dist-rust-releases](2026-05-27-cargo-dist-rust-releases.md) | cargo-dist generates tarballs, installers, and a GitHub Actions release pipeline | rust, cargo-dist, ci-cd | 2026-05-27 |
| [tweag-rust-nix-crane-vs-buildrustpackage](2026-05-27-tweag-rust-nix-crane-vs-buildrustpackage.md) | Rust-in-Nix build comparison; crane gives cacheable workspace builds vs buildRustPackage | nix, rust, crane | 2026-05-27 |
| [systemd-exec-sandboxing-directives](2026-05-27-systemd-exec-sandboxing-directives.md) | systemd.exec(5): StateDirectory/DynamicUser/ProtectSystem sandboxing for a stateful daemon | systemd, sandboxing, hardening | 2026-05-27 |
| [redhat-systemd-hardening-analyze-security](2026-05-27-redhat-systemd-hardening-analyze-security.md) | Red Hat hardening directive block + systemd-analyze security scoring loop | systemd, hardening | 2026-05-27 |
| [podman-quadlet-systemd-units](2026-05-27-podman-quadlet-systemd-units.md) | Podman Quadlet .container files compiled to systemd units with health-gated startup | podman, quadlet, containers | 2026-05-27 |
| [oneuptime-quadlet-vs-compose-vs-k8s](2026-05-27-oneuptime-quadlet-vs-compose-vs-k8s.md) | Decision matrix: Quadlet vs Compose vs Kubernetes for a small single-host stack | orchestration, decision-matrix | 2026-05-27 |
| [nixos-deploy-tools-comparison](2026-05-27-nixos-deploy-tools-comparison.md) | NixOps vs deploy-rs vs colmena vs nixos-rebuild for remote deployment | nix, nixos, deployment | 2026-05-27 |
| [gopaddy-nixos-flake-package-and-module](2026-05-27-gopaddy-nixos-flake-package-and-module.md) | Canonical pattern: expose a package + NixOS module (systemd unit + options) from one flake | nix, nixos-module, systemd | 2026-05-27 |
| [sops-nix-secret-management](2026-05-27-sops-nix-secret-management.md) | sops-nix keeps secrets out of the world-readable Nix store; decrypts to tmpfs at activation | nix, secrets, sops-nix | 2026-05-27 |
| [determinate-moving-stuff-with-nix-copy](2026-05-27-determinate-moving-stuff-with-nix-copy.md) | Deploy to non-NixOS hosts via `nix copy` content-addressed closures | nix, nix-copy, non-nixos | 2026-05-27 |
| [bitcoin-core-systemd-init](2026-05-27-bitcoin-core-systemd-init.md) | Official bitcoind systemd unit, dedicated user, cookie-vs-rpcauth | bitcoin-core, bitcoind, systemd | 2026-05-27 |
| [production-bitcoind-systemd-hardening](2026-05-27-production-bitcoind-systemd-hardening.md) | Operator hardening for bitcoind: file perms, clean ExecStop, log rotation | bitcoind, systemd, hardening | 2026-05-27 |
| [optech-static-channel-backups](2026-05-27-optech-static-channel-backups.md) | Why SCBs only capture channel config (not balance) and losing channel state risks fund loss | lightning, channel-backups, fund-loss | 2026-05-27 |
| [ldk-channelmanager-persistence](2026-05-27-ldk-channelmanager-persistence.md) | LDK Persist trait: durably write ChannelMonitors before returning; never restore stale state | lightning, ldk, persistence | 2026-05-27 |
| [rust-tracing-opentelemetry-observability](2026-05-27-rust-tracing-opentelemetry-observability.md) | Wiring tracing JSON logs + OpenTelemetry spans/metrics + Prometheus for a Tokio daemon | rust, observability, tracing | 2026-05-27 |
| [opentelemetry-rust-official](2026-05-27-opentelemetry-rust-official.md) | Canonical OTel Rust crate set + signal-maturity caveats (pin versions) | rust, opentelemetry | 2026-05-27 |
| [rust-github-actions-ci](2026-05-27-rust-github-actions-ci.md) | Modern Rust CI on GitHub Actions: caching, check order, cargo-deny, avoid actions-rs | rust, ci-cd, github-actions | 2026-05-27 |
| [systemd-daemon-pitfalls](2026-05-27-systemd-daemon-pitfalls.md) | Pitfalls checklist: no-root, SIGTERM handling, crash-loop control, resource limits, Type= | systemd, pitfalls, contrarian | 2026-05-27 |
| [nginx-vs-caddy-reverse-proxy-tls](2026-05-27-nginx-vs-caddy-reverse-proxy-tls.md) | Caddy vs nginx for HTTP API TLS; the Noise Sv2 port can't be HTTP-proxied | reverse-proxy, tls, caddy | 2026-05-27 |

## Categories

- **bip322-ocean**: bip322-specification, bip322-ldk-node-signing-gap, bip322-ocean-registration-message
- **lud-21-verify**: lud21-spec, lud21-implementation-and-ldk-node
- **domain-https-hosting**: domain-nixos-caddy-acme, domain-letsencrypt-rate-limits, domain-lightning-address-reverse-proxy, domain-nixos-caddy-dns01-wildcard
- **payment-event-glue**: glue-ldk-node-event-and-paymentkind
- **threshold-tuning**: threshold-ecash-pol-calle, threshold-ocean-dust-anchor
- **lnurl-spec**: lud-06, lud-16, lud-01, lud-03, lnurl-pay-extensions-09-12-18
- **lnurl-adoption-and-comparison**: lightningaddress-com-adoption, phlip9, bitcoin-magazine-bolt12-vs-lnurl, bitcoin-optech-bolt12-offers, phoenix-bolt12-release
- **mining-pool-payouts**: ocean-bolt12-payouts, braiins-pool-lightning-address-payouts
- **deployment-tooling**: all 2026-05-27 entries

## Categories

- **ehash-gui**: egui-eframe-app-architecture, rust-ssh-crates-comparison, iroh-p2p-networking-for-remote-control, rust-process-supervision-patterns, egui-daemon-manager-prior-art, json-persistence-patterns-rust-gui, multi-instance-slot-orchestration, rust-gui-framework-comparison

## Categories

- **mint-security**: nut21-nut22-clear-blind-authentication, cloudflare-arc-private-rate-limiting, nutshell-rate-limiting-implementation, cashu-vulnerability-disclosure-conduition, cdk-dos-protection-changelog, ecash-privacy-rate-limiting-impossibility, nut24-http-402-payment-gating, tower-governor-axum-rate-limiting

### Mining pool payout economics & share tokenization (2026-06-05)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [ocean-tides-payout-system](2026-06-05-ocean-tides-payout-system.md) | TIDES: N=8D window, 99.97% reward probability, variable-difficulty accounting, non-custodial coinbase | ocean, TIDES, PPLNS, anti-hopping | 2026-06-05 |
| [ecash-tides-cashu-sv2-proposal](2026-06-05-ecash-tides-cashu-sv2-proposal.md) | Delving Bitcoin: eHash tokens via BDHKE, difficulty-keyed keysets, swap-based multi-payout, NUT-11 secondary market | ecash, TIDES, cashu, stratum-v2 | 2026-06-05 |
| [payout-methods-comparison-dcentral](2026-06-05-payout-methods-comparison-dcentral.md) | All payout schemes compared: fee tables, FPPS 24-48hr lag, post-halving fee economics, real earnings | PPS, FPPS, PPLNS, fee-comparison | 2026-06-05 |
| [dmnd-slice-payout-scheme](2026-06-05-dmnd-slice-payout-scheme.md) | SLICE: MEV-aware PPLNS with MMEV normalization, JD fee-value rewards, demand-response friendly | DMND, SLICE, MEV, job-declaration | 2026-06-05 |
| [luxor-hashrate-derivatives](2026-06-05-luxor-hashrate-derivatives.md) | Institutional hashrate market: NDFs, DFs, $500M+ OTC, 120+ participants, forward curve information | luxor, derivatives, hashprice | 2026-06-05 |

### Fork management & maintenance (2026-06-17)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [git-for-windows-merging-rebase-pattern](2026-06-17-git-for-windows-merging-rebase-pattern.md) | Git for Windows' "merging rebase" pattern: fake-merge previous state for fast-forward compat while rebasing topic branches onto upstream | fork-management, git, rebase | 2026-06-17 |
| [freebsd-vendor-branch-workflow](2026-06-17-freebsd-vendor-branch-workflow.md) | FreeBSD vendor/ branches as clean upstream staging areas, integrated via subtree merge | vendor-branch, freebsd, subtree-merge | 2026-06-17 |
| [android-common-kernels-fork-lifecycle](2026-06-17-android-common-kernels-fork-lifecycle.md) | Android ACK trunk-based model with lifecycle phases and upstream-first philosophy | android, kernel, lifecycle | 2026-06-17 |
| [chromium-autoroll-dependency-management](2026-06-17-chromium-autoroll-dependency-management.md) | Chromium AutoRoll + DEPS: continuous monitoring, three rolling strategies, dependency classification | chromium, autoroll, automation | 2026-06-17 |
| [renovate-bot-git-submodules-gitea](2026-06-17-renovate-bot-git-submodules-gitea.md) | Renovate git-submodules manager with native Gitea platform support for change detection | renovate, gitea, automation | 2026-06-17 |
| [llm-assisted-code-porting-rebase](2026-06-17-llm-assisted-code-porting-rebase.md) | Practical patterns for LLM-assisted rebasing: spec-driven porting, fan-out, feedback sensors | llm, rebase, migration | 2026-06-17 |
| [cargo-patch-failure-modes-diagnostics](2026-06-17-cargo-patch-failure-modes-diagnostics.md) | Six failure modes with [patch] sections and diagnostic commands for each | cargo, patch, diagnostics | 2026-06-17 |
| [yocto-auto-upgrade-helper-patch-rebase](2026-06-17-yocto-auto-upgrade-helper-patch-rebase.md) | Yocto AUH + devtool: most mature automated patch-rebase-against-new-upstream workflow | yocto, automation, patch-rebase | 2026-06-17 |

## Categories

- **fork-management**: git-for-windows-merging-rebase-pattern, freebsd-vendor-branch-workflow, android-common-kernels-fork-lifecycle, chromium-autoroll-dependency-management, renovate-bot-git-submodules-gitea, llm-assisted-code-porting-rebase, cargo-patch-failure-modes-diagnostics, yocto-auto-upgrade-helper-patch-rebase

### Machine migration via Iroh (2026-06-17)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [iroh-identity-portability-and-migration](2026-06-17-iroh-identity-portability-and-migration.md) | EndpointId fully portable via SecretKey copy. Discovery auto-publishes new addresses. Peers heal within ~5s. | iroh, migration, identity, discovery | 2026-06-17 |
| [ldk-node-state-migration-safety](2026-06-17-ldk-node-state-migration-safety.md) | LDK migrate_kv_store_data(). Stale monitors = dangerous. Safe: stop → copy → start. Under 1hr HTLC-safe. | ldk, lightning, migration, safety | 2026-06-17 |
| [sv2-reconnection-and-jdc-fallback](2026-06-17-sv2-reconnection-and-jdc-fallback.md) | JDC solo-mining fallback in ~2s. 10K share buffer with exponential backoff. No share loss for ehash-mint. | sv2, jdc, reconnection, fallback | 2026-06-17 |
| [iroh-blobs-state-transfer](2026-06-17-iroh-blobs-state-transfer.md) | BLAKE3-verified streaming transfer over QUIC. Collections for directory-tree. ~6% overhead. No SSH needed. | iroh, blobs, transfer, blake3 | 2026-06-17 |
| [sqlite-live-migration-techniques](2026-06-17-sqlite-live-migration-techniques.md) | WAL checkpoint before copy. VACUUM INTO for snapshots. Litestream for continuous replication. | sqlite, migration, backup, wal | 2026-06-17 |

## Categories

- **machine-migration**: iroh-identity-portability-and-migration, ldk-node-state-migration-safety, sv2-reconnection-and-jdc-fallback, iroh-blobs-state-transfer, sqlite-live-migration-techniques

## Categories

- **lsp**: lsps-specification-family, lightning-liquidity-crate, phoenix-splicing-lsp-architecture, lsp-criticisms-trust-privacy, lsp-landscape-evolution, liquidity-ads-bolt-878, lsp-economics-fee-models, zero-conf-channels-jit-mechanics

## Categories

- **ark-bark**: bark-second-tech-overview, ark-protocol-technical-deep-dive, cdk-bark-cashu-ark-integration, ark-lightning-interop-mechanisms, ark-trust-model-mining-payouts, bark-rust-crates-integration

## Categories

- **boltz-liquidity**: boltz-swap-lifecycle-protocol, boltz-client-autoswap-channel-management, boltz-taproot-swaps-architecture, boltz-security-model-trust-assumptions, boltz-pro-liquidity-marketplace, boltz-sdk-integration-patterns, boltz-ldk-node-integration-path

## Recent Changes

- 2026-07-07: 7 articles for Boltz.exchange LN liquidity swaps research (5 agents + 2 gap-closing agents, 7 sources ingested from ~30 found)
- 2026-06-27: 6 articles for Ark/Bark melt-to-VTXO research (8 deep agents, 5 sources ingested from ~40 found)
- 2026-06-21: 10 articles for Lightning Service Providers research (8 deep + 3 gap-closing agents, 10 sources ingested from ~45 found)
- 2026-06-17: 5 articles for machine migration via Iroh research (5 parallel agents)
- 2026-06-17: 8 articles for fork management & submodule maintenance research (5 parallel agents)
- 2026-06-06: 11 articles for tranche configuration UI/UX patterns research (8 deep agents)
- 2026-06-05: 5 articles for mining pool payout economics & share tokenization research
- 2026-06-05: 7 articles for ecash mint security / rate limiting / DoS protection research
- 2026-06-02: 8 articles for ehash-gui daemon manager research (egui, SSH, Iroh, process supervision, prior art, persistence, orchestration, framework comparison)
- 2026-05-28 (round 3 / gap-closing): 12 articles ingested from the BIP-322/LUD-21/domain/glue/threshold paths
- 2026-05-28 (round 2): 12 articles for the LNURL / Lightning Address research
- 2026-05-27 (round 1): 20 articles for the initial deployment-tooling research
- 2026-07-29: 5 articles for TOR-enabled Lightning node / ldk-node SOCKS5 onion dialing research (5 parallel agents)
