# Identity

Miner identity in ehash is a 33-byte compressed secp256k1 public key called an
`EhashPubkey`. This key is the anchor for all token issuance: shares are
attributed to it, quotes reference it, and NUT-28 wallet lookup is keyed by it.

## EhashPubkey

A valid `EhashPubkey` is exactly 33 bytes: a single prefix byte followed by 32
bytes of x-coordinate on the secp256k1 curve.

| Byte offset | Length | Description |
|-------------|--------|-------------|
| 0           | 1      | Prefix: `0x02` (even y) or `0x03` (odd y) |
| 1..33       | 32     | x-coordinate of the public key |

Any other prefix byte (e.g., `0x04` for uncompressed keys) is rejected.

### Construction

```rust
use ehash_core::EhashPubkey;

// From a 33-byte array
let bytes: [u8; 33] = [0x02, /* ...32 more bytes... */];
let pubkey = EhashPubkey::new(bytes)?;

// From a byte slice (validates length + prefix)
let pubkey = EhashPubkey::from_bytes(&slice)?;

// From hex (66 characters = 33 bytes)
let pubkey = EhashPubkey::from_hex(
    "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798"
)?;
```

### Serialization

```rust
// To raw bytes
let bytes: &[u8] = pubkey.as_bytes();
let array: &[u8; 33] = pubkey.as_array();

// To hex string
let hex: String = pubkey.to_hex();
// => "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798"
```

## hpub Bech32m Encoding

For human-readable contexts (CLI display, QR codes, username fields), the
pubkey is encoded using [Bech32m](https://github.com/bitcoin/bips/blob/master/bip-0350.mediawiki)
with the human-readable part (HRP) `hpub`.

| Component | Value |
|-----------|-------|
| HRP       | `hpub` |
| Separator | `1` |
| Variant   | Bech32m |
| Data      | 33 bytes (compressed secp256k1 pubkey) |

### Example

```
hpub1q0886en7lnhwa2c2dqx99eeapvzqepdlmjxhj3e9nreuzctw9lqcc57mf0
```

The prefix always reads `hpub1` followed by the Bech32m-encoded data and
checksum. Decoding is case-insensitive per the Bech32 specification.

### Roundtrip

```rust
use ehash_core::EhashPubkey;

let pubkey = EhashPubkey::from_hex(
    "0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798"
)?;

// Encode
let hpub: String = pubkey.to_bech32();
assert!(hpub.starts_with("hpub1"));

// Decode
let restored = EhashPubkey::from_bech32(&hpub)?;
assert_eq!(pubkey, restored);
```

### Error conditions

Decoding fails with a typed error when:

- The string is not valid Bech32m (`EhashPubkeyError::InvalidBech32`)
- The HRP is not `hpub` (`EhashPubkeyError::WrongHrp`)
- The decoded payload is not exactly 33 bytes (`EhashPubkeyError::InvalidLength`)
- The prefix byte is not `0x02` or `0x03` (`EhashPubkeyError::InvalidPubkey`)

## Username Parsing

Miners communicate their identity to the pool through the SV2 `user_identity`
field (set during `mining.authorize` or equivalent setup). The ehash system
extracts the `EhashPubkey` from this field using the hpub format.

### Supported formats

| Format | Example | Description |
|--------|---------|-------------|
| Bare hpub | `hpub1q08...c57mf0` | Entire username is the bech32 pubkey |
| hpub + worker suffix | `hpub1q08...c57mf0.worker1` | Pubkey followed by `.` and worker name |
| hpub + multi-part suffix | `hpub1q08...c57mf0.rig1.gpu0` | First `.` separates pubkey from suffix |

### Parsing rules

1. The username must start with `hpub` (case-insensitive).
2. The parser locates the Bech32 `1` separator.
3. After the `1`, it scans for the first `.` character.
   - If a `.` is found: everything before it (including the HRP and `1`) is
     decoded as the hpub. Everything after the `.` is the worker suffix.
   - If no `.` is found: the entire string is decoded as the hpub.
4. If decoding fails, the username is not recognized as an ehash identity and
   returns `None`.

```rust
use ehash_core::{parse_hpub_from_username, extract_worker_suffix};

// Bare hpub
let pubkey = parse_hpub_from_username("hpub1q08...c57mf0").unwrap();

// With worker suffix
let pubkey = parse_hpub_from_username("hpub1q08...c57mf0.worker1").unwrap();
let suffix = extract_worker_suffix("hpub1q08...c57mf0.worker1");
assert_eq!(suffix, Some("worker1"));

// Non-ehash username returns None
assert!(parse_hpub_from_username("alice.worker1").is_none());
```

### Worker suffix

The worker suffix is informational only. It allows miners to distinguish
multiple physical devices sharing the same pubkey (and therefore the same
token balance). The suffix is not used for token issuance or accounting.

## TLV Encoding

When the ehash extension is negotiated during Sv2 connection setup, the
`EhashPubkey` is transmitted in channel setup messages
(`OpenStandardMiningChannel`, `OpenExtendedMiningChannel`) using the Sv2 TLV
(Type-Length-Value) extension mechanism.

### Constants

| Name | Value | Description |
|------|-------|-------------|
| `EXTENSION_TYPE_EHASH` | `0x0003` | Extension type identifier for ehash |
| `TLV_FIELD_TYPE_EHASH_PUBKEY` | `0x01` | Field type for the pubkey within this extension |
| `EHASH_PUBKEY_LENGTH` | `33` | Fixed payload length in bytes |

### Wire format

The TLV is appended to the Sv2 message frame as an extension field:

```
+-------------------+-------------------+-----------+------------------+
| extension_type    | field_type        | length    | value            |
| (2 bytes, LE)     | (1 byte)          | (2 bytes, LE) | (N bytes)   |
+-------------------+-------------------+-----------+------------------+
| 0x03 0x00         | 0x01              | 0x21 0x00 | <33-byte pubkey> |
+-------------------+-------------------+-----------+------------------+
```

| Field | Bytes | Encoding | Value |
|-------|-------|----------|-------|
| `extension_type` | 2 | Little-endian u16 | `0x0003` |
| `field_type` | 1 | u8 | `0x01` |
| `length` | 2 | Little-endian u16 | `0x0021` (33) |
| `value` | 33 | Raw bytes | Compressed secp256k1 pubkey |

**Total TLV size: 38 bytes** (5-byte header + 33-byte payload).

### Encoding and decoding

The `EhashPubkey` type implements the `TlvField` trait from `parsers_sv2`:

```rust
use ehash_core::EhashPubkey;
use parsers_sv2::TlvField;

let pubkey = EhashPubkey::new([0x02; 33])?;

// Encode to wire bytes
let wire_bytes: Vec<u8> = pubkey.to_bytes()?;

// Decode from wire bytes
let tlv = <EhashPubkey as TlvField>::from_bytes(&wire_bytes)?;
let restored = EhashPubkey::from_tlv(&tlv)?;
assert_eq!(pubkey, restored);
```

### Validation on decode

When decoding a TLV, the following checks are performed in order:

1. `extension_type` must equal `0x0003`. Mismatch is an error.
2. `field_type` must equal `0x01`. Mismatch is an error.
3. `value` length must be exactly 33 bytes.
4. The first byte of `value` must be `0x02` or `0x03`.

## Usage in Protocol

The `EhashPubkey` flows through the system as follows:

```
mining.authorize (user_identity = "hpub1q...")
        |
        v
parse_hpub_from_username() --> EhashPubkey
        |
        v
OpenStandardMiningChannel (TLV extension: RegisterChannelPubkey)
        |
        v
JDC associates channel_id --> EhashPubkey
        |
        v
ShareReport { ehash_pubkey, share_count, ... }
        |
        v
Mint creates Quote keyed to EhashPubkey (NUT-28 lookup)
        |
        v
Wallet queries quotes by hpub --> mints tokens
```

### Step-by-step

1. **Miner connects**: The miner sets its `user_identity` to an hpub string
   (optionally with a worker suffix) during the Sv2 authorization flow.

2. **JDC parses identity**: The JDC (Job Declarator Client) calls
   `parse_hpub_from_username()` to extract the `EhashPubkey`. If parsing
   fails, the miner is not eligible for ehash token issuance.

3. **Channel registration**: The pubkey is embedded in a TLV extension field
   (extension type `0x0003`, field type `0x01`) attached to the channel open
   message. This is referred to as `RegisterChannelPubkey` in the protocol.

4. **Share attribution**: When the miner submits valid shares, the JDC emits
   `ShareReport` messages to the mint containing the associated `EhashPubkey`.
   The mint uses this to credit the correct identity.

5. **Quote creation**: The mint creates quotes (pending token issuance records)
   keyed to the `EhashPubkey`. Wallets look up their quotes using NUT-28
   with the hpub as the lookup key.

6. **Token minting**: The wallet presents the quote and receives ecash tokens.
   The pubkey is the bridge between mining work and token ownership.

### Key invariants

- One `EhashPubkey` per mining channel. A miner with multiple channels
  (different workers) may use the same or different pubkeys.
- The pubkey is fixed for the lifetime of a channel. Changing identity
  requires opening a new channel.
- The mint trusts `ShareReport` messages from the JDC. The JDC is the
  authority that maps channel activity to pubkeys.
