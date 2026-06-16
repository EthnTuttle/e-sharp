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
---

# Spec: ehash Proof of Liabilities Implementation

> Generated from the local `.wiki/` knowledge base (40 articles consulted) + hub `ehash` topic wiki (7 articles, 11 raw sources on PoL).

## Executive Summary

This spec defines the Proof of Liabilities (PoL) system for ehash: a mechanism where the mint publishes its complete issuance/redemption records for expired keysets, enabling miners to cooperatively verify that no tokens were over-issued. Publication uses Nostr events for censorship-resistant availability. Implementation spans two crates: `ehash-mint` (publisher) and `ehash-cli` (verifier).

## System Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                        ehash-mint                            │
│                                                             │
│  KeysetLifecycleManager                                     │
│       │                                                     │
│       ▼ (on transition_to_expired)                          │
│  PolPublisher                                               │
│       │                                                     │
│       ├── queries CDK SignaturesDatabase (all C_ for keyset)│
│       ├── queries CDK ProofsDatabase (all spent x for keyset│
│       ├── queries KeysetStore (lifecycle state)             │
│       │                                                     │
│       ▼                                                     │
│  AuditBundle { keyset_id, issued[], spent[], lifecycle }    │
│       │                                                     │
│       ├── serialize → CBOR                                  │
│       ├── sign with mint key (NUT-06 pubkey)                │
│       ├── compute commitment hash                           │
│       │                                                     │
│       ▼                                                     │
│  NostrPublisher                                             │
│       │                                                     │
│       └── publish kind:38383 event to relay(s)              │
└─────────────────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────────────────┐
│                        ehash-cli                             │
│                                                             │
│  `ehash-cli pol verify [--keyset-id <id>]`                  │
│       │                                                     │
│       ├── fetch kind:38383 events from relay(s)             │
│       ├── verify mint signature on AuditBundle              │
│       ├── verify DLEQ proof on each issued blind sig        │
│       │                                                     │
│       ├── for each wallet token in this keyset:             │
│       │   └── reconstruct B_ = Y + r*G                     │
│       │   └── find matching C_ in issued list               │
│       │   └── verify DLEQ: log_G(A) == log_{B_}(C_)        │
│       │                                                     │
│       ├── compute: outstanding = sum(issued) - sum(spent)   │
│       ├── compare with lifecycle.unredeemed_ehash           │
│       │                                                     │
│       ▼                                                     │
│  VerificationReport { passed, my_tokens_found, totals }     │
└─────────────────────────────────────────────────────────────┘
```

## Data Model

### AuditBundle

The canonical data structure published for each expired keyset.

```rust
/// Complete audit data for an expired keyset, published to Nostr.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditBundle {
    /// Schema version for forward compatibility
    pub version: u8,

    /// The keyset ID (NUT-02 format: "01" + truncated SHA256)
    pub keyset_id: String,

    /// The keyset's public keys (amount → compressed pubkey)
    /// Needed for DLEQ verification
    pub keyset_keys: BTreeMap<u64, PublicKey>,

    /// All blind signatures issued under this keyset.
    /// Each entry: (blinded_message B_, blind_signature C_, amount, dleq_proof)
    pub issued: Vec<IssuedProof>,

    /// All spent secrets redeemed against this keyset.
    /// Each entry: (secret x, amount)
    pub spent: Vec<SpentProof>,

    /// Lifecycle summary at time of expiry
    pub lifecycle: LifecycleSummary,

    /// Mint signature over the bundle (BIP-340 Schnorr on SHA256 of CBOR)
    pub mint_signature: [u8; 64],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssuedProof {
    /// The blinded message (compressed point, 33 bytes)
    pub blinded_message: [u8; 33],
    /// The blind signature (compressed point, 33 bytes)
    pub blind_signature: [u8; 33],
    /// Token amount (power-of-2 denomination)
    pub amount: u64,
    /// DLEQ proof (e, s) proving signature used correct keyset key
    pub dleq: DleqProof,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DleqProof {
    pub e: [u8; 32],
    pub s: [u8; 32],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpentProof {
    /// The secret that was revealed on spend
    pub secret: String,
    /// Token amount
    pub amount: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleSummary {
    /// Total ehash issued (should == sum of issued amounts)
    pub total_issued_ehash: u64,
    /// Total redeemed (should == sum of spent amounts)
    pub redeemed_ehash: u64,
    /// Unredeemed at expiry (total_issued - redeemed)
    pub unredeemed_ehash: u64,
    /// Unredeemed value in sats
    pub unredeemed_sats: u64,
    /// ehash:sat ratio that was in effect
    pub ehash_to_sat_ratio: f64,
    /// Block height when keyset entered melting
    pub entered_at_height: u64,
    /// Block height (or timestamp) of expiry
    pub expired_at: u64,
    /// Payout trigger that initiated this keyset's lifecycle
    pub trigger_type: String,
    /// Tranche index this keyset belonged to
    pub tranche_index: usize,
}
```

### Nostr Event Schema

```
Event kind: 38383 (parameterized replaceable)
  - Chosen to avoid collision with existing NIP kinds
  - Parameterized: "d" tag = keyset_id (one event per expired keyset)

Tags:
  ["d", "<keyset_id>"]                      — dedup/replaceable key
  ["mint", "<mint_url>"]                    — identifies the issuing mint
  ["t", "ehash-pol"]                        — discovery tag
  ["expiry", "<unix_timestamp>"]            — when keyset expired
  ["total_issued", "<amount>"]              — sum of all issued amounts
  ["total_spent", "<amount>"]               — sum of all spent amounts
  ["commitment", "<sha256_hex>"]            — SHA256 of the CBOR payload

Content: base64-encoded CBOR of AuditBundle (without mint_signature field;
         signature is in the Nostr event's sig field OR as a separate tag)

Alternative for large bundles:
  Content: JSON with {"bundle_url": "<blossom_hash>", "commitment": "<sha256>"}
  The full CBOR is uploaded to a blossom server; the event carries the hash.
```

### Pre-Commitment Event (Optional Phase 4)

Published while keyset is still ACTIVE or MELTING, to prevent after-the-fact fabrication.

```
Event kind: 38384 (parameterized replaceable)
Tags:
  ["d", "<keyset_id>"]
  ["mint", "<mint_url>"]
  ["t", "ehash-pol-commitment"]
  ["height", "<block_height>"]              — Bitcoin block when committed
  ["issued_count", "<N>"]                   — number of issued sigs at commit time

Content: SHA256 hash of the issued list as of this block height
```

When the full AuditBundle is later published (kind:38383), verifiers check that the issued list's hash-at-committed-height matches the pre-commitment.

## API Design

### Mint-Side: New HTTP Endpoint

```
GET /v1/audit/keyset/{keyset_id}
```

Returns the AuditBundle as JSON for a given expired keyset. This is a convenience endpoint; the canonical source is the Nostr event.

**Response** (200 OK):
```json
{
  "version": 1,
  "keyset_id": "01abc...",
  "keyset_keys": {"1": "02...", "2": "02...", "4": "02...", ...},
  "issued": [
    {"blinded_message": "02...", "blind_signature": "03...", "amount": 4, "dleq": {"e": "...", "s": "..."}},
    ...
  ],
  "spent": [
    {"secret": "abc123...", "amount": 4},
    ...
  ],
  "lifecycle": { ... },
  "mint_signature": "..."
}
```

**Error responses**:
- 404: Keyset not found or not yet expired
- 400: Keyset exists but is not in Expired state

### Mint-Side: New HTTP Endpoint (Summary)

```
GET /v1/audit/keysets
```

Lists all expired keysets with their audit status.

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
      "published": true,
      "nostr_event_id": "abc123..."
    }
  ]
}
```

### CLI-Side: New Commands

```bash
# Verify all expired keysets the wallet has tokens from
ehash-cli pol verify

# Verify a specific keyset
ehash-cli pol verify --keyset-id 01abc...

# List all published audit bundles (from Nostr)
ehash-cli pol list

# Show audit summary for a keyset
ehash-cli pol inspect --keyset-id 01abc...
```

## Implementation Details

### Phase 1: Mint — AuditBundle Generation (~100 LOC)

**File**: `crates/ehash-mint/src/audit/mod.rs` (new module)

```rust
pub mod bundle;
pub mod publisher;

// Re-exports
pub use bundle::AuditBundle;
pub use publisher::PolPublisher;
```

**File**: `crates/ehash-mint/src/audit/bundle.rs`

Core logic for generating the audit bundle from CDK + KeysetStore data:

```rust
impl AuditBundle {
    pub async fn from_expired_keyset(
        keyset_id: &str,
        mint: &Arc<Mint>,
        keyset_store: &KeysetStore,
    ) -> Result<Self> {
        // 1. Get lifecycle from KeysetStore
        let lifecycle = keyset_store.get(&keyset_id.to_string()).await
            .ok_or(Error::KeysetNotFound)?;

        // Ensure it's expired
        let KeysetState::Expired { expired_at, unredeemed_ehash, unredeemed_sats } = &lifecycle.state
            else { return Err(Error::NotExpired) };

        // 2. Get all blind signatures for this keyset from CDK
        //    CDK's SignaturesDatabase stores: (blinded_message, blind_signature, keyset_id, amount)
        let issued = mint.localstore()
            .get_blind_signatures_for_keyset(&keyset_id.parse()?)
            .await?;

        // 3. Get all spent proofs for this keyset
        let spent = mint.localstore()
            .get_spent_proofs_for_keyset(&keyset_id.parse()?)
            .await?;

        // 4. Get keyset public keys
        let keys = mint.keyset_pubkeys(&keyset_id.parse()?).await?;

        // 5. Assemble the bundle
        // ... (map CDK types to AuditBundle types)
    }
}
```

**Integration point**: Hook into `KeysetLifecycleManager::transition_to_expired()` — after the state transition succeeds, trigger async bundle generation + publication.

### Phase 2: Nostr Publication (~150 LOC)

**File**: `crates/ehash-mint/src/audit/publisher.rs`

**Dependency**: `nostr-sdk` crate (or `nostr` + `nostr-relay-pool`)

```rust
pub struct PolPublisher {
    /// Nostr keys (derived from mint seed or separate PoL key)
    keys: Keys,
    /// Relay URLs to publish to
    relays: Vec<String>,
    /// Client for publishing
    client: Client,
}

impl PolPublisher {
    pub async fn publish_audit_bundle(&self, bundle: &AuditBundle) -> Result<EventId> {
        // 1. Serialize bundle to CBOR
        let cbor = serde_cbor::to_vec(bundle)?;

        // 2. Compute commitment hash
        let commitment = sha256(&cbor);

        // 3. Build Nostr event
        let event = EventBuilder::new(Kind::Custom(38383), base64::encode(&cbor))
            .tag(Tag::identifier(&bundle.keyset_id))
            .tag(Tag::custom(TagKind::Custom("mint".into()), vec![&self.mint_url]))
            .tag(Tag::custom(TagKind::Custom("t".into()), vec!["ehash-pol"]))
            .tag(Tag::custom(TagKind::Custom("expiry".into()), vec![...]))
            .tag(Tag::custom(TagKind::Custom("total_issued".into()), vec![...]))
            .tag(Tag::custom(TagKind::Custom("total_spent".into()), vec![...]))
            .tag(Tag::custom(TagKind::Custom("commitment".into()), vec![hex::encode(commitment)]))
            .sign_with_keys(&self.keys)?;

        // 4. Publish to relays
        self.client.send_event(event).await?;

        Ok(event.id)
    }
}
```

**Configuration** (in `MintConfig`):
```rust
pub struct PolConfig {
    /// Whether PoL publication is enabled
    pub enabled: bool,
    /// Nostr relay URLs for publishing
    pub relays: Vec<String>,
    /// Whether to auto-publish on keyset expiry
    pub auto_publish: bool,
    /// Optional: blossom server for large bundles
    pub blossom_url: Option<String>,
}
```

### Phase 3: CLI Verification (~200 LOC)

**File**: `crates/ehash-cli/src/pol.rs` (new module)

```rust
pub async fn verify_keyset(
    wallet: &Wallet,
    keyset_id: &str,
    relays: &[String],
) -> Result<VerificationReport> {
    // 1. Fetch AuditBundle from Nostr (kind:38383, d-tag = keyset_id)
    let bundle = fetch_audit_bundle(relays, keyset_id).await?;

    // 2. Verify mint signature on bundle
    verify_mint_signature(&bundle)?;

    // 3. Verify DLEQ proofs on each issued entry
    for issued in &bundle.issued {
        verify_dleq(
            &bundle.keyset_keys[&issued.amount],
            &issued.blinded_message,
            &issued.blind_signature,
            &issued.dleq,
        )?;
    }

    // 4. Check our own tokens are present
    let my_proofs = wallet.get_proofs_for_keyset(keyset_id).await?;
    let mut found = 0;
    let mut missing = vec![];

    for proof in &my_proofs {
        // Reconstruct B_ from our blinding factor
        // B_ = Y + r*G where Y = hash_to_curve(secret), r = blinding factor
        let y = hash_to_curve(&proof.secret)?;
        let blinded_message = y + proof.blinding_factor * G;

        if bundle.issued.iter().any(|i| i.blinded_message == blinded_message.serialize()) {
            found += 1;
        } else {
            missing.push(proof.clone());
        }
    }

    // 5. Verify accounting identity
    let sum_issued: u64 = bundle.issued.iter().map(|i| i.amount).sum();
    let sum_spent: u64 = bundle.spent.iter().map(|s| s.amount).sum();
    let outstanding = sum_issued - sum_spent;

    let accounting_valid = sum_issued == bundle.lifecycle.total_issued_ehash
        && sum_spent == bundle.lifecycle.redeemed_ehash
        && outstanding == bundle.lifecycle.unredeemed_ehash;

    Ok(VerificationReport {
        keyset_id: keyset_id.to_string(),
        passed: missing.is_empty() && accounting_valid,
        my_tokens_total: my_proofs.len(),
        my_tokens_found: found,
        my_tokens_missing: missing.len(),
        sum_issued,
        sum_spent,
        outstanding,
        accounting_valid,
        dleq_valid: true, // would have errored above if not
        missing_proofs: missing,
    })
}
```

### Phase 4: Pre-Commitment (Future)

On each keyset rotation (transition out of Active), the mint publishes a kind:38384 event committing to the current issued count and hash. This creates a chain of commitments that the final AuditBundle must be consistent with.

### Phase 5: Bounty Mechanism (Future)

If a miner proves fraud (presents a valid token missing from the published bundle), they receive a bounty from the forfeiture pool. This converts the audit from "reputational" to "economic" enforcement.

## CDK Database Access

The implementation relies on two CDK database traits that already exist:

```rust
// From cdk-common/src/database/mint/mod.rs

/// Already exists — retrieves all blind signatures for a keyset
trait SignaturesDatabase {
    async fn get_blind_signatures_for_keyset(
        &self,
        keyset_id: &Id,
    ) -> Result<Vec<BlindSignature>>;

    async fn get_total_issued(&self, keyset_id: &Id) -> Result<Amount>;
}

/// Already exists — retrieves spent proofs
trait ProofsDatabase {
    async fn get_proofs_by_keyset_id(&self, keyset_id: &Id) -> Result<Vec<ProofInfo>>;
    async fn get_total_redeemed(&self, keyset_id: &Id) -> Result<Amount>;
}
```

No new CDK database methods are required.

## Wallet Storage (ehash-cli)

The wallet needs to persist blinding factors alongside proofs to enable verification:

```rust
/// Already stored by CDK wallet — each proof retains its blinding factor (r)
/// from the minting process. This is stored in the wallet's local DB.
/// No new storage is needed for Phase 3 verification.
```

CDK wallets already store the blinding factor `r` per proof (required for NUT-12 DLEQ verification in P2P transfers). No additional wallet storage is needed.

## Testing Strategy

### Unit Tests

- `AuditBundle::from_expired_keyset` with mock CDK database
- DLEQ verification against known test vectors (NUT-12 vectors)
- CBOR serialization/deserialization roundtrip
- Commitment hash computation
- Accounting identity checks (issued - spent = outstanding)

### Integration Tests

- Full lifecycle: create keyset → issue tokens → redeem some → expire → generate bundle → verify
- Round-trip through Nostr: publish → fetch → deserialize → verify
- Fraud detection: tamper with bundle (remove an issued sig) → verify catches it
- Large bundles: 10,000+ issued proofs → verify performance

### E2E Tests (in `ehash-tests`)

```rust
#[tokio::test]
async fn test_pol_full_cycle() {
    // 1. Start mint with PoL enabled
    // 2. Create keyset, issue 100 tokens to test wallet
    // 3. Redeem 80 tokens
    // 4. Expire keyset
    // 5. Verify mint published to Nostr (use local relay)
    // 6. Run ehash-cli pol verify
    // 7. Assert all 100 tokens found in published bundle
    // 8. Assert accounting: issued=100, spent=80, outstanding=20
}

#[tokio::test]
async fn test_pol_detects_omission() {
    // 1. Start mint
    // 2. Issue tokens, expire keyset
    // 3. Manually tamper: remove 1 issued entry from bundle before publish
    // 4. Run verification
    // 5. Assert: verification fails, missing proof reported
}
```

## Dependencies

### New crate dependencies for `ehash-mint`:

```toml
[dependencies]
nostr-sdk = "0.37"          # Nostr event creation + relay publishing
serde_cbor = "0.11"         # CBOR serialization (compact binary)
base64 = "0.22"             # Encoding for Nostr content field
```

### New crate dependencies for `ehash-cli`:

```toml
[dependencies]
nostr-sdk = "0.37"          # Fetching events from relays
serde_cbor = "0.11"         # Deserializing audit bundles
```

## Configuration

### Mint-side (`config.toml`):

```toml
[pol]
enabled = true
auto_publish = true
relays = [
    "wss://relay.damus.io",
    "wss://nos.lol",
    "wss://relay.nostr.band"
]
# Optional: for large bundles (>256KB)
blossom_url = "https://blossom.example.com"
```

### CLI-side (`~/.ehash/config.toml`):

```toml
[pol]
# Relays to fetch audit bundles from
relays = [
    "wss://relay.damus.io",
    "wss://nos.lol"
]
# Auto-verify on startup
auto_verify = true
```

## Deployment / Migration

No database migration needed — all data already exists in CDK's SQLite tables and the ehash KeysetStore. The PoL feature is purely additive:

1. Add `audit` module to `ehash-mint`
2. Add `pol` module to `ehash-cli`
3. Wire up `PolPublisher` in the mint's startup sequence
4. Hook publication trigger into `transition_to_expired()`
5. Add CLI subcommand `pol` with `verify`/`list`/`inspect`

Rollback: disable `pol.enabled` in config. No data loss, no schema changes.

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Mint issues tokens to itself before expiry | Contrarian research | total_issued must match total shares (verifiable via SV2 logs) |
| Relay censorship prevents miners from fetching bundles | N/A | Multi-relay publication + HTTP fallback endpoint |
| Large bundles exceed Nostr event limits | NUT PR #388 discussion | Blossom upload with hash in event; or chunked events |
| Privacy leakage from published data | BitMEX research | Expired keysets are dead — no ongoing tracking possible |
| Non-cooperation (miners don't verify) | Vitalik "500 ETH attack" | Auto-verify in CLI; 1-of-N detection property; iterated game |
| Mint refuses to publish | Thesis analysis | Pre-commitment (Phase 4); non-publication = implicit guilt |
| DLEQ verification performance on large sets | N/A | Batch verification; parallel iteration; ~1ms per proof on modern hardware |

## Open Questions

1. **Exact Nostr kind number**: 38383 is placeholder. Should we register via NIP process or use application-specific range?
2. **Bundle size threshold for blossom**: At what size (bytes) do we split to blossom vs inline? 256KB? 1MB?
3. **Relay selection**: Should the mint publish to user-configured relays, or should there be "well-known" ehash audit relays?
4. **Pre-commitment frequency**: Every block? Every N blocks? On keyset transitions only?
5. **Should the CLI notify the user** (desktop notification / email) when verification fails, or just log it?

## Sources Consulted

- [ehash-pol-post-expiry-audit thesis](wiki/theses/ehash-pol-post-expiry-audit.md) — game-theoretic analysis, implementation roadmap, privacy assessment
- [cashu-nut-compliance-checklist](wiki/concepts/cashu-nut-compliance-checklist.md) — NUT-12 DLEQ, NUT-02 keysets, NUT-07 state check
- [mint-liquidity-threshold-tuning](wiki/concepts/mint-liquidity-threshold-tuning.md) — keyset rotation cadence, epoch design
- [callebtc PoL Scheme](~/.wiki/topics/ehash/raw/articles/2026-06-15-callebtc-pol-scheme.md) — canonical three-part scheme
- [NUT PR #388](~/.wiki/topics/ehash/raw/articles/2026-06-15-nut-pr388-pol-spec.md) — Sparse Merkle Sum Trees, epoch chaining
- [Grunspan/Perez-Marco 2023](~/.wiki/topics/ehash/raw/papers/2026-06-15-grunspan-chaumian-por.md) — formal Chaumian PoR
- [Vitalik "Safe CEX"](~/.wiki/topics/ehash/raw/articles/2026-06-15-vitalik-safe-cex-pol.md) — attack taxonomy
- [BraidPool cooperative verification](~/.wiki/topics/ehash/raw/articles/2026-06-15-braidpool-cooperative-verification.md) — verification spectrum
- Source code: `crates/ehash-mint/src/keyset/state.rs`, `store.rs`, `http/mod.rs`, `mint/cdk_mint.rs`
