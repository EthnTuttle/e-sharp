# Topics Index

> Broader themes tying concepts together.

Last updated: 2026-07-23

## Contents

| File | Summary | Tags | Updated |
|------|---------|------|---------|
| [ln-node-key-backup](ln-node-key-backup.md) | How LDK & CLN source/store/back up node keys and whether BIP39 backup is possible; seed vs channel-state layers | ldk, core-lightning, bip39, seed, backup, key-custody | 2026-07-23 |
| [lightning-service-providers](lightning-service-providers.md) | LSP protocol stack (LSPS0/1/2/5), JIT channels, market landscape, economics, trust/privacy trade-offs, and relevance to e# | lsp, lsps, jit-channels, liquidity, lightning | 2026-06-21 |
| [fork-management-strategy](fork-management-strategy.md) | End-to-end strategy for maintaining e-sharp's 4 forked submodules: classification, automation tiers, LLM-assisted rebase, verification pipeline | fork-management, git-submodules, llm, automation | 2026-06-17 |
| [ehash-gui-daemon-manager](ehash-gui-daemon-manager.md) | egui desktop app for managing ehash daemon stacks: localhost or remote (SSH/Iroh), 4 slots, JSON persistence | egui, gui, orchestration, ssh, iroh | 2026-06-02 |
| [ehash-lnurl-payment-receiving](ehash-lnurl-payment-receiving.md) | Add Lightning Address alongside the existing BOLT12 offer because OCEAN=BOLT12, Braiins=LN-Address; Rust recipe over cdk-ldk-node | lnurl, lightning-address, bolt12, playbook | 2026-05-28 |
| [ehash-deployment-playbook](ehash-deployment-playbook.md) | End-to-end synthesis: dev-only stack → hardened Linux deployment, with a recommended Nix-native path and alternatives | deployment, devops, playbook | 2026-05-27 |

## Recent Changes

- 2026-07-23: Created LN Node Key Backup topic synthesizing 5 sources across 4 concept articles (5 research agents: LDK seed, LDK channel state, CLN hsm_secret, CLN backup, contrarian)
- 2026-06-21: Created Lightning Service Providers topic synthesizing 7 sources across 5 concept articles (8 deep research agents)
- 2026-06-17: Created fork management strategy topic synthesizing 8 sources across 4 concept articles + playbook output
- 2026-06-02: Created ehash-gui daemon manager topic synthesizing 8 sources across 5 concept articles
- 2026-05-28: Created the e# LNURL payment-receiving playbook
- 2026-05-27: Created the e# deployment playbook synthesizing all 10 deployment concepts
