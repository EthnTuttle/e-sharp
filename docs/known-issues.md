# Known Issues

## Mujina: "difficulty not a number" warning

**Status**: External issue (mujina bug)  
**Severity**: Low  
**Impact**: Mining works, but difficulty updates from pool are ignored

### Description

When using mujina-minerd with ehash-translator, you may see warnings like:

```
WARN stratum_v1::client: Error handling notification
    error=Invalid message format: difficulty not a number
```

### Root Cause

Mujina's Stratum V1 client uses `as_u64()` to parse the difficulty value in `mining.set_difficulty` notifications, but the Stratum V1 spec allows floating-point difficulty values. The ehash-translator (via stratum-translation crate) sends difficulty as `f64`.

**Location**: `mujina-miner/src/stratum_v1/client.rs:540`
```rust
let difficulty = arr[0]
    .as_u64()  // Should be as_f64() with conversion
    .ok_or_else(|| StratumError::InvalidMessage("difficulty not a number".to_string()))?;
```

### Workaround

None needed - mining continues to work because:
1. The error is caught and logged as a warning (non-fatal)
2. Mujina uses its default/initial difficulty for share validation
3. Shares are accepted by the pool

### Proper Fix

Fix in mujina to use `as_f64()` and convert to appropriate integer representation:
```rust
let difficulty = arr[0]
    .as_f64()
    .or_else(|| arr[0].as_u64().map(|v| v as f64))
    .ok_or_else(|| StratumError::InvalidMessage("difficulty not a number".to_string()))?;
```

### References

- Stratum V1 spec: difficulty can be integer or float
- Error appears on first share and after each new job

## JDC PoolMining: Share validation incomplete (WIP)

**Status**: In progress  
**Severity**: High  
**Impact**: Shares pass to pool but are not validated locally; ehash minting requires local validation

### Description

The JDC in PoolMining mode now correctly negotiates extranonce size with the downstream translator (fixed 2026-06-18), but local share validation (`validate_share()`) is not yet working because the Cargo workspace patch resolution isn't picking up the local `channels_sv2` fork.

### Root Cause

The `stratum-apps` crate depends on `stratum-core = "0.4.0"` from crates.io, which in turn pulls `channels_sv2 = "^6.0.0"` from crates.io. The workspace `[patch.crates-io]` entries for both crates point to our local forks (now version-matched at 0.4.0 and 6.0.0 respectively), but the lockfile still resolves to the registry versions.

### What's Been Done

1. **Extranonce fix deployed** — `upstream_message_handler.rs` now rebuilds the allocator in the PoolMining early-return path when no downstream is pending.
2. **PoolJob infrastructure added** to local stratum fork:
   - `JobOrigin::PoolJob` variant
   - `ExtendedJob::from_pool_job()` constructor  
   - `ExtendedChannel::on_pool_job()` and `on_pool_prev_hash()` methods
3. **JDC integration** — calls `on_pool_job`/`on_pool_prev_hash` in upstream job/prevhash handlers and during channel open.

### Remaining Steps

1. Delete `forks/sv2-apps/miner-apps/Cargo.lock` and run `cargo generate-lockfile` from that workspace root to force patch resolution.
2. Verify `cargo check --manifest-path forks/sv2-apps/miner-apps/jd-client/Cargo.toml` passes.
3. Build with `cargo build --manifest-path forks/sv2-apps/miner-apps/jd-client/Cargo.toml --release --bin ehash-jdc`.
4. Restart `ehash-jdc` and `ehash-translator` services, verify shares show up as validated (look for `SubmitSharesExtended ... valid share ... ✅` in JDC logs).
5. Confirm ehash minting reports flow to `ehash-mint`.

### Key Files

- `forks/stratum/sv2/channels-sv2/src/server/extended.rs` — `on_pool_job`, `on_pool_prev_hash`
- `forks/stratum/sv2/channels-sv2/src/server/jobs/extended.rs` — `from_pool_job`
- `forks/sv2-apps/miner-apps/jd-client/src/lib/channel_manager/upstream_message_handler.rs` — allocator fix + job/prevhash forwarding
- `forks/sv2-apps/miner-apps/jd-client/src/lib/channel_manager/downstream_message_handler.rs` — initial job registration on channel open

## Tranche units: open issues

**Status**: Open (see [design/tranche-units-2026-09.md](design/tranche-units-2026-09.md))  
**Severity**: Low to Medium  
**Impact**: Edge cases of the per-tranche units (`ehash-t{i}`); no over-issuance

### Non-active proofs send exact only

The mint swaps only proofs on their unit's active keyset (error `12002`,
"keyset inactive: melt or send exact"). Proofs on a Calculating or Melting
keyset, and legacy `ehash` proofs, can be melted or sent in exact
denominations with no change. A receiver stores such proofs unswapped, so the
sender can still spend them until the receiver melts them. NUT-07 only catches
a double spend that already happened, and mobile does not run that check.

### Legacy quotes unminted at the upgrade are not paid

The legacy `ehash` unit is tombstoned at the first start of a tranche-unit mint,
so a legacy quote that was still PAID but unminted can no longer be minted.
Payouts are sized by signed supply, so its share credit is not paid.

### Signatures in flight during an LN payout

For an LN payout the mint reads the cohort's signed supply just before it
rotates. A mint signature landing on the old keyset in that window is not in
the payout basis. This cannot over-issue, but the last melters of that cohort
can be refused once its slice is spent.

### Melt settings report one unit

The melt processor's `get_settings` still reports a single `ehash` key. The
per-unit NUT-05 methods in `/v1/info` are correct.

### Wallet gaps

- The mint's iroh `create_melt_quote` is a stub, so forge and mobile melts over
  iroh fail (this predates tranche units).
- The Android UI still shows one card per keyset and does not use the per-unit
  balances yet.
