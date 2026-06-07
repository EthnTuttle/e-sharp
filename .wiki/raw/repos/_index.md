# Repos Index

> Code repositories and deployment examples.

Last updated: 2026-05-28

## Contents

### LNURL gap-closing follow-ups (2026-05-28, round 3)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [bip322-rust-bitcoin-crate](2026-05-28-bip322-rust-bitcoin-crate.md) | Canonical Rust BIP-322 crate; covers BIP-322 + legacy BIP-137 + P2TR/P2WPKH/P2SH-P2WPKH | rust, bip322, rust-bitcoin | 2026-05-28 |
| [cdk-ldk-node-event-handler](2026-05-28-cdk-ldk-node-event-handler.md) | cdk-ldk-node match-arms PaymentKind → unified PaymentIdentifier (PaymentHash/OfferId); e# inherits this | cdk, ldk-node, event-handler | 2026-05-28 |
| [threshold-hashpool-settlement-design](2026-05-28-threshold-hashpool-settlement-design.md) | Hashpool ties rotation to block events (different model); no numeric thresholds | hashpool, settlement, comparison | 2026-05-28 |

### LNURL implementation (2026-05-28, round 2)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [benthecarman-lnurl-server](2026-05-28-benthecarman-lnurl-server.md) | Rust LNURL-pay server reference impl (axum + lnurl-rs + LND); template for e# | rust, lnurl-server, axum | 2026-05-28 |
| [lnurl-rs-crate](2026-05-28-lnurl-rs-crate.md) | Official Rust crate: PayResponse, metadata_hash(), LnURLPayInvoice | rust, lnurl-rs, crate | 2026-05-28 |
| [ldk-node-bolt11payment](2026-05-28-ldk-node-bolt11payment.md) | ldk-node Bolt11Payment receive API; description_hash via Bolt11InvoiceDescription::Hash | rust, ldk-node, bolt11 | 2026-05-28 |
| [cashu-lnurl-thesimplekid](2026-05-28-cashu-lnurl-thesimplekid.md) | LNURL→Cashu bridge in Rust; confirms CDK has no built-in LNURL — must be separate HTTP layer | rust, cashu, lnurl, bridge | 2026-05-28 |
| [andrerfneves-lightning-address](2026-05-28-andrerfneves-lightning-address.md) | Reference repo & 40-wallet compatibility matrix; CORS/HTTPS requirements | lightning-address, compatibility | 2026-05-28 |

### Deployment tooling (2026-05-27, round 1)

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [deploy-rs](2026-05-27-deploy-rs.md) | Flake-native NixOS deployment with automatic magic-rollback | nix, nixos, deploy-rs | 2026-05-27 |
| [cdk-mintd-deployment](2026-05-27-cdk-mintd-deployment.md) | Official CDK mint daemon — the stack ehash-mint embeds; config, backends, DB, keyset rotation | cashu, cdk, mint | 2026-05-27 |

## Recent Changes

- 2026-05-28 (round 3 / gap-closing): 3 repos (bip322 crate, cdk-ldk-node event handler, hashpool settlement design)
- 2026-05-28 (round 2): 5 repos for LNURL implementation references
- 2026-05-27 (round 1): deploy-rs and cdk-mintd from the initial research
