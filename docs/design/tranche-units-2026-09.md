# Unit-per-tranche (2026-09)

Status: Stages A (mint core, store, APIs, swap guard), B (ehash-cli,
ehash-forge), C (mobile, hashboard) and D (spec docs, e2e tests)
implemented on branch `rebase/forks-2026-09`. See the "Stage A-D
implementation notes" at the end for where the code departs from this
text.

## Decision

- One Cashu currency unit per tranche. Each unit has exactly one active
  keyset. All units rotate together on the shared payout trigger (block
  found, LN payment) under one `rotation_lock`, forming one cohort.
- Luck passthrough: a share that lands in tranche i is quoted in unit i,
  whatever the miner's hashrate.
- Weight is not applied at issuance. At payout, from ONE shared post-fee
  sat pool, tranche i gets `pool * w_i * S_i / sum_j(w_j * S_j)`, where
  `S_i` is that cohort's outstanding supply in unit i (the rate per token
  is `pool * w_i / sum_j w_j * S_j`).
- C2 invariant: the tranche slices are disjoint, they sum to at most the
  post-fee pool, and claimants (keyset ids, orphan-bucket entries) are
  deduped.
- The quote-to-keyset binding (37912cc, 67d85bc, acb869f) is removed.
  Units make it unnecessary: CDK enforces `quote.unit == outputs unit`
  at mint, and swaps cannot cross units.

## Why the binding goes away, and what replaces it

The binding existed because with one `ehash` unit and N simultaneously
active keysets, the wallet had to pick the keyset, and a wrong or hostile
pick moved issuance between tranches with different weights. With units:

- A quote is created in unit `ehash-t{i}`. CDK's mint batch rejects any
  outputs that are not in the quote unit (`UnsupportedUnit`), and there is
  only one active keyset per unit. So the wallet has nothing to choose.
- Swap requires input unit == output unit, so tranches stay isolated.

One gap remains. A quote credited in cohort N may be minted after the
rotation, onto K_{N+1} of the same unit. Share-time credit then no longer
matches what was signed on each keyset. **The payout basis therefore moves
from share-time credit to CDK signed supply**:
`S_k = total_issued(k) - total_redeemed(k)` from CDK `keyset_amounts`.
It is read under `rotation_lock` at distribute time. The work of an
unminted quote is paid by the cohort whose keyset signs it. That is the
accepted cost of dropping the binding, and it cannot over-issue. Quotes
that were never minted no longer dilute a cohort.

Cross-cohort migration is closed by a swap guard: swap inputs must be on
the lifecycle-Active keyset of their unit. Without the guard, a holder of
a Melting keyset with a poor ratio could swap into the active cohort and
dilute the miners of the next cohort. Inputs on Expired keysets are
rejected on every path by a Signatory wrapper.

## Unit naming

- The name is derived, not configured: `ehash-t{index}` (t0 = Iron ...
  t4 = Firstfruit with the defaults). CDK normalizes custom units to
  lowercase. Keys derive from `m/129372'/H(UNIT)'/idx'`, where
  `H = sha256(uppercase unit)[0..4] & 0x7fffffff`. A rename would re-key
  the unit and strand its proofs, so names are a pure function of
  `tranche_index`. Tier labels stay display-only metadata.
- `fn tranche_unit(i: usize) -> CurrencyUnit` and
  `fn is_ehash_unit(&CurrencyUnit) -> Option<UnitKind>` (`Tranche(i)` or
  `Legacy`) live in `mint/cdk_mint.rs`. They replace `ehash_unit()`.
- A unit test checks that `ehash`, `ehash-t0`..`ehash-t15` and `sat` have
  no `hashed_derivation_index` collision (CDK also errors at boot through
  `check_unit_string_collision`).
- Startup refuses a tranche config whose count is smaller than
  `1 + max(tranche_index)` over non-Expired lifecycle rows. Adding
  tranches at the top is allowed. Editing floor/ceiling/weight only
  affects future quotes and payouts.

## Legacy `ehash` unit

Existing proofs are in unit `ehash`, spread over several keysets per
cohort (one per tranche, told apart by `ehash_keysets.tranche_index`).
They stay redeemable until they drain.

1. The `ehash` unit stays in `supported_units` and gets the melt
   processor (`PaymentMethod::Custom("ehash")`) and nut05 settings. It
   gets no nut04 mint settings.
2. One-time startup migration (idempotent, keyed on a
   `ehash_meta.legacy_units_migrated` row): every lifecycle row with
   `unit='ehash'` in state Active moves to Calculating with the new
   `PayoutTrigger::UnitMigration`. It is then bucket-forwarded per
   tranche exactly like a retarget, so it is paid in the next payout at
   its tranche weight. Calculating, Melting and Orphaned rows keep their
   state and their existing ratio.
3. Tombstone: rotate the `ehash` unit once with `final_expiry=Some(now)`.
   Its only active keyset is then expired, so `verify_outputs_keyset`
   rejects all outputs in `ehash`. No legacy mint or swap is possible,
   which closes cross-tranche laundering inside the legacy unit. Legacy
   inputs stay valid for melts. The tombstone keyset gets no lifecycle
   row. `init_keysets` skips expired keysets and does not re-rotate
   (the builder skips units whose active keyset is expired).
4. Legacy proofs are melt-only, with exact amounts and no change, until
   their keyset reaches Expired.
5. The fork patch `activate_keyset` (forks/cdk 0f438ee9) is no longer
   called. It is dropped at the next fork rebase, not now, and it is no
   longer an upstreaming candidate.

## Mint changes (summary; per-file detail in Stage A)

- Builder: `configure_unit` and
  `add_payment_processor(unit, Custom("ehash"))` for each tranche unit
  plus legacy. Push the nut04 (tranche units only) and nut05 (all)
  `MethodSettings` per unit.
- Signatory: wrap `DbSignatory` in `CohortSignatory`.
  - `verify_proofs` rejects inputs whose lifecycle state is Expired.
  - `blind_sign`, `keysets` and `rotate_keyset` delegate.
  - No fork edit.
- Rotation:
  - `RotateCallback` takes a `usize` tranche index and calls
    `mint.rotate_keyset(tranche_unit(i), ...)`. CDK deactivates only that
    unit's previous keyset.
  - `activate_all_keysets` and `get_signable_ids` are deleted.
  - Block/LN triggers rotate every tranche, in index order, inside one
    `rotation_lock` hold. The cohort is the set of rotated ids.
  - Retarget keeps its current behaviour: it rotates non-empty tranches
    and bucket-forwards them.
- Startup `reconcile_units()` checks that every tranche has exactly one
  Active lifecycle row equal to CDK's active keyset for `tranche_unit(i)`.
  - On a mismatch after a crash between the CDK rotate and the lifecycle
    write, it adopts the CDK keyset. The old row stays under its existing
    transition, same as today.
- Payout (`distribute_payout_locked`): the aba23f1 idempotence gate, the
  claimant dedupe, the carry-over and the bucket clear are all unchanged.
  - The only change is the basis. `split_weighted_pool` is fed
    `(tranche_index, S_k)` from a `SupplySource` trait
    (`async fn outstanding(&[KeysetId]) -> HashMap<KeysetId,u64>`)
    implemented over `Mint::total_issued/total_redeemed`, and stubbed in
    tests.
  - `total_ehash` in the ratio row is `S_k`.
  - For LN payments, supplies are read before any state transition, so a
    read failure aborts cleanly.
  - The retarget empty-check becomes
    `credited > 0 || outstanding > 0`.
- The share-time credit `total_issued_ehash` stays as informational
  "credited" and keeps its 715e6a0/56391c1 locking. It is shown in the
  API and no longer drives payout.
- Melt:
  - `EhashMeltPayment` accepts any `is_ehash_unit`.
  - It checks `keyset(keyset_id).unit == melt quote unit` explicitly.
  - It **keeps the e50a911 check** that every input is on `keyset_id`.
    One unit spans cohorts with different ratios, so a unit check alone
    would let cheap proofs drain an expensive ratio.
  - Every `Amount::new(.., unit)` uses the keyset's unit, read from the
    new lifecycle `unit` column.
  - `reconcile_pending_melts` filters `is_ehash_unit(&q.unit)`, so C3
    covers tranche-unit melts.
  - The `ehash_melt_redemptions` schema is unchanged.

## Store migration (`keyset/store.rs::migrate`)

- `ALTER TABLE ehash_keysets ADD COLUMN unit TEXT NOT NULL DEFAULT
  'ehash'`. Existing rows backfill to the legacy unit. New rows write
  `ehash-t{i}`.
- `ehash_meta(key TEXT PRIMARY KEY, value TEXT)` for the one-shot legacy
  migration flag.
- `PayoutTrigger::UnitMigration` serialization, with a round-trip test.
- Revert the 37912cc additions (`get_signable_ids`). Keep 10e5662 and
  6138874.

## API changes

Every new field is additive, and older clients ignore it.

- NUT-28 `/v1/mint/quote/ehash/pubkey` and iroh `query_quotes_by_pubkey`:
  - `unit` is the real tranche unit (no longer the hardcoded `"ehash"`).
  - The unit filter accepts any unit string, or `None` for all.
  - `keyset_id` is removed.
  - quote/state/expiry stay, because 1fc0109 and the e2e tests use them.
- `/v1/keysets/lifecycle[/{id}]` and iroh `get_keysets_lifecycle`: add
  `unit`, plus `outstanding_ehash` (CDK signed supply) next to
  `total_issued_ehash` (credited). Keep `block_hash` (from 67d85bc).
- `/v1/tranches` and iroh `get_tranches`: add `unit` per entry.
- `ehash-iroh` `TrancheBalance`: add `unit: String` (`#[serde(default)]`).
  `get_balance` fills `tranches` per unit.
- Iroh `mint_tokens` / `mint_tokens_batch`: remove the binding guard.
  CDK's unit check is enough.
- Swap guard. It applies to HTTP `POST /v1/swap` (an axum layer that
  buffers the JSON body, capped at 64 KiB, exact path) and to iroh
  `swap`: every input keyset must be lifecycle-Active. Otherwise it
  rejects with 12002 "keyset inactive: melt or send exact".
- `/v1/mint/quote/ehash` and `/v1/melt/quote/ehash`: the method stays
  `ehash`, and the unit comes from the request/quote.
- `create_mint_router(mint, ["ehash"])` stays: that list is the method,
  not the unit.

## Wallets

These are the shared rules for cli, forge, mobile and gui. They keep
their own proof stores (no cdk `Wallet`).

- Map each proof to its unit through `/v1/keysets` (id -> unit, active).
  Cache the map, and refresh it when an id is unknown. Balances are
  shown per unit/tranche, each with its tier label and lifecycle state.
- Mint: for each quote, use the active keyset of `quote.unit`. There is
  no binding lookup.
- Send is single-unit. It picks proofs of one unit on its Active keyset
  and splits through swap as needed. For non-Active proofs it sends
  exact denominations only and never splits, since the mint would refuse
  the swap anyway.
- Receive: swap only when the token's keyset is the unit's Active keyset.
  Otherwise store it unswapped (`swapped=false`) and warn, and use
  NUT-07 checkstate to detect a double spend.
- Melt uses per-keyset exact selection (the CLI already does this).
  Forge stops ignoring `_overage`: it bails like the CLI.
- The C5 atomic store, journal and NUT-09 recovery are unchanged.
  - Journal entries record `keyset_id`, so recovery maps each entry to
    its unit.
  - NUT-09 restore iterates every keyset of every ehash unit.

## Removing the binding commits

`git status --porcelain` must be clean first. Then:

1. `git revert --no-edit acb869f`. It is HEAD, so the revert is clean:
   it deletes the percent-decoding dependency (Cargo.toml, Cargo.lock)
   and the encoded-path guard.
2. Remove 37912cc and 67d85bc **manually**, not with `git revert`.
   Their hunks overlap later fixes: lib.rs (7227dfb, 6138874),
   cdk_mint.rs (e50a911, 7227dfb), store.rs (10e5662, 6138874),
   iroh_rpc.rs (42c1c53), cli main.rs (0df24b6) and forge wallet_task.rs
   (60013dd). A revert there would produce conflict resolutions that
   silently drop those fixes.
   - The mint half (37912cc) is removed in Stage A, the wallet half
     (67d85bc) in Stage B.
   - Use `git show 37912cc -- <file>` as the checklist for each file.
3. Keep `block_hash` in lifecycle info and the NUT-28 quote fields from
   67d85bc.

## Invariants to test

- C2: across randomized cohorts (weights, supplies, orphan buckets,
  carry-over), `sum(slices) <= pool_post_fee`, slices are disjoint, and
  each claimant appears once.
- No over-issuance per unit: `sum_k(ratio_k * S_k) <= paid pool`.
- A quote in unit t_i cannot be minted with outputs in t_j or `ehash`.
- A swap with a Melting/Calculating input is refused. An Expired input
  is refused on swap, melt and checkstate-to-spend.
- Legacy tombstone: minting or swapping in `ehash` fails; a legacy melt
  succeeds at the migrated ratio.
- Restart: `reconcile_units` restores one active keyset per unit;
  migration and tombstone run only once.
- Still green: C3 melt reconciliation, aba23f1 race, 715e6a0/56391c1
  lost update, ad3bd6c carry-forward, 6138874 found height, e50a911
  mixed-keyset rejection, C5 crash tests.

## Stages

See the ordered plan below. Each stage builds and passes its own tests
before the next one starts.

### A. Mint core, store, APIs, removal of the binding

Revert acb869f and hand-remove 37912cc. Add tranche units, the
`CohortSignatory`, per-unit rotation, the supply-based payout basis,
per-unit melt, the store `unit` column plus the legacy migration and
tombstone, the API fields and the swap guard.

### B. ehash-cli and ehash-forge

Hand-remove 67d85bc. Add unit-aware stores, mint, send, receive and melt,
and fix the forge overage handling.

### C. ehash-mobile-core/uniffi and ehash-gui

Add unit-aware swap, balances, `TrancheBalance.unit` and the GUI
per-unit views.

### D. ehash-spec docs and ehash-tests e2e

Rewrite the "ehash as a Unit" and lifecycle docs. Update the e2e tests
for real units, rewrite `e2e_multi_keyset_activation`, and add e2e tests
for legacy drain and the swap guard.

## Stage A implementation notes

Where the code departs from the text above, and what is still open.

Deviations:

- Tombstone expiry. CDK's `is_expired` is strict (`final_expiry < now`),
  so the tombstone rotates with `final_expiry = now - 1`, not `now`.
  `tombstone_legacy_unit` is a no-op once the legacy active keyset is
  expired, and that state persists across restarts.
- `reconcile_units` crash repair. A stale Active row for a tranche (CDK
  already rotated that unit) is retired to Calculating with
  `PayoutTrigger::UnitMigration`, and it rides the orphan bucket into
  the next payout like a migrated legacy row. It is not left "under its
  existing transition", because a crash window has no transition to
  finish. The CDK keyset is adopted when it has no row. If it already
  has a row, the unit is rotated again.
- Swap guard scope. The guard refuses any input keyset that has no
  lifecycle row, or whose row is in the legacy unit, in addition to
  non-Active rows. The guard is open when no keyset manager is attached
  (tests and bare mints). The HTTP layer answers 413 above 64 KiB and
  passes a body that does not parse as a swap request through to CDK.
- The quote unit filter (NUT-28 `/v1/mint/quote/ehash/pubkey`, iroh
  `query_quotes_by_pubkey`) treats `"ehash"` as the whole ehash family,
  so existing clients and e2e tests that filter on `ehash` still see
  tranche-unit quotes. Any other string matches exactly.
- Startup is fail-closed. A shrunk tranche config, a failed legacy
  migration, a failed `reconcile_units` or a failed tombstone aborts
  startup.
- `SupplySource` fallback. Without a source attached (unit tests only),
  the payout basis falls back to the credited `total_issued_ehash`. In
  the daemon the source is always the CDK mint, and a read error aborts
  the payout (`ManagerError::SupplyReadFailed`).
- iroh `get_balance` now reports Active, Calculating and Melting keysets
  sized by outstanding supply, and `total_ehash` is their sum. Before,
  it was the credited sum over Active and Melting keysets.
- `initialize_active_keysets` stays in the manager for its tests only.
  The daemon uses `reconcile_units`.

Open issues:

- The LN pre-read happens before rotation, so a signature in flight on
  the old keyset at that moment is not in `S_k`. This cannot
  over-issue, but the last melters of that cohort can be refused once
  the slice is spent.
- Legacy quotes that are unminted at migration become unmintable after
  the tombstone. Under the supply basis their share credit is not paid.
- The melt processor's `get_settings` still reports a single `ehash`
  key.
- `e2e_multi_keyset_activation` assumes N active keysets in one unit and
  is expected to fail (not run here) until it is rewritten in Stage D
  (done, see the Stage D notes).

## Stage B implementation notes

The wallet rules live in `ehash-cli/src/units.rs` (`KeysetDirectory`,
`plan_send`, `exact_subset`), and forge uses them too. The wallet half
of 67d85bc is gone: `Quote.keyset_id` and `get_ehash_keyset_id` are
removed, and minting uses `KeysetDirectory::active_keyset(&quote.unit)`.
The wallet-side "active" check means CDK-active, a tranche unit, and not
expired, so the legacy tombstone never counts as active.

Deviations:

- The mint gains an iroh `check_state` RPC (NUT-07), because forge
  talks to the mint over iroh and had no checkstate path.
- Send tries an exact subset over all of the unit's proofs first. That
  subset can include non-Active proofs, since no swap is needed. Only
  when no exact subset exists does it split proofs on the Active keyset.
- Receive groups proofs by keyset and swaps each swappable group
  separately. Unswappable proofs are checked with NUT-07 and then stored
  unswapped with a warning. The store has no `swapped` flag.
- CLI and forge melt selection prefers an exact subset, then falls back
  to the old greedy selection. Forge now bails on overage, both before
  the quote and after it (for `amount + fee_reserve`).
- Forge pair harvest builds a token from the single unit with the
  largest balance, because a token carries one unit.
- The forge keyset table shows local proof balances for every lifecycle
  state, including Active. Before, the Active row showed the credited
  `total_issued_ehash`. Keysets that are not in the lifecycle API still
  show as Active.
- The unit of each proof comes from its keyset through `/v1/keysets` on
  every refresh. The keyset map is not cached across refreshes.

Open issues:

- The mint's iroh `create_melt_quote` is a stub: its reply has
  `quote_id` and no `state`, so it does not parse as a
  `MeltQuoteResponse`. As a result, forge melt over iroh fails. This
  predates Stage B.
- Proofs received unswapped are still spendable by the sender. NUT-07
  only catches a double spend that has already happened.
- Forge harvest has no unit map until the wallet task has refreshed
  against the mint once. Until then it finds nothing to harvest.
- Mobile and GUI receive and harvest of tranche-unit tokens are
  Stage C.

## Stage C implementation notes

Mobile (`ehash-mobile-core`) has its own copy of the unit rules in
`src/units.rs` (`KeysetDirectory`, `LocalUnitBalance`), built from the
mint's iroh `get_keysets`. It does not depend on ehash-cli, which pulls
in reqwest. The rules match ehash-cli: "active" means CDK-active, a
tranche unit, and not expired.

- `swap_pending_proofs` groups unswapped proofs by keyset and swaps
  only groups on their unit's active keyset. Each group is swapped onto
  that same keyset under its own journal entry. Other proofs keep
  `swapped=false` and are reported in the new `SwapResult.skipped_count`
  and `skipped_amount`.
- `TrancheBalance` gains `unit` and `keyset_id`, and `TokenBalance`
  gains `units` (the tranches summed per unit). `mint_get_balance` now
  deserializes `ehash_iroh::TokenBalance` and converts it.
- New export `get_local_unit_balances(mint_node_id, store_path)`: the
  local balance per unit, with the amount on the active keyset and the
  amount still unswapped.
- `ehash-mobile-protocol`: `unit` on `TrancheBalance` and
  `PushEvent::NewTokens`, with a serde default.
- Android: `OfflineCache` stores the new fields. It reads older caches
  that lack them. The swap log reports skipped proofs. The Android build
  was not run.

hashboard (`ehash-gui`): the new `wallet::tranche` model holds the local
balance per unit, with tier label, per-state split, a summary state and
`estimated_sats`. The wallet section shows it as a grid. `handle_melt`
checks that the keyset is Melting, that it is in an ehash unit, and
that the unit on its lifecycle row matches the unit in the mint's
keyset list. It quotes in that unit and requires an exact selection.

Deviations:

- `import_token` still works offline and stores every proof unswapped.
  Whether a proof can be swapped is decided in `swap_pending_proofs`,
  which has a mint connection. `import_token` now returns the token's
  unit in `ImportResult.unit` and refuses tokens in non-ehash units
  (e.g. `sat`).
- The swap helper's `rpc_call` now unwraps the mint's `{"result": ...}`
  envelope. Before, `get_keysets` and `get_keyset_keys` never parsed
  against a real mint, so the background swap always failed. This bug
  predates the tranche units.
- hashboard has no send or receive, so the Stage B send and receive
  rules have nothing to apply to there. Its melt command
  (`WalletCommand::ExecuteMelt`) is also not wired to any UI yet.
- hashboard did not build on this branch: `Secp256k1::new()` needs the
  `alloc` feature, which nothing enabled after the fork bump. The fix is
  a one-line feature flag in `crates/ehash-gui/Cargo.toml`.

Open issues:

- Received proofs off the active keyset stay spendable by the sender,
  on mobile as in the CLI. Mobile does not run a NUT-07 check on them.
- The mobile wallet cannot melt: `execute_melt` over iroh takes no
  proofs, and the mint's iroh `create_melt_quote` is a stub (see the
  Stage B notes).
- The Android UI still shows one card per keyset (`tranches`). It does
  not use `TokenBalance.units` or `get_local_unit_balances` yet.

## Stage D implementation notes

Docs: ehash-spec `token-economics.md` and `keyset-lifecycle.md` are
rewritten around the units, and `http-api.md`, `configuration.md`,
`cli.md`, `melt-flow.md`, `overview.md` and `sv2-protocol.md` are
updated to match. The project docs (glossary, architecture, user guide,
known issues) cover tranche units, per-unit balances and exact-only
sends of non-active proofs.

Tests:

- `tests/common/mod.rs` is an in-process mint harness. It runs the
  daemon's startup sequence (migrate, reconcile units, tombstone) with
  a Lightning backend that pays every invoice. It needs no mining
  stack, so `e2e_swap_guard` and `e2e_legacy_unit_drain` run in the
  quick suite and are not `#[ignore]`.
- `e2e_swap_guard`: a Melting keyset's proofs get 12002 on swap. They
  go out as an exact send, the receiver stores them unswapped and melts
  them, and a swap on the new Active keyset still works.
- `e2e_legacy_unit_drain`: a pre-migration store with minted and
  unminted legacy credit. The row is migrated to Calculating
  (`UnitMigration`) and bucketed, and the unit is tombstoned. Legacy
  mint and swap are refused. The next LN payout pays the legacy keyset
  from its signed supply only, the melt works in `ehash` and is refused
  in `ehash-t1`, and a restart repeats neither step.
- `integration_mint_api` checks `/v1/tranches` (unit per index) and the
  per-unit nut04/nut05 methods in `/v1/info` (nut05 also lists
  `ehash`).
- The dev-stack e2e tests now find keysets per unit
  (`helpers::tranche_units`, `wait_for_keyset_state(.., unit)`) and check
  payouts against signed supply (`helpers::payout_basis`).
  `e2e_multi_keyset_activation` is rewritten to check one Active keyset
  per unit and cohort rotation.

Deviations: none from the design. The swap guard and legacy drain
tests use the in-process harness rather than the dev stack, since
neither needs mining.

Open issues:

- The dev-stack e2e tests (`#[ignore]`, need bitcoind, JDC and the
  translator) are built but were not run in this stage.
- The Stage A-C open issues remain (LN pre-read window, unpaid legacy
  quotes unminted at migration, melt `get_settings`, iroh melt stub).
