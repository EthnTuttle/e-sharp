# Known Issues

Issues are tracked in Gitea. Entries marked **fixed** are fixed on the
`rebase/forks-2026-09` branch and stay open until that branch lands.

| # | Severity | Summary | Status |
|---|----------|---------|--------|
| [#2](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/2) | critical | `/v1/ldk/*` loopback guard bypassed by a same-host reverse proxy | **fixed** (router removed; LDK managed through the loopback web UI) |
| [#3](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/3) | high | Iroh `create_melt_quote` is a stub, so forge and mobile melts over Iroh fail | open |
| [#4](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/4) | high | Found-block height estimated as recorded tip + 1, so lagging tips mature a block early | **fixed** (height, maturity and melt window from the node) |
| [#5](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/5) | high | `POST /v1/iroh/pair-token` has no auth and an unbounded token map | **fixed** (operator secret, bounded map) |
| [#6](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/6) | medium | JDC `async_channel` waker hang after pool to solo fallback | open |
| [#7](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/7) | medium | Non-active-keyset proofs are send-exact only; receivers keep unswapped proofs the sender can still spend | open |
| [#8](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/8) | medium | Legacy `ehash` quotes PAID but unminted at the upgrade can never be minted or paid | open |
| [#9](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/9) | medium | LN payout reads cohort supply before rotation; signatures in that window are left out | open |
| [#10](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/10) | medium | Android UI shows one card per keyset and the mint-wide supply, not per-unit balances | open |
| [#11](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/11) | medium | Tips from an abandoned branch stay in `ehash_chain_tips` after a reorg to a lower height | **fixed** (node tip truncates; peer tips cannot lower the height) |
| [#12](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/12) | medium | cdk-ldk-node `/api/*` routes have no auth, CSRF or Host check | **fixed** (Host, Origin and content-type guard; no token, so any local process can still manage LDK) |
| [#13](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/13) | medium | `/v1/boltz/*` has no auth: anyone can create swaps and read swap data | open |
| [#14](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/14) | low | `EhashMeltPayment::get_settings` reports a single `ehash` unit | open |
| [#15](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/15) | low | Forge harvest returns nothing until a wallet refresh has fetched the keyset directory | open |
| [#16](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/16) | low | Block-found trigger records a stale orphaned tip as the block's parent | **fixed** (parent from the node's `getblockheader`) |
| [#17](https://git.virginiafreedom.tech/EthnTuttle/e-sharp/issues/17) | low | `/v1/lnurl/*` management routes have no auth; the public callback grows the invoice map without bound | open |
