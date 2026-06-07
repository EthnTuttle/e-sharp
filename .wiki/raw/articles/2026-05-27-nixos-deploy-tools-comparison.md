---
title: "Deployment tools: NixOps vs deploy-rs vs colmena vs nixos-rebuild (NixOS Discourse)"
source: "https://discourse.nixos.org/t/deployment-tools-evaluating-nixops-deploy-rs-and-vanilla-nix-rebuild/36388"
type: articles
ingested: 2026-05-27
tags: [nix, nixos, deployment, colmena, deploy-rs, nixos-rebuild, decision-matrix]
summary: "Authoritative NixOS community comparison of remote-deployment tools across maturity, rollback, multi-host support, and secrets handling."
credibility: high
---

# NixOS remote-deployment tools comparison

Authoritative community thread (incl. core contributors) — the single best decision matrix for picking a deploy tool.

## Key findings

- **nixos-rebuild --target-host**: simplest, built-in, stable; single target per invocation; **no automatic rollback**. Good for one host.
- **deploy-rs**: active, automatic fallback to previous generations, prevents lockouts; adds complexity vs nixos-rebuild; sudo-password prompts can be awkward.
- **colmena**: active, growing; native multi-host; lets you **reference machine-A config from machine-B** (reverse proxies, wireguard mesh, Prometheus scraping); has built-in secrets support. Downsides: lacks remote evaluation and nix-output-monitor support; uses its own output (not `nixosConfigurations`).
- **NixOps**: conceptually ideal multi-host tool but effectively abandonware/uncertain future — avoid for new projects.
- **morph**: minimal; carries colmena-style cross-referencing.

## Relevance to e#

For a single e# host, `nixos-rebuild --target-host` is enough. For rollback safety, deploy-rs. If e# grows to multiple coordinated hosts (mint + separate bitcoind/LN box scraped by a Prometheus host), colmena's cross-host references become valuable.
