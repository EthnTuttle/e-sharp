---
title: ehash
description: Stratum V2 mining shares as Cashu ecash.
hide:
  - navigation
  - toc
---

# ehash

> **Alpha software.** Don't put real money behind it yet.

ehash issues [Cashu](https://cashu.tech/) ecash tokens to miners for their Stratum V2 shares. Miners earn ehash proportional to the work they contribute and later melt it to a Lightning invoice once payouts unlock — either when a block they helped find matures, or when Lightning liquidity arrives at the mint.

## Where to start

<div class="grid cards" markdown>

- :material-rocket-launch: **[Run a mint →](setup.md)**

    Walkthrough from `nix develop` to a production `ehash-mint.toml`. Start here.

- :material-sitemap: **[Architecture →](architecture.md)**

    Crate map, Pool vs. Solo data flow, fork dependencies.

- :material-message-text: **[Sv2 messages →](specs/sv2-messages.md)**

    Wire formats for `ShareReport`, `BlockFoundReport`, `ChainTipUpdate`, `MintConnectionSetup`.

- :material-state-machine: **[Keyset lifecycle →](specs/keyset-lifecycle.md)**

    State machine, payout calculation, orphan bucketing.

</div>

## Project status

Roadmap and active work live on the [PioneerHash project board](https://github.com/orgs/PioneerHash/projects/2). Source code: [github.com/PioneerHash/e-sharp](https://github.com/PioneerHash/e-sharp).
