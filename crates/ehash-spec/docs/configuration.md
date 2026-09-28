# Configuration

ehash-mint is configured via a TOML file. All fields support environment variable
overrides using the prefix `EHASH_MINT` with double-underscore separators:

```
EHASH_MINT__<SECTION>__<FIELD>=value
```

For example, `EHASH_MINT__SV2__LISTEN_PORT=34267` overrides `\[sv2\] listen_port`.

The daemon loads configuration using `Settings::from_file(path)`, which reads the
TOML file first then applies any matching environment variables on top.

## \[sv2\] Section

Sv2 Noise protocol listener for receiving share reports from JDC.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `listen_host` | String | `"0.0.0.0"` | Sv2 Noise listener bind address |
| `listen_port` | u16 | `34266` | Sv2 Noise listener port |
| `authority_public_key` | String | *required* | Noise protocol authority public key (hex-encoded, 32 bytes) |
| `authority_secret_key` | String | *required* | Noise protocol authority secret key (hex-encoded, 32 bytes) |
| `max_connections` | Option\<u32\> | `None` | Maximum concurrent Sv2 connections (unlimited if unset) |

The authority keypair authenticates the Sv2 Noise channel between JDC and the mint.
Both keys must be exactly 32 bytes when decoded from hex (64 hex characters).

## \[mint\] Section

HTTP API server and token issuance parameters.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `listen_host` | String | `"127.0.0.1"` | HTTP API bind address |
| `listen_port` | u16 | `8092` | HTTP API port |
| `name` | String | `"Ehash Mint"` | Mint display name (NUT-06 info) |
| `description` | String | `"Mining share ecash - proof of work, proof of payment"` | Mint description |
| `base_reward` | u64 | `1000000` | Ehash tokens issued per share at network difficulty |
| `block_bonus_multiplier` | u64 | `100` | Multiplier applied when a share finds a block |
| `quote_expiry_secs` | u64 | `86400` | Quote validity duration in seconds (24 hours) |
| `mint_seed` | Option\<String\> | `None` | Explicit CDK mint seed (hex-encoded, 32 bytes) |

### Token Economics

Each valid share reported by JDC earns `base_reward` ehash tokens, scaled by the
ratio of share difficulty to network difficulty. When a share also finds a block,
the reward is multiplied by `block_bonus_multiplier`.

### Seed Derivation

If `mint_seed` is not set, the CDK mint seed is derived automatically:

```
seed = SHA-256("ehash-mint-cdk-seed" || authority_secret_key_bytes)
```

This ensures cryptographic separation between the Sv2 Noise transport key and the
CDK mint signing key, even though they share the same source material. Setting
`mint_seed` explicitly allows independent key rotation.

## \[database\] Section

Persistent storage backend for quotes, keysets, and token state.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `type` | String | `"sqlite"` | Database backend: `"sqlite"` or `"postgres"` |
| `path` | PathBuf | `"./ehash-mint.db"` | SQLite file path (used when type is sqlite) |
| `connection_string` | Option\<String\> | `None` | PostgreSQL connection string (used when type is postgres) |

When `type = "postgres"`, the `connection_string` field is required.

## \[bitcoin_rpc\] Section

Optional. Enables orphan detection by connecting to Bitcoin Core RPC.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `host` | String | `"127.0.0.1"` | Bitcoin Core RPC host |
| `port` | u16 | `18443` | Bitcoin Core RPC port |
| `user` | String | `"bitcoin"` | RPC authentication username |
| `password` | String | `"bitcoin"` | RPC authentication password |

When this section is present, the mint monitors block confirmations and detects
chain reorganizations that orphan previously-found blocks. Orphaned keysets are
transitioned to `ORPHANED` state, preventing further minting or melting.

## \[ldk\] Section

Optional. Enables Lightning Network melt payouts via an embedded LDK node.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `enabled` | bool | `false` | Enable LDK node for Lightning payments |
| `storage_dir` | PathBuf | `"./ldk-data"` | Storage directory for LDK node data |
| `listen_host` | String | `"0.0.0.0"` | Host for Lightning peer connections |
| `listen_port` | u16 | `9735` | Port for Lightning peer connections |
| `web_port` | Option\<u16\> | `None` | Management UI port (disabled if None) |
| `network` | String | `"regtest"` | Bitcoin network: `"bitcoin"`, `"testnet"`, `"signet"`, `"regtest"` |
| `fee_percent` | f32 | `0.01` | Fee reserve percentage (0.01 = 1%) |
| `min_fee` | u64 | `10` | Minimum fee reserve in sats |

When `enabled = true`, miners can melt their ehash tokens by paying Lightning
invoices. The fee reserve ensures routing fees are covered.

## \[keyset\] Section

Keyset lifecycle state machine parameters.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `coinbase_maturity_blocks` | u64 | `100` | Blocks before coinbase is spendable (Bitcoin consensus rule) |
| `melting_expiry_blocks` | u64 | `2016` | Melting window in blocks (one difficulty epoch, ~2 weeks) |
| `ln_liquidity_threshold_sats` | u64 | `1000000` | LN payment threshold to trigger keyset rotation (1M sats) |
| `mint_fee_percent` | f64 | `2.0` | Fee percentage deducted from payout before ratio calculation |
| `default_min_melt_sats` | u64 | `1000` | Minimum melt amount in sats per keyset |
| `state_check_interval_secs` | u64 | `60` | Background check interval for state transitions (seconds) |
| `mock_coinbase_sats` | Option\<u64\> | `None` | Mock coinbase value for dev/testing (production: None) |
| `retarget_detection_enabled` | bool | `true` | Rotate keysets forward on a difficulty retarget so epochs stay separated |
| `retarget_require_epoch_boundary` | bool | `true` | Only treat an nBits change as a retarget at `height % 2016 == 0`. Set `false` only on testnet3 |
| `retarget_poll_interval_secs` | u64 | `600` | Chain-tip poll interval for the Bitcoin RPC retarget backstop. Ignored without `[bitcoin_rpc]` |

### Difficulty-Epoch Separation

When the network retargets, a share worth `difficulty_ratio` 1.0 represents a
different amount of absolute work than it did before. Because a payout divides one
sat pool by weighted issued ehash, a keyset spanning a retarget would pay both
epochs at the same rate. On a detected retarget the mint therefore rotates every
active keyset forward and buckets the old one for the next payout.

Detection uses `ChainTipUpdate.n_bits` from JDC and, independently, the mint's own
Bitcoin RPC polled every `retarget_poll_interval_secs` — so it works in pool mode
and with no JDC connected. The last observed epoch is persisted, so a restart does
not re-detect a phantom retarget.

Leave `retarget_require_epoch_boundary = true` on mainnet and signet. Regtest has
`powNoRetargeting`, so nBits never changes and none of this fires.

### Lifecycle Overview

1. Keyset enters `Active` state; miners earn ehash tokens.
2. When a block is found (solo) or LN payment arrives (pool), the active
   keyset of every tranche unit rotates to `Calculating` and each unit gets a
   new active keyset.
3. After `coinbase_maturity_blocks` confirmations (or immediately for LN
   payments), keyset transitions to `Melting`.
4. Miners have `melting_expiry_blocks` blocks to redeem tokens at the calculated ratio.
5. After the melting window expires, keyset is `Expired`. Unredeemed tokens are forfeited.

If the backing block is orphaned, the keyset enters `Orphaned` state and is
bucketed into the next confirmed keyset's payout.

Each tranche unit has its own active keyset, and a payout rotates all of them at
once. One sat pool is split over the claimants' signed supply (CDK issued minus
redeemed) at their tranche weights: claimant `k` in tranche `i` gets
`floor(pool * w_i * S_k / sum_j(w_j * S_j))`, and its ratio is that slice over
`S_k`. See [token-economics.md](token-economics.md).

## \[\[tranches\]\] Section

Difficulty tranche configuration. An ordered array of bands partitioning the
difficulty ratio space. Each share's `difficulty_ratio` (share_diff /
network_diff) determines which tranche it falls into, and thus which unit its
quote is issued in: tranche `i` is unit `ehash-t{i}`. The unit name is derived
from the index and cannot be configured.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `floor` | f64 | — | Minimum difficulty ratio (inclusive) for this band |
| `ceiling` | f64 | — | Maximum difficulty ratio (exclusive) for this band |
| `base_reward` | u64 | — | Maximum ehash per share in this band (at the ceiling) |
| `weight` | u64 | — | Redemption weight for weighted pool allocation at payout time |

Default (five tranches, Iron to Firstfruit):

```toml
[[tranches]]
floor = 1e-10
ceiling = 1e-7
base_reward = 100
weight = 1

[[tranches]]
floor = 1e-7
ceiling = 1e-4
base_reward = 50
weight = 10

[[tranches]]
floor = 1e-4
ceiling = 1e-1
base_reward = 25
weight = 100

[[tranches]]
floor = 1e-1
ceiling = 1.0
base_reward = 10
weight = 1000

[[tranches]]
floor = 1.0
ceiling = 10.0
base_reward = 5
weight = 10000
```

Supply compression at higher tiers means fewer tokens are issued per unit of
high-difficulty work, but each token redeems for proportionally more sats due to
the higher weight.

Tranches may be appended, but startup refuses a config with fewer tranches than
`1 + max(tranche_index)` over the lifecycle rows that have not expired, since
those units still hold live tokens. Editing a band's fields only affects future
quotes and payouts.

### Issuance Formula

For a share with `difficulty_ratio` falling into tranche `t`:

```
normalized = clamp((difficulty_ratio - t.floor) / (t.ceiling - t.floor), 0, 1)
amount = max(1, normalized * t.base_reward * multiplier)
```

Where `multiplier` is `block_bonus_multiplier` (default 100) if the share found
a block, otherwise 1. A ratio above the top ceiling is clamped into the top
tranche; shares below the lowest floor are aggregated by a sub-floor
accumulator.

### Validation Rules

- Tranches must be sorted by `floor` (ascending)
- Bands must not overlap (`t[i].ceiling <= t[i+1].floor`)
- Each band must have `floor < ceiling`
- `base_reward` must be > 0
- `weight` must be > 0

## \[rate_limit\] Section

HTTP and Sv2 rate limiting to prevent DoS.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `global_rpm` | u32 | `120` | Maximum HTTP requests per minute per IP |
| `max_sv2_connections` | u32 | `64` | Maximum concurrent Sv2 connections |
| `body_limit_bytes` | usize | `1048576` | HTTP request body size limit (1 MB) |

The HTTP rate limiter uses a token-bucket algorithm via `tower-governor`.
Requests exceeding the limit receive HTTP 429 (Too Many Requests). The body
limit returns HTTP 413 (Payload Too Large) for oversized requests.

```toml
[rate_limit]
global_rpm = 120
max_sv2_connections = 64
body_limit_bytes = 1048576
```

## \[logging\] Section

Structured logging configuration.

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `level` | String | `"info"` | Log level: `"trace"`, `"debug"`, `"info"`, `"warn"`, `"error"` |
| `format` | String | `"text"` | Output format: `"text"` or `"json"` |

## Example Configuration

A complete configuration file with all sections:

```toml
[sv2]
listen_host = "0.0.0.0"
listen_port = 34266
authority_public_key = "3a1e7d3e3b0f4c5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a"
authority_secret_key = "deadbeefcafebabe0123456789abcdef0123456789abcdef0123456789abcdef"

[mint]
listen_host = "127.0.0.1"
listen_port = 8092
name = "Ehash Mint"
description = "Mining share ecash - proof of work, proof of payment"
base_reward = 1000000
block_bonus_multiplier = 100
quote_expiry_secs = 86400
# mint_seed = "a1b2c3..."  # Optional: explicit 32-byte hex seed

[database]
type = "sqlite"
path = "./ehash-mint.db"
# connection_string = "postgres://user:pass@localhost/ehash"

[bitcoin_rpc]
host = "127.0.0.1"
port = 18443
user = "bitcoin"
password = "bitcoin"

[ldk]
enabled = true
storage_dir = "./ldk-data"
listen_host = "0.0.0.0"
listen_port = 9735
# web_port = 3001
network = "regtest"
fee_percent = 0.01
min_fee = 10

[keyset]
coinbase_maturity_blocks = 100
melting_expiry_blocks = 2016
ln_liquidity_threshold_sats = 1000000
mint_fee_percent = 2.0
default_min_melt_sats = 1000
state_check_interval_secs = 60
retarget_detection_enabled = true
retarget_require_epoch_boundary = true
retarget_poll_interval_secs = 600

[[tranches]]
floor = 0.0
ceiling = 1.0
base_reward = 1000000
weight = 1

[rate_limit]
global_rpm = 120
max_sv2_connections = 64
body_limit_bytes = 1048576

[logging]
level = "info"
format = "text"
```

## Environment Variable Override Examples

```bash
# Override mint port
export EHASH_MINT__MINT__LISTEN_PORT=9000

# Override database path
export EHASH_MINT__DATABASE__PATH=/var/lib/ehash/mint.db

# Override log level
export EHASH_MINT__LOGGING__LEVEL=debug

# Override keyset fee
export EHASH_MINT__KEYSET__MINT_FEE_PERCENT=1.5
```

Environment variables take precedence over file values, enabling
deployment-specific overrides without modifying the configuration file.
