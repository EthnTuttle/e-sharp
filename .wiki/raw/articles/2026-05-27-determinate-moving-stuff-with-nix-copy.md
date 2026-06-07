---
title: "Moving stuff around with Nix — nix copy / closures (Determinate Systems)"
source: "https://determinate.systems/blog/moving-stuff-around-with-nix/"
type: articles
ingested: 2026-05-27
tags: [nix, nix-copy, closures, non-nixos, deployment, supply-chain]
summary: "Determinate Systems' reference for deploying to non-NixOS Linux hosts by copying a content-addressed closure with nix copy, then running or nix-profile-installing the binary."
credibility: high
---

# Moving stuff around with Nix (nix copy / closures)

Authoritative vendor blog — the fallback path when e# must land on a stock Debian/Ubuntu host rather than full NixOS.

## Key findings

- Deploy to **non-NixOS Linux** (any host with Nix installed) by copying the closure: `nix copy --to ssh-ng://user@host ".#packages.x86_64-linux.ehash-mint"`. Nix computes the full dependency set; no rsync/scp scripting.
- `--from ssh-ng://...` pulls a closure (build-on-CI-then-pull); `--derivation` copies build-time deps; `--no-check-sigs` skips signature verification (less secure).
- Closures are content-addressed and **signature-verified** against configured binary-cache public keys — supply-chain integrity by default.
- Legacy `nix-copy-closure` is the equivalent on older CLIs.
- On a non-NixOS host you then run the binary directly or `nix profile install` it (versioned, rollback-able profile) and write a plain systemd unit by hand.

## Relevance to e#

If e# deploys to a non-NixOS Linux server, build the flake package in CI, `nix copy` the closure to the host, `nix profile install` it (gives versioned rollback), and pair with a hand-written hardened systemd unit. Avoids needing full NixOS while keeping the reproducible Nix build.
