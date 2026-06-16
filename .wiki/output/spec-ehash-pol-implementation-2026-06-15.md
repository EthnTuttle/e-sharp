---
title: "Spec: ehash Proof of Liabilities Implementation"
type: spec
format: spec
sources:
  - wiki/theses/ehash-pol-post-expiry-audit.md
  - wiki/concepts/cashu-nut-compliance-checklist.md
  - wiki/concepts/mint-liquidity-threshold-tuning.md
  - ~/.wiki/topics/ehash/wiki/concepts/proof-of-liabilities.md
  - ~/.wiki/topics/ehash/wiki/concepts/keyset-lifecycle.md
  - ~/.wiki/topics/ehash/wiki/concepts/cooperative-verification.md
generated: 2026-06-15
revised: 2026-06-15
---

# Spec: ehash Proof of Liabilities Implementation

> Generated from the local `.wiki/` knowledge base (40 articles consulted) + hub `ehash` topic wiki (7 articles, 11 raw sources on PoL). Revised with SMT + blossom architecture.

## Executive Summary

This spec defines the Proof of Liabilities (PoL) system for ehash. The mint publishes a lightweight Nostr event containing the expired keyset's public keys, claimed totals, and a Sparse Merkle Tree root. The full SMT is uploaded to blossom (static, content-addressed). Miners download from blossom, verify their tokens are in the tree, and can optionally publish their own proofs for others to verify. If all miners verify, 100% of issuance is accounted for.

## Design Principles

1. **Mint publishes minimal data to Nostr** — just the keyset + SMT root + claimed totals (~1KB event)
2. **Full tree goes to blossom** — static content-addressed blob, mirrors can replicate, zero ongoing server cost
3. **Miners verify themselves** — each miner downloads from blossom, finds their leaf, verifies against root
4. **Cooperative fallback** — if blossom is unavailable, miners can pool their proofs and reconstruct the tree to verify the root

## System Architecture

```
┌──────────────────────────────────────────────────────────────┐
│                        ehash-mint                             │
│                                                              │
│  KeysetLifecycleManager                                      │
│       │                                                      │
│       ▼ (on transition_to_expired)                           │
│  PolPublisher                                                │
│       │                                                      │
│       ├── queries CDK SignaturesDatabase (all C_ for keyset) │
│       ├── queries CDK ProofsDatabase (all spent x for keyset)│
│       ├── queries KeysetStore (lifecycle state)              │
│       │                                                      │
│       ▼                                                      │
│  SmtBuilder                                                  │
│       │                                                      │
│       ├── for each issued (B_, C_, amount, dleq):            │
│       │   leaf_index = SHA256(B_hex) → 256-bit position      │
│       │   leaf_value = (B_, C_, amount, dleq)                │
│       │                                                      │
│       ├── build Sparse Merkle Sum Tree                       │
│       │   each node: (hash, sum_amount)                      │
│       │   root commits to total issued amount                │
│       │                                                      │
│       ├── serialize full tree → CBOR blob                    │
│       ├── upload blob to blossom → content hash              │
│       │                                                      │
│       ▼                                                      │
│  Nostr Event (kind:38383)                                    │
│       content: { keyset_keys, root, blossom_hash,            │
│                  total_issued, total_spent, lifecycle }       │
│       ~1KB                                                   │
└──────────────────────────────────────────────────────────────┘

┌──────────────────────────────────────────────────────────────┐
│                        ehash-cli                              │
│                                                              │
│  `ehash-cli pol verify [--keyset-id <id>]`                   │
│       │                                                      │
│       ├── fetch kind:38383 event from Nostr relay(s)         │
│       │   → keyset_keys, smt_root, blossom_hash, totals     │
│       │                                                      │
│       ├── download SMT blob from blossom (by content hash)   │
│       │   → verify SHA256(blob) == blossom_hash              │
│       │   → verify computed_root == smt_root from event      │
│       │                                                      │
│       ├── for each wallet token in this keyset:              │
│       │   └── reconstruct B_ = Y + r*G                      │
│       │   └── leaf_index = SHA256(B_hex)                     │
│       │   └── extract leaf + sibling path from SMT           │
│       │   └── verify inclusion proof against root            │
│       │   └── verify DLEQ on the leaf's (B_, C_)            │
│       │                                                      │
│       ├── verify: root.sum_amount == claimed total_issued    │
│       │                                                      │
│       ▼                                                      │
│  VerificationReport { passed, my_tokens_found, totals }      │
│                                                              │
│  (optional) publish own proofs to blossom for cooperative    │
│  reconstruction if primary blob becomes unavailable          │
└──────────────────────────────────────────────────────────────┘

┌──────────────────────────────────────────────────────────────┐
│               Cooperative Fallback (option 3)                 │
│                                                              │
│  If blossom blob is unavailable:                             │
│       │                                                      │
│       ├── miners publish their own (B_, C_, amount, dleq)    │
│       │   as individual blossom blobs tagged with keyset_id  │
│       │                                                      │
│       ├── any verifier collects all published proofs         │
│       ├── rebuilds SMT from collected leaves                 │
│       ├── computes root                                      │
│       ├── compares against Nostr-published smt_root          │
│       │                                                      │
│       └── if root matches: tree is complete                  │
│           if root doesn't match: some leaves are missing     │
│           (either miners haven't published, or mint cheated) │
└──────────────────────────────────────────────────────────────┘
```

## Data Model

### Sparse Merkle Sum Tree (SMT)

```
Depth: 256 bits (fixed)
Leaf index: SHA256(B_hex) interpreted as big-endian u256
Leaf value: hash(B_ || C_ || amount || dleq.e || dleq.s)
Node: (hash, sum_amount)
  - hash = SHA256(left.hash || left.sum || right.hash || right.sum)
  - sum_amount = left.sum + right.sum
Root: (root_hash, total_issued_amount)

Empty subtree at depth d has a well-known default hash:
  default[256] = SHA256(b"ehash-smt-empty-leaf")
  default[d]   = SHA256(default[d+1] || 0u64 || default[d+1] || 0u64)
```

Deterministic ordering: each leaf's position is derived solely from its `B_` value. No coordination between miners needed — knowing your own `B_` tells you exactly where your leaf lives.

### Nostr Event (Mint Publication)

```
Event kind: 38383 (parameterized replaceable)
  "d" tag = keyset_id

Tags:
  ["d", "<keyset_id>"]
  ["mint", "<mint_url>"]
  ["t", "ehash-pol"]
  ["expiry", "<unix_timestamp>"]
  ["root", "<smt_root_hash_hex>"]
  ["total_issued", "<amount>"]
  ["total_spent", "<amount>"]
  ["blossom", "<content_hash_hex>"]

Content (JSON):
{
  "version": 1,
  "keyset_keys": {"1": "02...", "2": "02...", "4": "02...", ...},
  "lifecycle": {
    "total_issued_ehash": 1000000,
    "redeemed_ehash": 950000,
    "unredeemed_ehash": 50000,
    "unredeemed_sats": 49000,
    "ehash_to_sat_ratio": 0.98,
    "entered_at_height": 850000,
    "expired_at": 1718400000,
    "trigger_type": "block_found",
    "tranche_index": 0
  }
}
```

Event size: ~1KB. All heavy data lives in blossom.

### Blossom Blob (Full SMT)

Content-addressed by SHA256. Contains:

```rust
#[derive(Serialize, Deserialize)]
pub struct SmtBlob {
    /// Schema version
    pub version: u8,

    /// The keyset ID this tree belongs to
    pub keyset_id: String,

    /// All non-empty leaves in the tree.
    /// Verifiers rebuild the SMT from these + default hashes.
    pub leaves: Vec<SmtLeaf>,

    /// All spent secrets (for computing outstanding)
    pub spent: Vec<SpentProof>,
}

#[derive(Serialize, Deserialize)]
pub struct SmtLeaf {
    /// Leaf index (SHA256 of B_hex, stored for convenience)
    pub index: [u8; 32],
    /// The blinded message (compressed point, 33 bytes)
    pub blinded_message: [u8; 33],
    /// The blind signature (compressed point, 33 bytes)
    pub blind_signature: [u8; 33],
    /// Token amount
    pub amount: u64,
    /// DLEQ proof
    pub dleq: DleqProof,
}

#[derive(Serialize, Deserialize)]
pub struct SpentProof {
    pub secret: String,
    pub amount: u64,
}

#[derive(Serialize, Deserialize)]
pub struct DleqProof {
    pub e: [u8; 32],
    pub s: [u8; 32],
}
```

Serialized as CBOR. Typical size: ~100 bytes per leaf × N leaves.
- 1,000 shares/keyset → ~100KB
- 10,000 shares/keyset → ~1MB

### Pre-Commitment Event (Phase 4, Future)

```
Event kind: 38384 (parameterized replaceable)
Tags:
  ["d", "<keyset_id>"]
  ["mint", "<mint_url>"]
  ["t", "ehash-pol-commitment"]
  ["height", "<block_height>"]
  ["issued_count", "<N>"]
  ["partial_root", "<smt_root_at_this_point>"]

Content: empty (all data in tags)
```

Published periodically while keyset is active. Creates a chain of commitments that the final SMT must be consistent with (any leaf present at commitment time must still be present in the final tree).

## API Design

### Mint-Side HTTP (Lightweight — No Tree Serving)

```
GET /v1/audit/keysets
```

Lists all expired keysets with their publication status. No heavy data served.

**Response**:
```json
{
  "keysets": [
    {
      "keyset_id": "01abc...",
      "expired_at": 1718400000,
      "total_issued": 1000000,
      "total_spent": 950000,
      "unredeemed": 50000,
      "smt_root": "deadbeef...",
      "blossom_hash": "cafebabe...",
      "nostr_event_id": "abc123..."
    }
  ]
}
```

No `/v1/audit/keyset/{id}` endpoint serving the full tree — that's blossom's job.

### CLI-Side Commands

```bash
# Verify all expired keysets the wallet has tokens from
ehash-cli pol verify

# Verify a specific keyset
ehash-cli pol verify --keyset-id 01abc...

# List published audit events (from Nostr)
ehash-cli pol list

# Inspect a keyset's audit data (downloads from blossom)
ehash-cli pol inspect --keyset-id 01abc...

# Publish my proofs for cooperative fallback
ehash-cli pol publish --keyset-id 01abc...
```

## Implementation Details

### Phase 1: SMT Builder + Blossom Upload (Mint, ~250 LOC)

**New module**: `crates/ehash-mint/src/audit/`

```rust
// audit/mod.rs
pub mod smt;
pub mod publisher;

// audit/smt.rs — Sparse Merkle Sum Tree construction
pub struct SmtBuilder {
    leaves: Vec<SmtLeaf>,
}

impl SmtBuilder {
    pub fn new() -> Self { Self { leaves: vec![] } }

    pub fn insert(&mut self, blinded_message: &[u8; 33], blind_signature: &[u8; 33],
                  amount: u64, dleq: DleqProof) {
        let index = sha256(hex::encode(blinded_message).as_bytes());
        self.leaves.push(SmtLeaf { index, blinded_message: *blinded_message,
                                    blind_signature: *blind_signature, amount, dleq });
    }

    /// Build tree and return (root_hash, total_sum)
    pub fn build(&self) -> (SmtRoot, Vec<SmtLeaf>) {
        // Sort leaves by index for deterministic iteration
        // Compute root via recursive hashing with default empty subtrees
        // Sum amounts up the tree
    }
}
```

```rust
// audit/publisher.rs — Blossom upload + Nostr event
pub struct PolPublisher {
    nostr_keys: Keys,
    relays: Vec<String>,
    blossom_url: String,
}

impl PolPublisher {
    pub async fn publish_expired_keyset(
        &self,
        keyset_id: &str,
        mint: &Arc<Mint>,
        keyset_store: &KeysetStore,
    ) -> Result<PublicationResult> {
        // 1. Query all issued blind sigs for keyset from CDK
        let sigs = mint.localstore()
            .get_blind_signatures_for_keyset(&keyset_id.parse()?)
            .await?;

        // 2. Query all spent proofs
        let spent = mint.localstore()
            .get_spent_proofs_for_keyset(&keyset_id.parse()?)
            .await?;

        // 3. Build SMT
        let mut builder = SmtBuilder::new();
        for sig in &sigs {
            builder.insert(&sig.blinded_message, &sig.blind_signature,
                          sig.amount.into(), sig.dleq.clone());
        }
        let (root, leaves) = builder.build();

        // 4. Serialize to CBOR blob
        let blob = SmtBlob { version: 1, keyset_id: keyset_id.to_string(),
                             leaves, spent };
        let cbor = serde_cbor::to_vec(&blob)?;

        // 5. Upload to blossom
        let blossom_hash = self.upload_blossom(&cbor).await?;

        // 6. Publish Nostr event with root + blossom hash
        let event = self.publish_nostr_event(keyset_id, &root, &blossom_hash,
                                             keyset_store).await?;

        Ok(PublicationResult { event_id: event.id, blossom_hash, root })
    }
}
```

**Integration**: Hook into `KeysetLifecycleManager::transition_to_expired()`.

### Phase 2: CLI Verification (~200 LOC)

**New module**: `crates/ehash-cli/src/pol.rs`

```rust
pub async fn verify_keyset(
    wallet: &Wallet,
    keyset_id: &str,
    relays: &[String],
) -> Result<VerificationReport> {
    // 1. Fetch Nostr event (kind:38383, d-tag = keyset_id)
    let event = fetch_pol_event(relays, keyset_id).await?;
    let keyset_keys = parse_keyset_keys(&event)?;
    let claimed_root = parse_root(&event)?;
    let blossom_hash = parse_blossom_hash(&event)?;

    // 2. Download SMT blob from blossom
    let blob_bytes = fetch_blossom(&blossom_hash).await?;

    // 3. Verify blob integrity
    assert_eq!(sha256(&blob_bytes), blossom_hash);
    let blob: SmtBlob = serde_cbor::from_slice(&blob_bytes)?;

    // 4. Rebuild SMT from leaves, verify root matches
    let mut builder = SmtBuilder::new();
    for leaf in &blob.leaves {
        builder.insert(&leaf.blinded_message, &leaf.blind_signature,
                      leaf.amount, leaf.dleq.clone());
    }
    let (computed_root, _) = builder.build();
    if computed_root.hash != claimed_root {
        return Err(Error::RootMismatch);
    }

    // 5. Verify total_issued from root.sum matches claim
    let claimed_total: u64 = parse_total_issued(&event)?;
    if computed_root.sum != claimed_total {
        return Err(Error::TotalMismatch);
    }

    // 6. Find my tokens in the tree
    let my_proofs = wallet.get_proofs_for_keyset(keyset_id).await?;
    let mut found = 0;
    let mut missing = vec![];

    for proof in &my_proofs {
        let y = hash_to_curve(&proof.secret)?;
        let b_blind = (y + proof.blinding_factor * G).serialize();
        let leaf_index = sha256(hex::encode(&b_blind).as_bytes());

        if let Some(leaf) = blob.leaves.iter().find(|l| l.index == leaf_index) {
            // Verify DLEQ on this leaf
            verify_dleq(&keyset_keys[&leaf.amount], &leaf.blinded_message,
                       &leaf.blind_signature, &leaf.dleq)?;
            found += 1;
        } else {
            missing.push(proof.clone());
        }
    }

    // 7. Accounting
    let sum_spent: u64 = blob.spent.iter().map(|s| s.amount).sum();

    Ok(VerificationReport {
        keyset_id: keyset_id.to_string(),
        passed: missing.is_empty(),
        my_tokens_total: my_proofs.len(),
        my_tokens_found: found,
        my_tokens_missing: missing.len(),
        total_issued: computed_root.sum,
        total_spent: sum_spent,
        outstanding: computed_root.sum - sum_spent,
        root_valid: true,
        dleq_valid: true,
        missing_proofs: missing,
    })
}
```

### Phase 3: Cooperative Fallback — Miner Proof Publication

```rust
// ehash-cli pol publish --keyset-id 01abc...
pub async fn publish_my_proofs(
    wallet: &Wallet,
    keyset_id: &str,
    blossom_url: &str,
) -> Result<String> {
    let my_proofs = wallet.get_proofs_for_keyset(keyset_id).await?;

    // Build partial leaf set from our proofs
    let mut my_leaves = vec![];
    for proof in &my_proofs {
        let y = hash_to_curve(&proof.secret)?;
        let b_blind = (y + proof.blinding_factor * G).serialize();
        let index = sha256(hex::encode(&b_blind).as_bytes());
        my_leaves.push(SmtLeaf {
            index,
            blinded_message: b_blind,
            blind_signature: proof.c.serialize(),
            amount: proof.amount.into(),
            dleq: proof.dleq.clone(),
        });
    }

    // Upload to blossom
    let cbor = serde_cbor::to_vec(&my_leaves)?;
    let hash = upload_blossom(blossom_url, &cbor).await?;

    // Publish Nostr event referencing our contribution
    // kind:38385, d-tag = keyset_id, with blossom hash of our proofs
    publish_contribution_event(keyset_id, &hash).await?;

    Ok(hash)
}
```

### Phase 4: Pre-Commitment (Future)

Periodically during active keyset, mint publishes partial SMT root to Nostr (kind:38384). This creates verifiable checkpoints — the final root must be an extension of earlier partial roots (earlier leaves cannot disappear).

### Phase 5: Bounty Mechanism (Future)

If a miner can prove their token exists (valid DLEQ) but is NOT in the published SMT, they submit the fraud proof (their leaf + DLEQ) to claim a bounty from the forfeiture pool.

## CDK Database Access

Relies on existing CDK database traits:

```rust
trait SignaturesDatabase {
    async fn get_blind_signatures_for_keyset(&self, keyset_id: &Id) -> Result<Vec<BlindSignature>>;
    async fn get_total_issued(&self, keyset_id: &Id) -> Result<Amount>;
}

trait ProofsDatabase {
    async fn get_proofs_by_keyset_id(&self, keyset_id: &Id) -> Result<Vec<ProofInfo>>;
    async fn get_total_redeemed(&self, keyset_id: &Id) -> Result<Amount>;
}
```

No new CDK database methods required.

## Wallet Storage

CDK wallets already store the blinding factor `r` per proof (required for NUT-12 DLEQ in P2P transfers). No additional storage needed for PoL verification.

## Testing Strategy

### Unit Tests

- SMT construction: known inputs → expected root hash
- Deterministic ordering: same leaves in any insertion order → same root
- Inclusion proof: extract path, verify against root
- DLEQ verification against NUT-12 test vectors
- Empty tree: correct default root
- Single leaf: correct root

### Integration Tests

- Full lifecycle: create keyset → issue → redeem → expire → build SMT → upload → verify
- Blossom roundtrip: upload blob → download by hash → verify integrity
- Nostr roundtrip: publish event → fetch → parse → verify root
- Tampered blob: modify a leaf → root mismatch detected
- Missing leaf: wallet token not in tree → verification fails

### E2E Tests

```rust
#[tokio::test]
async fn test_pol_smt_full_cycle() {
    // 1. Start mint + local blossom + local Nostr relay
    // 2. Issue 100 tokens to test wallet
    // 3. Redeem 80
    // 4. Expire keyset → triggers SMT build + blossom upload + Nostr publish
    // 5. CLI fetches event, downloads blob, rebuilds tree, finds all 100 tokens
    // 6. Accounting: root.sum == 100, spent == 80, outstanding == 20
}

#[tokio::test]
async fn test_pol_cooperative_reconstruction() {
    // 1. Issue tokens to 3 wallets
    // 2. Expire keyset, publish normally
    // 3. Delete blossom blob (simulate unavailability)
    // 4. Each wallet publishes their proofs via `pol publish`
    // 5. Verifier collects all 3 contributions, rebuilds SMT
    // 6. Computed root matches the Nostr-published root
}

#[tokio::test]
async fn test_pol_detects_omission() {
    // 1. Issue tokens, expire keyset
    // 2. Build SMT but omit one leaf before upload
    // 3. Root won't match what an honest tree would produce
    // 4. Affected miner's verification fails (leaf not found)
    // 5. Miner publishes fraud proof (their valid DLEQ + missing leaf)
}
```

## Dependencies

### ehash-mint:

```toml
[dependencies]
nostr-sdk = "0.37"
serde_cbor = "0.11"
# blossom client (HTTP PUT with SHA256 content addressing)
reqwest = { version = "0.12", features = ["json"] }
```

### ehash-cli:

```toml
[dependencies]
nostr-sdk = "0.37"
serde_cbor = "0.11"
reqwest = { version = "0.12", features = ["json"] }
```

## Configuration

### Mint-side (`config.toml`):

```toml
[pol]
enabled = true
auto_publish = true
relays = ["wss://relay.damus.io", "wss://nos.lol", "wss://relay.nostr.band"]
blossom_url = "https://blossom.example.com"
```

### CLI-side (`~/.ehash/config.toml`):

```toml
[pol]
relays = ["wss://relay.damus.io", "wss://nos.lol"]
blossom_servers = ["https://blossom.example.com", "https://cdn.example.com"]
auto_verify = true
```

## Deployment / Migration

No database migration. Purely additive:

1. Add `audit` module to `ehash-mint` (SMT builder, blossom upload, Nostr publish)
2. Add `pol` module to `ehash-cli` (fetch, verify, publish contribution)
3. Hook `PolPublisher` into `transition_to_expired()`
4. Configure blossom server + relays

Rollback: set `pol.enabled = false`. No data loss, no schema changes.

## Risks & Mitigations

| Risk | Mitigation |
|------|------------|
| Blossom server goes down | Cooperative fallback: miners pool proofs + reconstruct tree |
| Mint omits a leaf from SMT | Affected miner proves fraud via DLEQ on their token + absence from tree |
| Mint inflates total (claims more issued than actual) | SMT root.sum must match the sum of all leaves; fabricated leaves would need valid DLEQ (impossible without keyset private key) |
| Nostr relay censorship | Multi-relay publication; event is tiny (~1KB); any relay works |
| Large trees (>10K leaves) | ~1MB blob; blossom handles this easily; verification is O(log n) per proof |
| Privacy leakage | Expired keysets are dead; published B_ values are blinded (unlinkable to spender) |
| Non-cooperation | Auto-verify in CLI; 1-of-N detection for omission; iterated game incentive |
| Mint refuses to publish | Non-publication = implicit guilt; pre-commitment (Phase 4) makes silence detectable |

## Open Questions

1. **Nostr kind number**: 38383/38384/38385 are placeholders. Should we register or use app-specific range?
2. **Pre-commitment frequency**: On each keyset transition? Every N blocks?
3. **CLI failure notification**: Desktop notification when verification fails, or just stderr/log?
4. **Blossom redundancy**: Should the mint upload to multiple blossom servers, or rely on miners mirroring?
5. **SMT library**: Implement from scratch (~200 LOC for this use case) or use existing Rust SMT crate?

## Sources Consulted

- [ehash-pol-post-expiry-audit thesis](wiki/theses/ehash-pol-post-expiry-audit.md) — game-theoretic analysis, implementation roadmap
- [cashu-nut-compliance-checklist](wiki/concepts/cashu-nut-compliance-checklist.md) — NUT-12 DLEQ, NUT-02 keysets
- [mint-liquidity-threshold-tuning](wiki/concepts/mint-liquidity-threshold-tuning.md) — keyset rotation cadence
- [callebtc PoL Scheme](~/.wiki/topics/ehash/raw/articles/2026-06-15-callebtc-pol-scheme.md) — canonical three-part scheme
- [NUT PR #388](~/.wiki/topics/ehash/raw/articles/2026-06-15-nut-pr388-pol-spec.md) — Sparse Merkle Sum Trees, 256-bit depth, bitmask compression
- [Grunspan/Perez-Marco 2023](~/.wiki/topics/ehash/raw/papers/2026-06-15-grunspan-chaumian-por.md) — formal Chaumian PoR
- [Vitalik "Safe CEX"](~/.wiki/topics/ehash/raw/articles/2026-06-15-vitalik-safe-cex-pol.md) — attack taxonomy
- [BraidPool cooperative verification](~/.wiki/topics/ehash/raw/articles/2026-06-15-braidpool-cooperative-verification.md) — fallback model
- Source code: `crates/ehash-mint/src/keyset/state.rs`, `store.rs`, `http/mod.rs`, `mint/cdk_mint.rs`
