# e# Repo Knowledge Base

> Repo-local knowledge base for the **e# (ehash) project**. Five areas: (A) **DevOps/deployment tooling** — building/packaging, systemd services, IaC, secrets, backups, observability, CI/CD; (B) **protocol & integration** — Lightning payment-receiving (BOLT12 + LNURL/Lightning Address), Lightning Service Providers (LSPS/JIT channels/liquidity), Ark/Bark melt-to-VTXO payout rail; (C) **GUI tooling** — egui daemon manager (SSH/Iroh remote, multi-slot orchestration, process supervision); (D) **fork management** — submodule maintenance, LLM-assisted rebase, cargo [patch] patterns; (E) **Ark/Bark** — protocol fundamentals, CDK integration, trust model, Lightning interop.

Last updated: 2026-07-29

## Scope

This wiki is **repo-specific** to the e# project at `/home/ethan/code/e-sharp`. It is local-only and never pushed upstream. Started as a deployment-tooling wiki (2026-05-27) and broadened to a general e# repo knowledge base covering deployment, LNURL/payment-receiving, and GUI daemon management research.

## Statistics

- Sources: 155 raw documents (144 articles, 11 repos)
- Articles: 72 compiled wiki articles (65 concepts, 6 topics, 2 references)
- Outputs: 27 generated artifacts (2 assessments, 3 playbooks, 17 plans, 1 ADR, 4 specs, 1 report)
- Last compiled: 2026-07-29

## Quick Navigation

- [config.md](config.md) — Wiki configuration & scope
- [log.md](log.md) — Activity log
- [All Sources](raw/_index.md)
- [Concepts](wiki/concepts/_index.md)
- [Topics](wiki/topics/_index.md)
- [References](wiki/references/_index.md)
- [Outputs](output/_index.md)

## See Also

- `~/.wiki/topics/ehash` — the broader ehash topic wiki (Cashu/Sv2 share issuance concepts)
- `~/.wiki/topics/ldk-server` — LDK Lightning node deployment patterns
- `~/.wiki/topics/bitcoin-mining-payout-schemas` — payout/accounting context
