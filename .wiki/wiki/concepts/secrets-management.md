---
title: "Secrets Management for the e# Mint"
category: concept
sources:
  - raw/articles/2026-05-27-sops-nix-secret-management.md
created: 2026-05-27
updated: 2026-05-27
tags: [secrets, sops-nix, agenix, nix-store, loadcredential, security, key-custody]
aliases: [sops-nix, ehash secrets, mint key management]
confidence: high
volatility: warm
verified: 2026-05-27
summary: "The e# mint holds high-value secrets (Noise authority key, mint seed, bitcoind RPC password) that must never land in a config file or the world-readable Nix store. sops-nix/agenix encrypt them in-repo and decrypt to a tmpfs at activation; systemd LoadCredential delivers them to the daemon."
---

# Secrets Management for the e# Mint

> `ehash-mint` carries secrets whose disclosure is catastrophic: the Sv2 Noise `authority_secret_key`, the CDK `mint_seed`, and the `bitcoin_rpc.password`. The cardinal rule on a Nix-based deployment is that **the `/nix/store` is world-readable** — so none of these may be written into any config, script, or derivation that lands in the store.

## The threat: world-readable Nix store

The example mint config ships these secrets inline (`authority_secret_key`, optional `mint_seed`, `[bitcoin_rpc].password`). On a Nix deployment, embedding them in a config file evaluated into the store would expose them to every local user. The fix is to keep only **encrypted** blobs in the repo/store and decrypt at runtime onto a tmpfs that never touches disk.

## sops-nix (recommended) and agenix

**sops-nix** encrypts secrets at rest (age, with SSH keys as identities) and decrypts each into `/run/secrets/<name>` (tmpfs) at system activation. The machine's SSH host key (`/etc/ssh/ssh_host_ed25519_key`, via `ssh-to-age`) grants it decryption capability — no separate key management. `.sops.yaml` `creation_rules` list which recipients can decrypt which files. Per-secret options that matter for the mint:

- `owner` — set to the `ehash-mint` service user.
- `restartUnits = [ "ehash-mint.service" ]` — restart the daemon when a secret rotates.

**agenix** is the simpler alternative (one secret, one file, one recipient list) but needs `agenix --rekey` on every host/key change. For a mint with several related secrets and possible env/template needs, **sops-nix scales better**.

## Delivering secrets into the daemon

Three patterns, in rough order of preference for a hardened unit:

1. **`LoadCredential=`** — best for a `DynamicUser` service; systemd manages credential-file permissions and exposes them at `/run/credentials/ehash-mint/`. Cleanest with the hardening in [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md)).
2. **`EnvironmentFile=`** pointing at the sops-decrypted path — natural carrier for `EHASH_MINT__*` secret overrides (e.g. `EHASH_MINT__SV2__AUTHORITY_SECRET_KEY`).
3. Inject file contents via a small activation script.

Because deploy-rs has **no built-in secrets** (see [[nixos-deployment|NixOS Deployment]] ([NixOS Deployment](../concepts/nixos-deployment.md))), sops-nix is the standard companion in a deploy-rs flow.

## Relationship to backups

Secrets and durable state overlap: losing the `mint_seed` or LDK keys is a *loss* event, not just a *disclosure* event. Secret custody and backup strategy are two sides of the same coin — see [[stateful-data-backups-and-custody|Stateful Data, Backups & Key Custody]] ([Stateful Data, Backups & Key Custody](../concepts/stateful-data-backups-and-custody.md)).

## See Also

- [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md)) — LoadCredential/EnvironmentFile delivery into the unit
- [[nixos-deployment|NixOS Deployment]] ([NixOS Deployment](../concepts/nixos-deployment.md)) — sops-nix fills deploy-rs's secrets gap
- [[stateful-data-backups-and-custody|Stateful Data, Backups & Key Custody]] ([Stateful Data, Backups & Key Custody](../concepts/stateful-data-backups-and-custody.md)) — losing a secret is also a fund-loss event
- [[bip-322-signing-for-ocean|BIP-322 Signing for OCEAN]] ([BIP-322 Signing for OCEAN](../concepts/bip-322-signing-for-ocean.md)) — side-channel signing seed custody
- [[lightning-address-domain-and-https|Lightning Address Domain & HTTPS]] ([Lightning Address Domain & HTTPS](../concepts/lightning-address-domain-and-https.md)) — DNS API token (when DNS-01 is needed) goes through this same path
- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md))

## Sources

- [Secret management on NixOS with sops-nix](../../raw/articles/2026-05-27-sops-nix-secret-management.md) — encrypt-in-repo, decrypt-to-tmpfs, LoadCredential delivery, agenix comparison
