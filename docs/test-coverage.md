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

### `e2e_pool_solo_fallback.rs`

| | |
|---|---|
| **Test** | `test_pool_solo_fallback` |
| **Type** | E2E |
| **Timeout** | 240 s |
| **Stack** | Full pool mode (bitcoind, pool, JDS, JDC, translator, ehash-mint, mujina) |

Starts in pool mode with a forced-rate miner and confirms share reports are flowing to the mint. Kills the pool process mid-test, then asserts that:

1. The JDC retries the upstream 3× and logs `"Fallback to solo mining mode"`.
2. A restarted translator can reopen an extended mining channel against the JDC's solo downstream server post-fallback (verified via `"Received: OpenExtendedMiningChannel ... downstream_id="` after the fallback marker).
3. Shares are queued to the mint channel post-fallback (`"ehash mint: share queued"`).
4. The mint task's receiver dequeues the share (`"ehash.report.queued"` after the fallback marker) — proves end-to-end delivery through the mpsc channel.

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
| Solo mining block found → keyset melting (coinbase) | `e2e_solo_mining` |
| Pool → Solo Fallback | `e2e_pool_solo_fallback` |

---

## Missing / Future Tests

Tracked as issues on the repo. Click the issue link for full description and context.

| Area | File | Complexity | Issue |
|------|------|-----------|-------|
| Orphan / Reorg Detection | `e2e_orphan_detection.rs` | Tier 3 | [694d4d6](https://gitworkshop.dev/nevent1qqsxjn2ddd6t3dhg0yrdsd0nzzy6t2hkxquqewg6nywndd55jwv5aegpz3mhxue69uhhyetvv9ujumn8d96zuer9wchct9wf) |
| Duplicate Share Rejection | — | Tier 3 | [a72e73d](https://gitworkshop.dev/nevent1qqs2wtnn6977vxyktlkc7ay0k6msntqtajjup9qhlfqrd7u8zwdr0xspz3mhxue69uhhyetvv9ujumn8d96zuer9wctmggq4) |
| Malformed hpub Rejection | — | Tier 3 | [a293dea](https://gitworkshop.dev/nevent1qqs29y774u0af9gv5rteh0zlvnha8vdudenrmyl30kjkj2j44e06f4gpz3mhxue69uhhyetvv9ujumn8d96zuer9wc22hcaj) |
| JDC Disconnect / Reconnect | — | Tier 3 | [df06a90](https://gitworkshop.dev/nevent1qqsd7p4fptgedn3vw4gsrhjlf4xa8aqhsccvdk3mejrnkp6up6a49zcpz3mhxue69uhhyetvv9ujumn8d96zuer9wc6nydrj) |
