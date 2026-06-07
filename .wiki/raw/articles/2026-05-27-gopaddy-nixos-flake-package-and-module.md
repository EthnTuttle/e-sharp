---
title: "Adding a package and service to NixOS using flakes (gopaddy.ch)"
source: "https://www.gopaddy.ch/en/posts/b14028e/"
type: articles
ingested: 2026-05-27
tags: [nix, nixos, nixos-module, systemd, flake, packaging]
summary: "Practitioner walkthrough of the canonical pattern: expose a package + a NixOS module (systemd unit + typed options) from one flake, then enable it in nixosConfigurations."
credibility: medium
---

# Adding a package and service to NixOS using flakes

Clear walkthrough of the exact pattern e# needs to turn `ehash-mint` into a deployable NixOS service.

## Key findings

- Package lives in `package.nix` (uses a language builder — directly analogous to e#'s `buildRustPackage`); flake exposes it via `packages.${system}.<name> = callPackage ./package.nix {}` plus an `overlays.default`.
- Service is a separate `module.nix` exposed as `nixosModules.<name> = ./module.nix;` — package + module + options all in one flake.
- Module pattern:
  - `options.services.<name> = { enable = mkEnableOption ...; port = mkOption {...}; ... }`
  - `config = mkIf cfg.enable { systemd.services.<name> = { wantedBy = ["multi-user.target"]; serviceConfig = { User/Group; ExecStart = "${pkgs.<name>}/bin/..."; }; }; users.users.<name>.isSystemUser = true; users.groups.<name> = {}; }`
- Consumed in `nixosConfigurations` by adding `<flake>.nixosModules.<name>` to `modules`, applying the overlay, then `services.<name>.enable = true;`.

## Relevance to e#

This is the canonical template for `nixosModules.ehash-mint`: typed options (ports, config path, network), a hardened systemd unit (combine with systemd.exec sandboxing directives), a dedicated system user, and `StateDirectory` for the SQLite DB. Once this exists, deploy-rs/nixos-rebuild can ship it.
