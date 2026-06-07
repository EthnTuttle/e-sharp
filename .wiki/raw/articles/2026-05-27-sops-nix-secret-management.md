---
title: "Secret management on NixOS with sops-nix (Mic92 + Stapelberg 2025)"
source: "https://github.com/Mic92/sops-nix"
type: articles
ingested: 2026-05-27
tags: [nix, nixos, secrets, sops-nix, agenix, age, loadcredential, security]
summary: "sops-nix keeps secrets encrypted in-repo and decrypts them at activation onto a tmpfs (/run/secrets), never into the world-readable Nix store. Found independently by two research agents."
credibility: high
secondary_source: "https://michael.stapelberg.ch/posts/2025-08-24-secret-management-with-sops-nix/"
---

# Secret management on NixOS with sops-nix

Official tool README plus Stapelberg's Aug-2025 walkthrough. **Corroborated by two independent research agents.** Directly answers the e# gap: how to keep the Noise authority key, mint seed, and bitcoind RPC password out of configs and the world-readable `/nix/store`.

## Key findings

- **The Nix store is world-readable** — secrets must never be written into a config file or script that lands in `/nix/store`. This is the core risk.
- Decrypted secrets land in `/run/secrets/<name>` on a **tmpfs**; only encrypted blobs live in the repo/store.
- **age via SSH keys** is the recommended flow: derive an age identity from an existing SSH key with `ssh-to-age` (machines use `/etc/ssh/ssh_host_ed25519_key`). GPG also supported but age is preferred. `.sops.yaml` `creation_rules` control which recipients decrypt which files.
- Host config: `sops.age.sshKeyPaths = [ "/etc/ssh/ssh_host_ed25519_key" ];` + `sops.defaultSopsFile` + `sops.secrets."x" = {};`.
- Per-secret options that matter for a daemon: `owner` (the service user), `restartUnits` (restart `ehash-mint.service` on secret rotation).
- **Three delivery patterns:** (a) inject contents via a script, (b) systemd `EnvironmentFile=` pointing at the decrypted path, (c) systemd `LoadCredential=` — best for `DynamicUser` services, since systemd manages credential-file perms and exposes them at `/run/credentials/<svc>/`.
- **agenix vs sops-nix:** agenix = simpler one-secret-one-file (needs `--rekey` on host/key changes); sops-nix = scales for many bundled secrets, supports YAML/JSON/env/ini/binary + templates. For a mint with several related secrets, sops-nix fits better.

## Relevance to e#

The mint's authority secret key, `mint_seed`, and `bitcoin_rpc.password` are exactly the kind of values that must not hit the Nix store. With a `DynamicUser` hardened unit, `LoadCredential=` is the cleanest delivery; otherwise `EnvironmentFile=` carries `EHASH_MINT__*` secret overrides.
