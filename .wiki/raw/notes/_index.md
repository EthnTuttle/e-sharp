# Notes Index

> Manual notes.

Last updated: 2026-05-27

## Contents

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [2026-06-11-ll-alpha-readiness-audit.md](2026-06-11-ll-alpha-readiness-audit.md) | LN-only melt is default; GUI lacks operational visibility for alpha | alpha, operations, melt, gui | 2026-06-11 |
| [2026-06-12-ll-refiners-fire-gui-design.md](2026-06-12-ll-refiners-fire-gui-design.md) | Alpha = real funds + polished UX; Refiner's Fire as loosely coupled crate; glow now, wgpu later | gui, egui, architecture, alpha, mobile | 2026-06-12 |
| [2026-06-17-ll-jdc-startup-stack.md](2026-06-17-ll-jdc-startup-stack.md) | JDC crash chain: Base58Check keys, serde defaults, LDK hard-gate, bitcoin-node IPC, data_dir | jdc, ehash-mint, ldk, bitcoin-core, ipc, base58 | 2026-06-17 |
| [2026-06-17-ll-braiins-pool-connectivity.md](2026-06-17-ll-braiins-pool-connectivity.md) | Braiins 15s disconnect: wrong user_identity in OpenExtendedMiningChannel; key format unification | braiins, pool-mining, user-identity, base58check | 2026-06-17 |
| [2026-06-18-ll-share-pipeline-pool-disconnect.md](2026-06-18-ll-share-pipeline-pool-disconnect.md) | Share pipeline break: RegisterChannelPubkey never sent; JDMode desync disables upstream handler; no retry after solo fallback | jdc, translator, pool-mining, ehash-sv2, shares | 2026-06-18 |
| [2026-06-20-ll-cargo-patch-rebase-lockstep.md](2026-06-20-ll-cargo-patch-rebase-lockstep.md) | Cargo patch URL matching, stratum fork v1.9.0→v1.10.0 rebase for sv2-apps API lockstep, translator binary deploy | cargo, patches, stratum-fork, rebase, share-validation | 2026-06-20 |
| [2026-06-24-ll-tranche-calibration-diagnosis.md](2026-06-24-ll-tranche-calibration-diagnosis.md) | Tranche boundaries impossibly high for real miners; ratio-based system correct but needs log-scale bands with ceiling=1.0 as top tier | tranche, calibration, difficulty-ratio, bitaxe, issuance | 2026-06-24 |
| [2026-06-24-ll-tranche-calibration-design-refinement.md](2026-06-24-ll-tranche-calibration-design-refinement.md) | Normalized-delta formula, two-layer floor (SV2 + sub-floor accumulator), ratio bands are difficulty-adjustment-safe | tranche, calibration, normalized-delta, dos-prevention, sub-floor | 2026-06-24 |
| [2026-06-25-ll-tranche-economics-vardiff-linearity.md](2026-06-25-ll-tranche-economics-vardiff-linearity.md) | Under vardiff, weight alone controls earning curve; uniform reward + 10x weight/decade = neutral PoW; community variant is 3x weight/decade | tranche, vardiff, economics, weight, linearity, earning-curve | 2026-06-25 |
| [2026-07-07-ll-boltz-client-integration.md](2026-07-07-ll-boltz-client-integration.md) | boltz-client dep conflicts (lightning crate lockfile pin), API surface gotchas (private Preimage, inconsistent ownership, PublicKey wrapper) | boltz, dependency-management, cargo, lightning | 2026-07-07 |
