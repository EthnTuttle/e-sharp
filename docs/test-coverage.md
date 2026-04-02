# Test Coverage

This document summarises the tests in `crates/ehash-tests/` and identifies gaps in coverage.

## Existing Tests

### `integration_mint_api.rs`

| | |
|---|---|
| **Test** | `test_mint_api_starts` |
| **Type** | Integration |
| **Timeout** | 60 s |
| **Stack** | `ehash-mint` binary only |

Spawns a standalone `ehash-mint` process, waits for `GET /v1/info` to respond, and asserts that a fresh wallet has no quotes. Lightweight smoke check that the mint binary starts and its HTTP API is accessible.

---

### `e2e_quote_flow.rs`

| | |
|---|---|
| **Test** | `test_mine_shares_and_query_quotes` |
| **Type** | E2E |
| **Timeout** | 180 s |
| **Stack** | Full (bitcoind, pool, JDS, JDC, translator, ehash-mint, mujina) |

Starts the full dev stack, runs mujina-minerd, and waits for at least 2 PAID quotes to appear. Verifies quote filtering by unit (`ehash`) and state, and checks that each quote has a non-empty ID, positive amount, PAID state, and correct unit.

---

### `e2e_quote_to_token.rs`

| | |
|---|---|
| **Test** | `test_mine_shares_mint_tokens_verify_balance` |
| **Type** | E2E |
| **Timeout** | 180 s |
| **Stack** | Full |

Extends the quote-flow test by minting all PAID quotes into Cashu proofs. Asserts that the `TokenStore` balance equals the total minted amount, all proofs reference the correct mint URL, and proof secrets are valid. Covers the complete share → quote → token pipeline.

---

### `e2e_mint_connection_setup.rs`

| | |
|---|---|
| **Test** | `test_mint_connection_setup_exchange` |
| **Type** | E2E |
| **Timeout** | 90 s |
| **Stack** | Full (no mining required) |

Validates the Sv2 `MintConnectionSetup` message exchange between the mint and JDC. Parses structured JSON logs from both services and checks that the coinbase scriptPubKey sent by the mint (22 bytes for P2WPKH or 34 bytes for P2TR) is correctly received by the JDC.

---

### `e2e_bolt12_rotation.rs`

| | |
|---|---|
| **Test** | `test_bolt12_payment_triggers_keyset_rotation` |
| **Type** | E2E |
| **Timeout** | 360 s (includes ~120 s CLN channel setup) |
| **Stack** | Full + CLN + LND |

Mines shares, mints tokens, fetches the BOLT12 offer from the mint, pays it via CLN (1 sat threshold), and asserts that the keyset transitions to the `melting` state. Covers the primary Lightning-triggered keyset rotation lifecycle.

---

### `e2e_multi_miner.rs`

| | |
|---|---|
| **Test** | `test_multi_miner_distinct_pubkeys` |
| **Type** | E2E |
| **Timeout** | 240 s |
| **Stack** | Full |

Runs two concurrent mujina miners with distinct `hpub` values. Asserts that quotes are isolated per pubkey (no overlap), each wallet independently mints tokens, proof secrets are disjoint between wallets, and token amounts are within ±50% of each other (proportional share distribution).

---

### `e2e_melt_flow.rs`

| | |
|---|---|
| **Test** | `test_mine_shares_mint_melt` |
| **Type** | E2E |
| **Timeout** | 420 s (includes ~120 s CLN channel setup + deferred LND channel setup) |
| **Stack** | Full + CLN + LND |

Full NUT-05 redemption path: mines shares, mints Cashu tokens, pays the BOLT12 offer via CLN to trigger keyset rotation, defers LND channel setup until after BOLT12 (to avoid blinded-path routing conflict), then creates an LND bolt11 invoice and executes the melt. Asserts the keyset's `redeemed_ehash` counter increases and `remaining_sats` decreases.

---

### `e2e_keyset_expiry.rs`

| | |
|---|---|
| **Test** | `test_melting_keyset_expires` |
| **Type** | E2E |
| **Timeout** | 300 s |
| **Stack** | Full + CLN + LND |

Mines shares, mints tokens, then pays the BOLT12 offer to enter melting state — but intentionally does not redeem the tokens. Uses a very short `melting_duration_secs = 5` and `state_check_interval_secs = 2` (set via `EhashMintConfig` overrides in `DevConfig`) to trigger expiry within seconds. Asserts the keyset reaches `expired` state with `redeemed_ehash == 0` and `total_issued_ehash > 0`.

---

## Coverage Summary

| Area | Covered by |
|------|-----------|
| Mint HTTP API startup | `integration_mint_api` |
| Share → PAID quote pipeline | `e2e_quote_flow` |
| PAID quote → Cashu token | `e2e_quote_to_token` |
| Sv2 `MintConnectionSetup` message | `e2e_mint_connection_setup` |
| BOLT12 payment → keyset rotation | `e2e_bolt12_rotation` |
| Multi-miner quote isolation | `e2e_multi_miner` |
| Cashu token → sat redemption (melt) | `e2e_melt_flow` |
| Melting window expiry (tokens forfeited) | `e2e_keyset_expiry` |

---

## Missing / Future Tests

The following scenarios have no test coverage yet. Implementation status has been verified against the codebase — most production code is already in place.

### Tier 2 — Moderate complexity (needs solo mode dev environment setup)

**Solo Mining E2E** (`e2e_solo_mining.rs`)
- All production code is complete:
  - `BlockFoundReport` (type `0x01`): defined in `ehash-sv2/src/messages.rs`, sent by JDC in solo mode (`jd-client/.../downstream_message_handler.rs:1329`), handled by mint (`ehash-mint/src/lib.rs:509-553`) → keyset `Active → Calculating`
  - `ChainTipUpdate` (type `0x03`): defined in `ehash-sv2/src/messages.rs`, sent on every new prev_hash in solo mode (`jd-client/.../template_message_handler.rs:455-465`), drives 100-block confirmation counting and orphan detection
  - Coinbase-based lifecycle: `handle_block_found()` + `check_confirmations()` in `ehash-mint/src/keyset/manager.rs:118-398`; ratio calculated from Bitcoin RPC `get_coinbase_value()`
- Requires: DevConfig flag for solo mode (no upstream pool), regtest block mining to trigger 100-block maturity

**Pool → Solo Fallback** (`e2e_pool_solo_fallback.rs`)
- Fully implemented: `jd-client/src/lib/mod.rs:372-442`, `jd-client/src/lib/jd_mode.rs`
- Auto-detect upstream failure, switch `JD_MODE` enum, reconnect loop
- Test: start with pool, kill pool mid-test, verify JDC switches mode and continues issuing shares

### Tier 3 — Needs orchestration or minor production work first

**Orphan / Reorg Detection** (`e2e_orphan_detection.rs`)
- ~75% implemented: RPC querying works, `Orphaned` state + bucket chaining in `ehash-mint/src/keyset/manager.rs:251-305`
- Test helpers already exist: `get_best_block_hash()` and `invalidate_block()` in `ehash-tests/src/helpers.rs:283-343`
- Requires solo mode setup first; test: mine block → Calculating, `invalidateblock` → Orphaned, mine new block to 100 confirmations → bucketed into next Melting keyset
- See `specs/orphan-detection-ldk-melt.md`

**Duplicate Share Rejection**
- Already implemented in `ehash-mint/src/mint/quote.rs:161-171` (in-memory HashMap + expiry cleanup)
- Unit or integration test sufficient

**Malformed `hpub` Rejection**
- Currently warns but does not reject (`ehash-mint/src/mint/cdk_mint.rs:293-312`)
- Validation should be tightened before writing a meaningful test

**JDC Disconnect / Reconnect**
- Retry with exponential backoff + 10k share buffer + file fallback after 30s present in `forks/sv2-apps/.../ehash_mint/mod.rs`
- Full reconnect path needs further investigation before testing
