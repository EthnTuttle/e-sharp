# HTTP API

The ehash mint exposes a JSON HTTP API composed of standard Cashu NUT endpoints
(provided by `cdk-axum`) and ehash-specific extensions. All endpoints are served
under a single axum `Router` with `tower-http` compression and tracing middleware.

Base URL default: `http://127.0.0.1:8092`

## Standard Cashu NUT Endpoints

These are provided by `cdk-axum::create_mint_router` with the custom payment
method `"ehash"` registered. The mint follows the Cashu protocol (NUTs 01-06)
with `ehash` substituted wherever a payment method identifier appears.

The method is always `ehash`; the **unit** is per tranche. Tranche `i` is unit
`ehash-t{i}` (see `GET /v1/tranches`), and each unit has exactly one active
keyset. The legacy `ehash` unit of mints that predate tranche units is melt
only: its active keyset is an expired tombstone, so the mint signs nothing in it.

### GET /v1/info

Mint information and supported features.

```json
{
  "name": "ehash-mint",
  "pubkey": "02abc...def",
  "version": "ehash-mint/0.1.0",
  "nuts": {
    "4": {
      "methods": [
        { "method": "ehash", "unit": "ehash-t0" },
        { "method": "ehash", "unit": "ehash-t1" }
      ],
      "disabled": false
    },
    "5": {
      "methods": [
        { "method": "ehash", "unit": "ehash-t0" },
        { "method": "ehash", "unit": "ehash-t1" },
        { "method": "ehash", "unit": "ehash" }
      ],
      "disabled": false
    }
  }
}
```

NUT-04 (mint) lists the ehash method for the tranche units only. NUT-05 (melt)
lists it for the tranche units plus the legacy `ehash` unit.

### GET /v1/keysets

List all keysets the mint has ever issued.

```json
{
  "keysets": [
    { "id": "00abc123", "unit": "ehash-t0", "active": true },
    { "id": "00abc789", "unit": "ehash-t1", "active": true },
    { "id": "00def456", "unit": "ehash-t0", "active": false },
    { "id": "00fed321", "unit": "ehash", "active": true, "final_expiry": 1790000000 }
  ]
}
```

One keyset per unit is active. Wallets map each proof to its unit through this
list. The legacy tombstone is CDK-active but its `final_expiry` is in the past,
so wallets must not treat it as active.

### GET /v1/keys

Return the public keys for all active keysets, indexed by denomination.

```json
{
  "keysets": [
    {
      "id": "00abc123",
      "unit": "ehash-t0",
      "keys": {
        "1": "02aaa...",
        "2": "02bbb...",
        "4": "02ccc...",
        "8": "02ddd..."
      }
    }
  ]
}
```

### GET /v1/keys/{keyset_id}

Return keys for a specific keyset.

### POST /v1/mint/quote/ehash

Create a mint quote. In ehash, quotes are created internally by the JDC when
shares are reported; wallets do not typically call this endpoint directly.

**Request:**

```json
{
  "amount": 1000,
  "unit": "ehash-t0"
}
```

**Response:**

```json
{
  "quote": "ehash_abc123def456",
  "request": "aabbccdd...",
  "paid": true,
  "state": "PAID",
  "expiry": 1700086400
}
```

### POST /v1/mint/ehash

Mint tokens from a paid quote. The wallet provides blinded messages and receives
blinded signatures. The outputs must be on the active keyset of the quote's unit;
CDK refuses outputs in any other unit.

**Request:**

```json
{
  "quote": "ehash_abc123def456",
  "outputs": [
    { "amount": 1, "id": "00abc123", "B_": "02..." },
    { "amount": 2, "id": "00abc123", "B_": "02..." }
  ]
}
```

**Response:**

```json
{
  "signatures": [
    { "amount": 1, "id": "00abc123", "C_": "03..." },
    { "amount": 2, "id": "00abc123", "C_": "03..." }
  ]
}
```

### POST /v1/swap

Swap tokens between denominations. Inputs and outputs must be in the same unit.

**Swap guard:** every input must be on the lifecycle-Active keyset of its unit.
Inputs on a Calculating, Melting, Orphaned or Expired keyset, on a keyset without
a lifecycle row, or in the legacy `ehash` unit are refused with HTTP 400:

```json
{ "code": 12002, "detail": "keyset inactive: melt or send exact" }
```

Such proofs can still be melted while their keyset is Melting, or sent in exact
denominations. The guard buffers at most 64 KiB of request body (413 above).

**Request:**

```json
{
  "inputs": [
    { "amount": 4, "id": "00abc123", "C": "03...", "secret": "..." }
  ],
  "outputs": [
    { "amount": 2, "id": "00abc123", "B_": "02..." },
    { "amount": 2, "id": "00abc123", "B_": "02..." }
  ]
}
```

**Response:**

```json
{
  "signatures": [
    { "amount": 2, "id": "00abc123", "C_": "03..." },
    { "amount": 2, "id": "00abc123", "C_": "03..." }
  ]
}
```

### POST /v1/melt/quote/ehash

Create a melt quote. The wallet requests to convert ehash tokens of one Melting
keyset into sats via a Lightning invoice. `request` is a JSON string carrying the
keyset, the ehash amount and the bolt11 invoice, whose amount must equal the
preview's `sat_amount`. `unit` must be the keyset's own unit (`ehash-t{i}`, or
`ehash` for a legacy keyset); any other unit is refused.

**Request:**

```json
{
  "method": "ehash",
  "request": "{\"keyset_id\":\"00def456\",\"ehash_amount\":500,\"bolt11\":\"lnbc10u1p...\"}",
  "unit": "ehash-t0"
}
```

**Response:**

```json
{
  "quote": "melt_xyz789",
  "amount": 500,
  "fee_reserve": 10,
  "paid": false,
  "state": "UNPAID",
  "expiry": 1700172800
}
```

### POST /v1/melt/ehash

Execute a melt by providing token inputs to pay a Lightning invoice. Inputs on a
lifecycle-Expired keyset are refused (as on every path that verifies proofs).

**Request:**

```json
{
  "quote": "melt_xyz789",
  "inputs": [
    { "amount": 256, "id": "00abc123", "C": "03...", "secret": "..." },
    { "amount": 256, "id": "00abc123", "C": "03...", "secret": "..." }
  ]
}
```

**Response:**

```json
{
  "paid": true,
  "state": "PAID",
  "payment_preimage": "abcdef..."
}
```

## NUT-28: Quote Discovery by Pubkey

Allows miners to look up their quotes by public key with Schnorr signature
authentication. This prevents unauthorized enumeration of other miners' quotes.

### POST /v1/mint/quote/ehash/pubkey

**Request:**

```json
{
  "pubkey": "02a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2",
  "timestamp": 1700000000,
  "signature": "a1b2c3...64-bytes-hex",
  "unit": "ehash-t0",
  "state": "PAID"
}
```

| Field       | Type   | Required | Description                                      |
|-------------|--------|----------|--------------------------------------------------|
| `pubkey`    | string | yes      | Hex-encoded 33-byte compressed secp256k1 pubkey  |
| `timestamp` | u64    | yes      | Unix timestamp (must be within 300s of server)   |
| `signature` | string | yes      | BIP340 Schnorr signature (hex, 64 bytes)         |
| `unit`      | string | no       | Filter by unit (`ehash-t{i}`; `"ehash"` matches every ehash unit) |
| `state`     | string | no       | Filter by state: `UNPAID`, `PAID`, or `ISSUED`   |

**Signature message construction:**

```text
SHA256("quote_lookup" || pubkey_bytes || timestamp_string || unit_or_empty || state_or_empty)
```

Where `||` is byte concatenation, `timestamp_string` is the decimal ASCII
representation, and absent optional fields use an empty string.

**Response (200 OK):**

```json
{
  "quotes": [
    {
      "quote": "ehash_abc123",
      "request": "aabbccdd...share-hash-hex",
      "paid": true,
      "state": "PAID",
      "expiry": 1700086400,
      "amount": 1000,
      "unit": "ehash-t0"
    }
  ]
}
```

**Error (401 Unauthorized / 400 Bad Request):**

```json
{
  "code": 20010,
  "detail": "Invalid signature"
}
```

Error code `20010` is used for all signature-related failures including invalid
pubkey format, expired timestamps, and signature verification failure.

## Keyset Lifecycle Endpoints

These endpoints expose the ehash keyset state machine, allowing wallets to
discover which keysets are meltable and at what ratio.

### GET /v1/keysets/lifecycle

List all keysets with their lifecycle state.

**Response (200 OK):**

```json
{
  "keysets": [
    {
      "keyset_id": "00abc123",
      "unit": "ehash-t0",
      "state": "active",
      "tranche_index": 0,
      "total_issued_ehash": 50000,
      "outstanding_ehash": 48000,
      "redeemed_ehash": 0
    },
    {
      "keyset_id": "00def456",
      "unit": "ehash-t0",
      "state": "melting",
      "tranche_index": 0,
      "total_issued_ehash": 120000,
      "outstanding_ehash": 75000,
      "redeemed_ehash": 45000,
      "melt_info": {
        "ehash_to_sat_ratio": 0.083,
        "available_sats": 10000,
        "remaining_sats": 6250,
        "min_melt_sats": 100,
        "entered_at_height": 840000,
        "expires_at_height": 842016,
        "bucketed_keysets": ["00aaa111"]
      }
    }
  ]
}
```

### GET /v1/keysets/lifecycle/{keyset_id}

Get detailed lifecycle state for a single keyset.

**Response (200 OK):**

```json
{
  "keyset_id": "00def456",
  "unit": "ehash-t0",
  "state": "melting",
  "tranche_index": 0,
  "total_issued_ehash": 120000,
  "outstanding_ehash": 75000,
  "redeemed_ehash": 45000,
  "melt_info": {
    "ehash_to_sat_ratio": 0.083,
    "available_sats": 10000,
    "remaining_sats": 6250,
    "min_melt_sats": 100,
    "entered_at_height": 840000,
    "expires_at_height": 842016,
    "bucketed_keysets": ["00aaa111"]
  }
}
```

**Error (404 Not Found):**

```json
{
  "error": "Keyset not found"
}
```

**Fields:**

| Field                | Description                                                  |
|----------------------|--------------------------------------------------------------|
| `unit`               | The keyset's unit: `ehash-t{i}`, or `ehash` for a legacy keyset |
| `tranche_index`      | Index into `GET /v1/tranches`                                |
| `total_issued_ehash` | Ehash credited at share time (informational)                 |
| `outstanding_ehash`  | Signed supply still outstanding (CDK issued minus redeemed), the payout basis. Omitted if it cannot be read |
| `melt_info.available_sats` | This keyset's own slice of its payout                  |
| `melt_info.bucketed_keysets` | The other claimants of the same payout               |
| `block_hash`         | Hex hash of the found block (Calculating on a block, or Orphaned) |

**Keyset states** (serialized in lower case):

| State         | Description                                                |
|---------------|-----------------------------------------------------------|
| `Active`      | The one keyset of its unit that signs new tokens           |
| `Calculating` | Rotation triggered; waiting for confirmation/maturity      |
| `Melting`     | Funded and redeemable at fixed `ehash_to_sat_ratio`        |
| `Expired`     | Melt window closed; unredeemed tokens are forfeit          |
| `Orphaned`    | Block was orphaned; bucketed into next melt cycle          |

### POST /v1/keysets/melt/preview

Preview a melt conversion without executing it. Returns the sat amount that
would result from melting a given quantity of ehash tokens.

**Request:**

```json
{
  "keyset_id": "00def456",
  "ehash_amount": 5000
}
```

**Response (200 OK, allowed):**

```json
{
  "keyset_id": "00def456",
  "ehash_amount": 5000,
  "sat_amount": 415,
  "ehash_to_sat_ratio": 0.083,
  "allowed": true,
  "reason": null
}
```

**Response (200 OK, not allowed):**

```json
{
  "keyset_id": "00def456",
  "ehash_amount": 100,
  "sat_amount": 8,
  "ehash_to_sat_ratio": 0.083,
  "allowed": false,
  "reason": "Output 8 sats below minimum 100 sats"
}
```

Possible denial reasons:

- `"Output N sats below minimum M sats"` -- the resulting sat amount is below
  the keyset's `min_melt_sats` threshold.
- `"Output N sats exceeds remaining M sats"` -- insufficient remaining
  liquidity in the keyset.
- `"Keyset not in Melting state"` -- the keyset has not been funded or its melt
  window has expired.

## GET /v1/tranches

Returns the tranche configuration, one entry per tranche unit, plus the global
settings wallets need to display balances and payouts.

**Response (200 OK):**

```json
{
  "tranches": [
    {
      "index": 0,
      "unit": "ehash-t0",
      "raw": { "floor": 1e-10, "ceiling": 1e-7, "base_reward": 100, "weight": 1 },
      "display": {
        "tier_label": "Iron",
        "payout_multiplier": 1.0,
        "difficulty_min": 28147,
        "difficulty_max": 28147497,
        "range_fraction": 9.99e-8
      }
    }
  ],
  "global": {
    "num_tranches": 5,
    "mint_fee_percent": 2.0,
    "melting_expiry_blocks": 2016,
    "ln_liquidity_threshold_sats": 1000000,
    "min_melt_sats": 1000,
    "coinbase_maturity_blocks": 100
  }
}
```

`unit` is always `ehash-t{index}`. `payout_multiplier` is the tranche's weight
relative to the lowest weight; it is the ratio of sats per ehash between tranches
at the same payout.

## BOLT12 Offer Endpoint

### GET /v1/info/bolt12-offer

Returns the mint's BOLT12 offer for funding miner payouts. Payments to this
offer trigger keyset rotation: the active keyset of every tranche unit transitions
to `Melting` and each unit gets a new active keyset. The payment is one pool,
split over the claimants' signed supply at their tranche weights.

**Response (200 OK):**

```json
{
  "offer": "lno1qgsqvgnwgcg35z6ee2h3yczraddm72xrfua9uve2rlrm9deu7xyfzrcgqyqs..."
}
```

**Error (503 Service Unavailable):**

```json
{
  "error": "BOLT12 not available - Lightning node not configured or not ready",
  "code": 503
}
```

## Middleware

The HTTP server applies the following middleware layers (outermost first):

1. **GovernorLayer** (`tower-governor`) -- per-IP rate limiting using a token
   bucket algorithm. Default: 120 requests/minute per IP. Returns HTTP 429
   when exceeded.
2. **RequestBodyLimitLayer** (`tower-http`) -- rejects request bodies exceeding
   the configured limit (default 1 MB) with HTTP 413.
3. **CompressionLayer** (`tower-http`) -- gzip/deflate/br response compression
   based on `Accept-Encoding`.
4. **TraceLayer** (`tower-http`) -- request/response tracing emitted via the
   `tracing` crate at `INFO` level.

Rate limit parameters are configurable via the `[rate_limit]` section in
[configuration](configuration).

## Router Composition

The final router is assembled by merging sub-routers:

```text
CDK mint router (/v1/info, /v1/keys, /v1/keysets, /v1/mint/*, /v1/melt/*, /v1/swap)
  + NUT-28 router (/v1/mint/quote/ehash/pubkey)
  + Keyset lifecycle router (/v1/keysets/lifecycle, /v1/keysets/melt/preview)
  + BOLT12 router (/v1/info/bolt12-offer)
```

The keyset lifecycle and BOLT12 routers are conditional: they are only mounted
when the corresponding subsystem (keyset manager, LDK node) is configured.
