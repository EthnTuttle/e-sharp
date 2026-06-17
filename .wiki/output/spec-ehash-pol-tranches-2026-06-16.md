---
title: "Spec: Proof of Liabilities for ehash Tranches/Keysets"
type: spec
format: spec
sources:
  - output/spec-ehash-pol-implementation-2026-06-15.md
  - wiki/theses/ehash-pol-post-expiry-audit.md
  - wiki/concepts/share-tokenization-landscape.md
  - wiki/concepts/mining-pool-payout-scheme-mathematics.md
  - ~/.wiki/topics/ehash/wiki/concepts/proof-of-liabilities.md
  - ~/.wiki/topics/ehash/wiki/concepts/keyset-lifecycle.md
  - ~/.wiki/topics/ehash/wiki/concepts/cooperative-verification.md
  - crates/ehash-mint/src/keyset/state.rs
  - crates/ehash-mint/src/keyset/config.rs
  - crates/ehash-mint/src/http/tranche_config.rs
  - crates/ehash-mint/src/mint/amount.rs
generated: 2026-06-16
---

# Spec: Proof of Liabilities for ehash Tranches/Keysets

> Generated from the local `.wiki/` knowledge base (40 articles) + hub `ehash` topic wiki (7 articles). Extends `spec-ehash-pol-implementation-2026-06-15.md` with multi-tranche semantics, share-log commitments for weighted-ratio verification, and orphan-keyset audit linkage.

## Executive Summary

ehash's difficulty-tranche model means N keysets (one per tranche) rotate together on a single payout trigger. This spec defines how Proof of Liabilities works across tranches: one SMT per keyset (per tranche), a rotation-level envelope event linking all tranche audits together, verifiable weighted-ratio proofs anchored to share-hash commitments, and a dual-publication strategy for bucketed orphan keysets.

## System Architecture

```
┌───────────────────────────────────────────────────────────────────────────┐
│                      Rotation Event (Block Found / LN Payment)             │
│                                                                           │
│  PayoutTrigger fires → N keysets transition together (one per tranche)    │
│                                                                           │
│  Tranche 0 (Iron)   → keyset_id_0 → Active → Calculating → Melting → ⌛ │
│  Tranche 1 (Bronze) → keyset_id_1 → Active → Calculating → Melting → ⌛ │
│  Tranche 2 (Silver) → keyset_id_2 → Active → Calculating → Melting → ⌛ │
│  Tranche 3 (Gold)   → keyset_id_3 → Active → Calculating → Melting → ⌛ │
│                                                                           │
│  Weighted ratio calculation:                                              │
│    total_available = coinbase - mint_fee                                   │
│    weighted_total  = Σ(weight_i × issued_ehash_i)                         │
│    pool_share_i    = (weight_i × issued_ehash_i) / weighted_total         │
│    ratio_i         = (pool_share_i × total_available) / issued_ehash_i    │
└───────────────────────────────────────────────────────────────────────────┘

          ⌛ After melting_expiry_blocks, all N transition to Expired

┌───────────────────────────────────────────────────────────────────────────┐
│                      PoL Publication (on Expired transition)               │
│                                                                           │
│  For EACH expired keyset (per tranche):                                   │
│    1. Build SMT from all blind signatures issued under that keyset         │
│    2. Serialize to CBOR → upload to blossom                               │
│    3. Publish kind:38174 Nostr event (d-tag = keyset_id)                  │
│                                                                           │
│  PLUS one rotation envelope event (kind:38175):                           │
│    Links all N keyset events together                                     │
│    Contains: trigger proof, share-log root, per-tranche weights/totals    │
│    Enables cross-tranche weighted-ratio verification                      │
└───────────────────────────────────────────────────────────────────────────┘

┌───────────────────────────────────────────────────────────────────────────┐
│                      Orphan Keyset Audit                                   │
│                                                                           │
│  Orphaned keyset (block reorg):                                           │
│    1. Gets its OWN SMT + Nostr event (proves what was issued)             │
│    2. Host melting keyset's event contains "bucketed_from" tag            │
│    3. Verifier checks: orphan.issued ⊆ host.pool_share allocation         │
└───────────────────────────────────────────────────────────────────────────┘
```

## Data Model

### Per-Keyset SMT (unchanged from base PoL spec)

Each tranche's keyset produces its own Sparse Merkle Sum Tree:

```rust
pub struct SmtBlob {
    pub version: u8,
    pub keyset_id: String,
    pub tranche_index: usize,
    pub leaves: Vec<SmtLeaf>,
    pub spent: Vec<SpentProof>,
}
```

The `tranche_index` field is new — it lets verifiers confirm the blob belongs to the correct tranche without fetching the envelope event.

### Per-Keyset Nostr Event (kind:38174)

Same as base spec, with additional tranche metadata:

```
Event kind: 38174 (parameterized replaceable)
Tags:
  ["d", "<keyset_id>"]
  ["mint", "<mint_url>"]
  ["t", "ehash-pol"]
  ["tranche", "<tranche_index>"]
  ["tranche_weight", "<weight>"]
  ["rotation", "<rotation_event_id>"]     ← links to envelope
  ["expiry", "<unix_timestamp>"]
  ["root", "<smt_root_hash_hex>"]
  ["total_issued", "<ehash_amount>"]
  ["total_spent", "<ehash_amount>"]
  ["blossom", "<content_hash_hex>"]

Content (JSON):
{
  "version": 2,
  "keyset_keys": {"1": "02...", "2": "02...", ...},
  "lifecycle": {
    "total_issued_ehash": 250000,
    "redeemed_ehash": 240000,
    "unredeemed_ehash": 10000,
    "unredeemed_sats": 7500,
    "ehash_to_sat_ratio": 0.75,
    "entered_at_height": 850000,
    "expired_at": 1718400000,
    "trigger_type": "block_found",
    "tranche_index": 2
  },
  "tranche_config": {
    "floor": 0.25,
    "ceiling": 0.50,
    "base_reward": 10000,
    "weight": 4
  }
}
```

### Rotation Envelope Event (kind:38175) — NEW

Groups all per-tranche keyset events from a single rotation into one verifiable bundle.

```
Event kind: 38175 (parameterized replaceable)
Tags:
  ["d", "<rotation_id>"]                     ← deterministic: SHA256(trigger_proof)
  ["mint", "<mint_url>"]
  ["t", "ehash-pol-rotation"]
  ["trigger_type", "block_found"]
  ["trigger_proof", "<block_hash_hex>"]      ← or payment_hash for LN
  ["trigger_height", "<block_height>"]
  ["keyset", "<keyset_id_0>", "0"]           ← per-tranche keyset reference
  ["keyset", "<keyset_id_1>", "1"]
  ["keyset", "<keyset_id_2>", "2"]
  ["keyset", "<keyset_id_3>", "3"]
  ["share_log_root", "<merkle_root_hex>"]    ← commitment to all shares received
  ["total_pool_sats", "<amount>"]
  ["mint_fee_sats", "<amount>"]
  ["available_sats", "<amount>"]

Content (JSON):
{
  "version": 1,
  "weighted_allocation": {
    "weighted_total": 4000000,
    "tranches": [
      {
        "index": 0,
        "keyset_id": "01abc...",
        "weight": 1,
        "issued_ehash": 1000000,
        "weighted_contribution": 1000000,
        "pool_share_fraction": 0.25,
        "allocated_sats": 245000,
        "ratio": 0.245
      },
      {
        "index": 1,
        "keyset_id": "01def...",
        "weight": 2,
        "issued_ehash": 500000,
        "weighted_contribution": 1000000,
        "pool_share_fraction": 0.25,
        "allocated_sats": 245000,
        "ratio": 0.49
      },
      ...
    ]
  },
  "share_log": {
    "total_shares": 15000,
    "per_tranche_counts": [8000, 4000, 2000, 1000],
    "merkle_root": "deadbeef...",
    "share_hash_algorithm": "SHA256(nonce || share_header || difficulty_target)"
  },
  "bucketed_orphans": []
}
```

### Share-Log Commitment (Proof of Reserves bridge)

The `share_log_root` in the rotation envelope commits to all SV2 shares received during the keyset's active period. Each leaf in this Merkle tree is:

```rust
pub struct ShareLogLeaf {
    /// SHA256(job_id || extranonce || nonce || target) — the SV2 share identity
    pub share_hash: [u8; 32],
    /// Per-job target snapshot (from SetTarget → job_id_to_target map)
    pub target: [u8; 32],
    /// The difficulty ratio (verifiable: share meets claimed target)
    pub difficulty_ratio: f64,
    /// Which tranche this share was classified into
    pub tranche_index: usize,
    /// The ehash amount issued for this share
    pub ehash_issued: u64,
    /// Timestamp from SV2 work issuance (anti-backdating)
    pub work_issued_at: u64,
}
```

**Why share hashes enable ratio proofs:**

1. Each share's difficulty is independently verifiable (it's a PoW hash meeting a target)
2. The target is snapshotted per `job_id` at job creation (gimbalock's `job_id_to_target` map
   in stratum-mining/stratum PR #2188) — difficulty tightening does NOT invalidate in-flight shares
3. The difficulty determines tranche membership (via `TrancheConfig::lookup()`)
4. The tranche membership determines the weight applied in `calculate_weighted_ratios()`
5. By publishing the share log with difficulty proofs, any miner can:
   - Verify their shares are in the log
   - Verify the per-tranche `issued_ehash` totals match the sum of shares classified to each tranche
   - Recompute the weighted formula and confirm their tranche's allocation

Share volume is controlled by vardiff (gimbalock's 3-stage adaptive algorithm: EWMA estimator
→ Poisson CI / asymmetric CUSUM boundary → partial retarget). At ~6-30 shares/min per
connection, log volume is bounded regardless of hashrate. Operators tune share rate via
vardiff settings, not post-hoc sampling.

### Orphan Keyset PoL

Orphaned keysets (block reorgs) get dual publication:

**1. Orphan's own SMT (kind:38174):**

```
Tags:
  ["d", "<orphan_keyset_id>"]
  ["t", "ehash-pol"]
  ["t", "ehash-pol-orphan"]                  ← marks as orphan
  ["tranche", "<tranche_index>"]
  ["bucketed_into", "<host_keyset_id>"]      ← the melting keyset that absorbed it
  ["original_block", "<orphaned_block_hash>"]
  ...standard SMT tags...
```

This proves what was issued under the orphaned keyset. Miners who received tokens from this keyset verify against this tree.

**2. Host melting keyset's cross-reference:**

The host keyset's event (the one that absorbed the orphan's pool) includes:

```
Tags:
  ...standard tags...
  ["bucketed_from", "<orphan_keyset_id_0>", "<orphan_issued_ehash>"]
  ["bucketed_from", "<orphan_keyset_id_1>", "<orphan_issued_ehash>"]
```

And the rotation envelope's `bucketed_orphans` array:

```json
{
  "bucketed_orphans": [
    {
      "orphan_keyset_id": "01xyz...",
      "tranche_index": 2,
      "issued_ehash": 5000,
      "original_block_hash": "abc123..."
    }
  ]
}
```

**Verification for orphan token holders:**
1. Fetch the orphan's kind:38174 event → download its SMT blob from blossom
2. Verify their token is in the orphan's tree (same as normal verification)
3. The `bucketed_into` tag tells them which host keyset's pool their redemption draws from
4. Fetch the host's rotation envelope → verify the orphan's `issued_ehash` is included in the weighted allocation

## API Design

### Mint-Side HTTP

```
GET /v1/audit/keysets
```

Lists all expired keysets grouped by rotation event:

```json
{
  "rotations": [
    {
      "rotation_id": "sha256...",
      "trigger_type": "block_found",
      "trigger_height": 850100,
      "expired_at": 1718400000,
      "keysets": [
        {
          "keyset_id": "01abc...",
          "tranche_index": 0,
          "tranche_label": "Iron",
          "total_issued": 1000000,
          "total_spent": 950000,
          "unredeemed": 50000,
          "smt_root": "deadbeef...",
          "blossom_hash": "cafebabe...",
          "nostr_event_id": "abc123..."
        },
        ...
      ],
      "rotation_event_id": "def456...",
      "share_log_root": "feedface...",
      "total_pool_sats": 1000000,
      "bucketed_orphans": []
    }
  ]
}
```

```
GET /v1/audit/rotation/{rotation_id}
```

Returns the rotation envelope data (same content as the Nostr event) for clients that prefer HTTP over Nostr.

### CLI Commands

```bash
# Verify all my tokens across all tranches
ehash-cli pol verify

# Verify a specific tranche keyset
ehash-cli pol verify --keyset-id 01abc...

# Verify all keysets from a rotation event
ehash-cli pol verify --rotation <rotation_id>

# Verify weighted-ratio correctness for a rotation
ehash-cli pol verify-ratios --rotation <rotation_id>

# Verify my shares are in the share log
ehash-cli pol verify-shares --rotation <rotation_id>

# List all published rotation audits
ehash-cli pol list

# Show tranche breakdown for a rotation
ehash-cli pol inspect --rotation <rotation_id>

# Publish my proofs for cooperative fallback (per tranche)
ehash-cli pol publish --keyset-id 01abc...
```

## Implementation Details

### Phase 1: Multi-Tranche PoL Publisher (~350 LOC)

Extends the base `PolPublisher` to handle N keysets per rotation:

```rust
// audit/rotation.rs
pub struct RotationAudit {
    pub rotation_id: [u8; 32],
    pub trigger: PayoutTrigger,
    pub tranche_audits: Vec<TrancheAudit>,
    pub share_log_root: [u8; 32],
    pub total_pool_sats: u64,
    pub mint_fee_sats: u64,
    pub available_sats: u64,
    pub bucketed_orphans: Vec<BucketedOrphan>,
}

pub struct TrancheAudit {
    pub keyset_id: String,
    pub tranche_index: usize,
    pub weight: u64,
    pub issued_ehash: u64,
    pub smt_root: SmtRoot,
    pub blossom_hash: [u8; 32],
    pub nostr_event_id: String,
}

pub struct BucketedOrphan {
    pub orphan_keyset_id: String,
    pub tranche_index: usize,
    pub issued_ehash: u64,
    pub original_block_hash: [u8; 32],
}

impl PolPublisher {
    /// Publish PoL for an entire rotation (all tranches that expired together).
    pub async fn publish_rotation(
        &self,
        expired_keysets: &[KeysetLifecycle],
        keyset_store: &KeysetStore,
        mint: &Arc<Mint>,
        share_log: &ShareLog,
        tranche_config: &[TrancheConfig],
    ) -> Result<RotationAudit> {
        let trigger = extract_trigger(&expired_keysets[0])?;
        let rotation_id = compute_rotation_id(&trigger);

        // 1. Build SMT + publish per-keyset (parallel across tranches)
        let mut tranche_audits = Vec::new();
        for lc in expired_keysets {
            let audit = self.publish_single_keyset(lc, mint, keyset_store).await?;
            tranche_audits.push(audit);
        }

        // 2. Build share log Merkle tree
        let share_log_root = share_log
            .compute_merkle_root_for_rotation(&rotation_id)
            .await?;

        // 3. Compute weighted allocation (mirrors calculate_weighted_ratios)
        let issuances: Vec<(usize, u64)> = tranche_audits
            .iter()
            .map(|a| (a.tranche_index, a.issued_ehash))
            .collect();
        let weights: Vec<u64> = tranche_config.iter().map(|t| t.weight).collect();
        // Store allocation data in envelope for verifiability

        // 4. Collect orphan info
        let bucketed_orphans = collect_bucketed_orphans(expired_keysets, keyset_store).await?;

        // 5. Publish rotation envelope (kind:38175)
        let envelope = self.publish_rotation_envelope(
            &rotation_id, &trigger, &tranche_audits,
            &share_log_root, &bucketed_orphans,
            total_pool_sats, mint_fee_sats,
        ).await?;

        Ok(RotationAudit { rotation_id, trigger, tranche_audits,
                           share_log_root, total_pool_sats, mint_fee_sats,
                           available_sats, bucketed_orphans })
    }
}
```

### Phase 2: Share Log Storage + Merkle Tree (~200 LOC)

```rust
// share_log/mod.rs
pub struct ShareLog {
    conn: Mutex<Connection>,
}

/// Schema: ehash_share_log
/// Stores share hashes during active keyset period for later commitment.
///
/// CREATE TABLE ehash_share_log (
///     id INTEGER PRIMARY KEY AUTOINCREMENT,
///     rotation_id BLOB,          -- NULL while keyset active, set on rotation
///     share_hash BLOB NOT NULL,  -- SHA256(nonce || header || target)
///     difficulty_ratio REAL NOT NULL,
///     tranche_index INTEGER NOT NULL,
///     ehash_issued INTEGER NOT NULL,
///     work_issued_at INTEGER NOT NULL,
///     keyset_id TEXT NOT NULL REFERENCES ehash_keysets(keyset_id)
/// );

impl ShareLog {
    /// Record a share during active period.
    pub async fn record_share(
        &self,
        share_hash: [u8; 32],
        difficulty_ratio: f64,
        tranche_index: usize,
        ehash_issued: u64,
        work_issued_at: u64,
        keyset_id: &str,
    ) -> Result<()>;

    /// Compute Merkle root for all shares in a rotation.
    /// Called when rotation expires and PoL is published.
    pub async fn compute_merkle_root_for_rotation(
        &self,
        rotation_id: &[u8; 32],
    ) -> Result<[u8; 32]>;

    /// Get per-tranche share counts for envelope metadata.
    pub async fn per_tranche_counts(
        &self,
        rotation_id: &[u8; 32],
    ) -> Result<Vec<(usize, u64)>>;

    /// Export share log leaves for a specific tranche (for miner verification).
    pub async fn export_tranche_shares(
        &self,
        rotation_id: &[u8; 32],
        tranche_index: usize,
    ) -> Result<Vec<ShareLogLeaf>>;
}
```

### Phase 3: CLI Verification Extensions (~250 LOC)

```rust
// ehash-cli/src/pol/rotation.rs

pub async fn verify_rotation(
    wallet: &Wallet,
    rotation_id: &str,
    relays: &[String],
) -> Result<RotationVerificationReport> {
    // 1. Fetch rotation envelope (kind:38175)
    let envelope = fetch_rotation_event(relays, rotation_id).await?;

    // 2. For each tranche keyset referenced in envelope:
    let mut tranche_reports = Vec::new();
    for keyset_ref in &envelope.keysets {
        // Only verify tranches where we hold tokens
        let my_proofs = wallet.get_proofs_for_keyset(&keyset_ref.keyset_id).await?;
        if my_proofs.is_empty() { continue; }

        // Standard per-keyset verification (from base spec)
        let report = verify_keyset(wallet, &keyset_ref.keyset_id, relays).await?;
        tranche_reports.push(report);
    }

    // 3. Verify weighted-ratio correctness
    let ratio_valid = verify_weighted_allocation(&envelope)?;

    // 4. Verify share-log if we have our share data
    let shares_valid = if let Some(share_data) = wallet.get_my_shares(rotation_id).await? {
        verify_share_inclusion(&envelope, &share_data).await?
    } else {
        None // Can't verify without local share records
    };

    Ok(RotationVerificationReport {
        rotation_id: rotation_id.to_string(),
        tranche_reports,
        ratio_valid,
        shares_valid,
        envelope_consistent: verify_envelope_consistency(&envelope, &tranche_reports)?,
    })
}

/// Recompute the weighted formula from envelope data and verify it matches
/// the per-keyset allocated amounts.
fn verify_weighted_allocation(envelope: &RotationEnvelope) -> Result<bool> {
    let total_available = envelope.available_sats;
    let weighted_total: u128 = envelope.tranches.iter()
        .map(|t| t.weight as u128 * t.issued_ehash as u128)
        .sum();

    for tranche in &envelope.tranches {
        let expected_allocation = (tranche.weight as u128 * tranche.issued_ehash as u128
            * total_available as u128 / weighted_total) as u64;

        // Allow ±1 sat rounding tolerance
        if tranche.allocated_sats.abs_diff(expected_allocation) > 1 {
            return Ok(false);
        }
    }
    Ok(true)
}
```

### Phase 4: Orphan PoL Publication (~150 LOC)

```rust
// audit/orphan.rs

impl PolPublisher {
    /// Publish PoL for an orphaned keyset that was bucketed into a host.
    pub async fn publish_orphan_keyset(
        &self,
        orphan_lc: &KeysetLifecycle,
        host_keyset_id: &str,
        mint: &Arc<Mint>,
    ) -> Result<TrancheAudit> {
        // 1. Build SMT from orphan's issued blind sigs
        let sigs = mint.localstore()
            .get_blind_signatures_for_keyset(&orphan_lc.keyset_id.parse()?)
            .await?;

        let mut builder = SmtBuilder::new();
        for sig in &sigs {
            builder.insert(&sig.blinded_message, &sig.blind_signature,
                          sig.amount.into(), sig.dleq.clone());
        }
        let (root, leaves) = builder.build();

        // 2. Upload orphan's blob to blossom
        let blob = SmtBlob {
            version: 1,
            keyset_id: orphan_lc.keyset_id.clone(),
            tranche_index: orphan_lc.tranche_index,
            leaves,
            spent: vec![], // Orphan's redemptions are in the host's pool
        };
        let blossom_hash = self.upload_blossom(&serde_cbor::to_vec(&blob)?).await?;

        // 3. Publish Nostr event with orphan-specific tags
        let event = self.publish_orphan_event(
            &orphan_lc.keyset_id, &root, &blossom_hash,
            host_keyset_id, orphan_lc.tranche_index,
        ).await?;

        Ok(TrancheAudit {
            keyset_id: orphan_lc.keyset_id.clone(),
            tranche_index: orphan_lc.tranche_index,
            weight: 0, // Orphans don't carry weight — they're bucketed
            issued_ehash: orphan_lc.total_issued_ehash,
            smt_root: root,
            blossom_hash,
            nostr_event_id: event.id.to_string(),
        })
    }
}
```

### Phase 5: Share-Log Blossom Upload (Optional Transparency) (~100 LOC)

For full transparency, the share log itself can be uploaded to blossom alongside the SMT blobs:

```rust
pub struct ShareLogBlob {
    pub version: u8,
    pub rotation_id: [u8; 32],
    pub leaves: Vec<ShareLogLeaf>,
    pub merkle_root: [u8; 32],
}
```

This allows any third party to independently:
1. Verify each share meets its claimed difficulty target (PoW check)
2. Verify tranche classification (difficulty_ratio → tranche lookup)
3. Verify per-tranche ehash totals match sum of individual issuances
4. Verify the merkle_root matches what's in the Nostr envelope

Size estimate: ~80 bytes per share × 15,000 shares = ~1.2MB per rotation.

## Verification Matrix

| What | Who verifies | How | Detects |
|------|-------------|-----|---------|
| Token inclusion | Token holder | Find B_ leaf in per-keyset SMT | Omitted issuance |
| DLEQ correctness | Any party | Verify DLEQ proof on each leaf | Fabricated signatures |
| Root sum | Any party | SMT root.sum == claimed total_issued | Inflated totals |
| Weighted ratio | Any party | Recompute from envelope weights/totals | Unfair allocation |
| Share validity | Any party | Verify PoW of share hashes in log | Fabricated shares |
| Tranche classification | Any party | `TrancheConfig::lookup(difficulty_ratio)` | Misclassified shares |
| Orphan accounting | Orphan holder | Check orphan tree + host bucketed_from | Missing orphan issuance |
| Trigger authenticity | Any full node | Verify block_hash exists at claimed height | Fake triggers |
| Cooperative coverage | All miners together | Sum of all verified tokens == total issued | Hidden phantom issuance |

## Testing Strategy

### Unit Tests

- SMT per tranche: same leaves, different tranche_index → different blob, same root
- Rotation ID determinism: same trigger → same rotation_id
- Weighted allocation recomputation: envelope data → matches `calculate_weighted_ratios()`
- Share log Merkle tree: sorted leaves → deterministic root
- Orphan cross-reference: orphan event `bucketed_into` matches host `bucketed_from`

### Integration Tests

```rust
#[tokio::test]
async fn test_multi_tranche_pol_rotation() {
    // 1. Start mint with 4 tranches configured
    // 2. Issue tokens across all tranches (varying difficulty shares)
    // 3. Trigger rotation (block found)
    // 4. Expire all 4 keysets
    // 5. Verify: 4 kind:38174 events + 1 kind:38175 envelope published (Nostr)
    // 6. Verify: each per-keyset root.sum matches keyset's total_issued
    // 7. Verify: envelope weighted allocation matches calculate_weighted_ratios()
    // 8. CLI verify-ratios succeeds
}

#[tokio::test]
async fn test_orphan_bucketing_audit_trail() {
    // 1. Issue tokens under keyset K (tranche 2)
    // 2. Trigger rotation with block B
    // 3. Block B gets orphaned → K transitions to Orphaned
    // 4. Next block C confirms → new rotation, K bucketed into new host keyset
    // 5. Host expires → PoL publishes both:
    //    - Orphan K's own SMT (issued tokens)
    //    - Host's event with bucketed_from tag
    // 6. Token holder from K verifies against K's orphan tree
    // 7. Verifier confirms K's issued_ehash is accounted in host's pool
}

#[tokio::test]
async fn test_share_log_commitment_verification() {
    // 1. Submit 100 shares across 4 tranches
    // 2. Record share hashes in share_log
    // 3. Rotate and expire
    // 4. Publish rotation with share_log_root
    // 5. Download share log blob from blossom
    // 6. Verify each share's PoW independently
    // 7. Verify tranche classification matches difficulty
    // 8. Verify per-tranche issued_ehash == sum(ehash_issued per share in tranche)
}

#[tokio::test]
async fn test_weighted_ratio_tamper_detection() {
    // 1. Publish a rotation with correct envelope
    // 2. Tamper: modify one tranche's allocated_sats in envelope
    // 3. CLI verify-ratios detects the mismatch
}
```

### E2E Tests

```rust
#[tokio::test]
async fn test_full_multi_tranche_audit_cycle() {
    // 1. Start mint + blossom + Nostr relay
    // 2. 4 miners submitting at different difficulties (one per tranche)
    // 3. Block found → rotation → all enter Melting
    // 4. Miners partially redeem
    // 5. Expiry → PoL published (4 SMTs + 1 envelope + 1 share log)
    // 6. Each miner runs `ehash-cli pol verify`
    //    → finds their tokens in their tranche's tree
    //    → verifies weighted ratio is fair
    //    → verifies their shares are in the log
    // 7. All 4 cooperate → 100% of issuance accounted for
}
```

## Dependencies

### ehash-mint (additions to base PoL):
```toml
# No new dependencies — base PoL already pulls in nostr-sdk, serde_cbor, reqwest
```

### ehash-cli (additions):
```toml
# No new dependencies — same as base PoL CLI
```

### Share log requires storing share headers during active period:
```toml
# Already using rusqlite — new table only
```

## Configuration

### Mint-side additions to `[pol]`:

```toml
[pol]
enabled = true
auto_publish = true
publish_share_log = true        # Upload share log blob to blossom (transparency)
relays = ["wss://relay.damus.io", "wss://nos.lol"]
blossom_url = "https://blossom.example.com"
share_log_retention_rotations = 0  # 0 = purge after blossom upload; N = keep N rotations locally
```

### CLI-side additions:

```toml
[pol]
verify_ratios = true            # Check weighted allocation on every verify
verify_shares = true            # Check share log inclusion (requires share data)
```

## Deployment / Migration

No breaking changes to existing PoL (Phase 1 base spec remains valid for single-tranche deployments):

1. **New table**: `ehash_share_log` added on first startup
2. **New Nostr event kinds**: 38174 (per-keyset PoL), 38175 (rotation envelope), 38176 (pre-commitment), 38177 (miner proof)
3. **Extended tags**: tranche/rotation tags on per-keyset events
4. **Blossom**: additional blob per rotation (share log) — optional via config
5. **Share recording**: each SV2 share (identified by `job_id + extranonce + nonce`) logged during active period; volume controlled by vardiff settings

Rollback: set `pol.publish_share_log = false` to disable share log transparency. Per-keyset SMTs still publish normally.

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Share log bloat | 15K shares × 80B = 1.2MB/rotation | Prune after `share_log_retention_rotations`; blossom is cheap |
| Fabricated share hashes | Mint could manufacture fake PoW | Each share is independently verifiable — fabrication requires actual hash computation (expensive) |
| Tranche misclassification | Mint assigns shares to wrong tranche | Share log includes difficulty_ratio; anyone can recompute tranche lookup |
| Weighted ratio cheating | Mint allocates more to a favored tranche | Envelope publishes all inputs to formula; any party can recompute |
| Orphan manipulation | Mint creates fake orphans to dilute payouts | Orphan block hashes verifiable against Bitcoin chain; only real reorgs produce valid hashes |
| Envelope/keyset mismatch | Rotation envelope claims different totals than per-keyset trees | CLI cross-checks: envelope.tranches[i].issued_ehash == keyset_i.smt_root.sum |
| Non-cooperation across tranches | Low-volume tranche miners don't verify | 1-of-N detection applies per tranche; automated CLI verification minimizes effort |

## Design Decisions (Resolved)

### D1: Share Log Granularity — Vardiff controls it

Share log stores **every share as-is**. Variable difficulty (vardiff) is the operator's
knob for controlling log volume. gimbalock's PR #2188 (stratum-mining/stratum) implements
a 3-stage adaptive vardiff algorithm (EWMA estimator → adaptive boundary → partial retarget)
that produces ~6-30 shares/minute per connection regardless of hashrate. Higher-hashrate
miners get higher targets (fewer, denser shares). No application-level sampling needed —
vardiff IS the sampling.

Operators wanting fewer log entries tighten vardiff targets. This is cleaner than post-hoc
sampling because every published share is independently verifiable PoW at its claimed
difficulty.

### D2: Rotation Envelope — Published always, optional to fetch

The rotation envelope (kind:38175) is always published (transparency is free — ~2KB).
CLI fetches it by default (`verify_ratios = true`). But per-keyset verification is valid
without it — a miner who only wants "are my tokens accounted for?" can skip the envelope.

Two verification tiers:
- **Basic**: per-keyset SMT only → "did the mint issue my tokens?"
- **Full**: + envelope → "was the allocation fair across tranches?"

The attack the envelope closes: the mint shortchanging one tranche's pool allocation.
However, miners already observe their `ehash_to_sat_ratio` during the melting window in
real-time, so this attack is also detectable live. The envelope provides retrospective
proof for third-party auditors and token buyers who weren't present during melting.

### D3: Share Nonce — Use SV2 extranonce directly

Use `job_id + extranonce + nonce` as the share's unique identity. These are already what
makes each share distinct in SV2. Per gimbalock's implementation, `SetTarget` snapshots the
target per `job_id` at job creation (stored in `job_id_to_target` map), so the difficulty
claimed in the share log is verifiable against the job's target at the time.

Vardiff settings across connections will naturally produce different difficulty distributions.
No separate audit nonce needed.

### D4: Retention — Configurable, 0 = purge after publish

```toml
[pol]
share_log_retention_rotations = 0  # 0 = purge local rows immediately after blossom upload
```

- `0`: Delete local `ehash_share_log` rows for a rotation immediately after successful
  blossom upload. Minimizes SQLite size on resource-constrained hosts.
- `N > 0`: Keep N most recent rotations locally for fast re-serving or debugging.

Blossom provides permanent availability; local storage is a cache.

### D5: Nostr Kind Numbers — 38174-38177 (Cashu-adjacent)

Cashu already uses 38172 (Mint Announcement) and 38173 (Fedimint Announcement).
ehash PoL events slot into 38174-38177, immediately adjacent:

| Kind | Purpose | d-tag key |
|------|---------|-----------|
| **38174** | Per-keyset PoL audit | `<keyset_id>` |
| **38175** | Rotation envelope | `<rotation_id>` |
| **38176** | Pre-commitment | `<keyset_id>:<height>` |
| **38177** | Miner cooperative proof | `<pubkey>:<keyset_id>` |

All parameterized replaceable (30000-39999 range). A relay discovering a mint via
kind:38172 can query 38174+ for its full audit trail. The range 38174-38382 is entirely
unclaimed in the NIP registry.

A NIP or Cashu NUT should eventually formalize these; until then the range is safe
for experimental use.

## Remaining Open Questions

1. **Pre-commitment cadence**: Publish kind:38176 every N blocks, every difficulty adjustment, or on a fixed schedule?
2. **Bounty mechanism**: Should the forfeiture pool fund a bounty for the first fraud prover, and if so, what fraction?
3. **Share log blob compression**: CBOR is compact but zstd could reduce 1.2MB → ~300KB. Worth the decompression step for verifiers?

## Sources Consulted

- [ehash PoL Implementation Spec (2026-06-15)](spec-ehash-pol-implementation-2026-06-15.md) — base PoL architecture (SMT, blossom, Nostr, CLI)
- [ehash PoL Thesis](../wiki/theses/ehash-pol-post-expiry-audit.md) — game theory, feasibility analysis
- [Proof of Liabilities (hub wiki)](~/.wiki/topics/ehash/wiki/concepts/proof-of-liabilities.md) — accounting identity
- [Keyset Lifecycle (hub wiki)](~/.wiki/topics/ehash/wiki/concepts/keyset-lifecycle.md) — epoch rotation mechanics
- [Cooperative Verification (hub wiki)](~/.wiki/topics/ehash/wiki/concepts/cooperative-verification.md) — 1-of-N detection property
- [Share Tokenization Landscape](../wiki/concepts/share-tokenization-landscape.md) — tranche denomination model
- [Mining Pool Payout Mathematics](../wiki/concepts/mining-pool-payout-scheme-mathematics.md) — scoring formulas
- Source: `crates/ehash-mint/src/keyset/config.rs` — `calculate_weighted_ratios()` implementation
- Source: `crates/ehash-mint/src/keyset/state.rs` — multi-tranche lifecycle, bucketed orphans
- Source: `crates/ehash-mint/src/http/tranche_config.rs` — tranche tier labels and display config
- Source: `crates/ehash-mint/src/mint/amount.rs` — share difficulty → tranche classification
