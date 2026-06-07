# HTTP API

The ehash mint exposes a JSON HTTP API composed of standard Cashu NUT endpoints
(provided by `cdk-axum`) and ehash-specific extensions. All endpoints are served
under a single axum `Router` with `tower-http` compression and tracing middleware.

Base URL default: `http://127.0.0.1:8092`

## Standard Cashu NUT Endpoints

These are provided by `cdk-axum::create_mint_router` with the custom payment
method `"ehash"` registered. The mint follows the Cashu protocol (NUTs 01-06)
with `ehash` substituted wherever a payment method identifier appears.

### GET /v1/info

Mint information and supported features.

```json
{
  "name": "ehash-mint",
  "pubkey": "02abc...def",
  "version": "ehash-mint/0.1.0",
  "nuts": {
    "4": { "methods": [{ "method": "ehash", "unit": "ehash" }], "disabled": false },
    "5": { "methods": [{ "method": "ehash", "unit": "ehash" }], "disabled": false }
  }
}
```

### GET /v1/keysets

List all keysets the mint has ever issued.

```json
{
  "keysets": [
    { "id": "00abc123", "unit": "ehash", "active": true },
    { "id": "00def456", "unit": "ehash", "active": false }
  ]
}
```

### GET /v1/keys

Return the public keys for all active keysets, indexed by denomination.

```json
{
  "keysets": [
    {
      "id": "00abc123",
      "unit": "ehash",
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
  "unit": "ehash"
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
blinded signatures.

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

Swap tokens between denominations or keysets.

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

Create a melt quote. The wallet requests to convert ehash tokens back into sats
via a Lightning invoice.

**Request:**

```json
{
  "request": "lnbc10u1p...",
  "unit": "ehash"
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

Execute a melt by providing token inputs to pay a Lightning invoice.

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
  "unit": "ehash",
  "state": "PAID"
}
```

| Field       | Type   | Required | Description                                      |
|-------------|--------|----------|--------------------------------------------------|
| `pubkey`    | string | yes      | Hex-encoded 33-byte compressed secp256k1 pubkey  |
| `timestamp` | u64    | yes      | Unix timestamp (must be within 300s of server)   |
| `signature` | string | yes      | BIP340 Schnorr signature (hex, 64 bytes)         |
| `unit`      | string | no       | Filter by unit (only `"ehash"` supported)        |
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
      "unit": "ehash"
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
      "state": "Active",
      "total_issued_ehash": 50000,
      "redeemed_ehash": 0,
      "melt_info": null
    },
    {
      "keyset_id": "00def456",
      "state": "Melting",
      "total_issued_ehash": 120000,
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
  "state": "Melting",
  "total_issued_ehash": 120000,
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

**Keyset states:**

| State         | Description                                                |
|---------------|-----------------------------------------------------------|
| `Active`      | Currently issuing tokens; shares are being accumulated     |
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

## BOLT12 Offer Endpoint

### GET /v1/info/bolt12-offer

Returns the mint's BOLT12 offer for funding miner payouts. Payments to this
offer trigger keyset rotation: the active keyset transitions to `Melting` state
and a new active keyset is created.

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
