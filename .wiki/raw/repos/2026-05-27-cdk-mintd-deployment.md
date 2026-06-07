---
title: "CDK cdk-mintd — Cashu mint daemon deployment (cashubtc/cdk)"
source: "https://github.com/cashubtc/cdk/tree/main/crates/cdk-mintd"
type: repos
ingested: 2026-05-27
tags: [cashu, cdk, cdk-mintd, mint, lightning-backend, database, keyset-rotation]
summary: "Official CDK mint daemon — the exact stack ehash-mint embeds. Config resolution, env-var overrides, Lightning backends, database engines, and the keyset-rotation footgun."
credibility: high
---

# CDK cdk-mintd — Cashu mint daemon deployment

Official CDK docs. This is the literal deployment surface of `ehash-mint`'s embedded CDK mint.

## Key findings

- Config resolution order: `--config` path → `./config.toml` → `~/.cdk-mintd/config.toml`. Every option also settable via `CDK_MINTD_*` env vars (`CDK_MINTD_DATABASE`, `CDK_MINTD_LN_BACKEND`, `CDK_MINTD_LISTEN_HOST/PORT`, `CDK_MINTD_USE_KEYSET_V2`).
- **Lightning backends:** `ldk-node` (recommended for testing/embedded), CLN (RPC socket), LND (macaroon + cert). CLN/LND take a fee % (default 2%) and reserve fees. LDK backend config: `bitcoin_network`, `esplora_url`, `storage_dir_path` — switch network to `mainnet` for production.
- **Database engines:** `sqlite` (default local), `redb`, or **`postgres` (recommended for production**, via `CDK_MINTD_DATABASE_URL`).
- **Keyset rotation policy:** unset (default) preserves current version, creates V2 if none; `use_keyset_v2=true` forces V2 and rotates existing V1 on startup; manual `mint-cli rotate-next-keyset`. Rotating keysets while old tokens are outstanding is a correctness hazard.
- Docker images (standard + LDK-node) ship with Prometheus (9090) / Grafana (3011). **Migration notice: back up the DB before upgrading.**
- Gap: docs do **not** spell out mnemonic/seed custody — the operator must handle the mint seed and DB backup out-of-band.

## Relevance to e#

`ehash-mint` wraps CDK, so these knobs apply (mapped onto the `EHASH_MINT__` scheme). Two production signals worth noting: CDK recommends **postgres over sqlite** for production durability/concurrency, and the **"back up before upgrade"** rule plus the keyset-rotation hazard map directly onto e#'s keyset-lifecycle state in SQLite.
