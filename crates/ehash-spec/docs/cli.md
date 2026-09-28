# CLI Wallet (`ehash-cli`)

ehash-cli is a command-line wallet for interacting with an ehash mint. It manages
secp256k1 keypairs, discovers mining share quotes via NUT-28 authenticated lookup,
mints ecash tokens from paid quotes, checks balances, transfers tokens using the
Cashu V4 token format, and melts tokens for Lightning payments.

## Global Options

```
ehash [--wallet-path <PATH>] <COMMAND>
```

| Flag | Env Var | Default | Description |
|------|---------|---------|-------------|
| `--wallet-path` | `EHASH_WALLET_PATH` | `~/.ehash/wallet.json` | Path to wallet key file |

## Wallet Management

Wallet keys are secp256k1 keypairs stored as JSON. The public key is displayed in
both hex (66-char compressed) and bech32 `hpub1...` format. Schnorr signatures
(BIP-340) authenticate requests to the mint per NUT-28.

### `ehash wallet init`

Create a new wallet with a random keypair.

```
ehash wallet init [--force]
```

- `--force` -- Overwrite an existing wallet file.
- Creates parent directories as needed.
- File is written with mode 0600 (Unix).

### `ehash wallet show`

Display the wallet public key.

```
ehash wallet show
```

Output:

```
Wallet path:       "/home/user/.ehash/wallet.json"
Public key (hex):  02abc...
Public key (hpub): hpub1...
```

### `ehash wallet import`

Import an existing secret key.

```
ehash wallet import <HEX_SECRET_KEY>
```

- Accepts a 32-byte (64-char hex) secret key.
- Fails if a wallet already exists at the target path.

## Quote Operations

Quotes represent mining shares assigned to the wallet's pubkey. The mint issues
quotes when the JDC reports shares; they transition through states:
`UNPAID -> PAID -> ISSUED`.

### `ehash quotes list`

List quotes for the wallet's public key using NUT-28 authenticated lookup.

```
ehash quotes list [--mint <URL>] [--state <STATE>] [--unit <UNIT>]
```

| Option | Default | Values |
|--------|---------|--------|
| `--mint` | config/auto-detect | Mint base URL |
| `--state` | `all` | `all`, `unpaid`, `paid`, `issued` |
| `--unit` | (none) | `ehash-t{i}`, or `ehash` for every ehash unit |

Authentication: the request includes a BIP-340 Schnorr signature over
`SHA256("quote_lookup" || pubkey_bytes || timestamp || unit || state)`.

### `ehash quotes show`

Show details of a specific quote by ID.

```
ehash quotes show <QUOTE_ID> [--mint <URL>]
```

## Minting

Redeem paid quotes for ecash tokens. The mint request is signed per NUT-20
(the same key that owns the quote must sign the mint request).

### `ehash mint`

```
ehash mint --all [--mint <URL>]
ehash mint <QUOTE_ID> [--mint <URL>]
```

- `--all` -- Mint tokens from all quotes in PAID state.
- `<QUOTE_ID>` -- Mint a single specific quote.
- Each quote is minted on the active keyset of its own unit (its tranche).
- Tokens are stored in `tokens.json` alongside the wallet file.

Example:

```
$ ehash mint --all
Connecting to mint at http://127.0.0.1:3338...
Querying paid quotes for hpub1...
Found 3 paid quote(s) to mint.

Minting quote abc123...
  Minted 1024 ehash (3 proofs)

Minting complete!
  Successful: 3 quote(s)
  Total minted: 4096 ehash
```

## Balance

### `ehash balance`

Show the total ehash token balance, broken down by mint, then per unit (with
the tier label) and per keyset (with its lifecycle state). "Splittable" is the
part of a unit's balance on its active keyset; the rest can be melted or sent
exact only.

```
$ ehash balance
Token Balance
--------------------------------------------------
http://127.0.0.1:3338: 4096 ehash
  ehash-t0   Iron                     4000 ehash (3000 splittable)
    00abc123 active             3000 ehash
    00def456 melting            1000 ehash
  ehash-t1   Bronze                     96 ehash (96 splittable)
    00abc789 active               96 ehash

Total: 4096 ehash (5 proofs)
```

Amounts in different units are not interchangeable: they redeem at different
ratios.

## Send / Receive

Transfer tokens between wallets using Cashu V4 token strings (`cashuB...`).
Sending performs a swap at the mint when exact denominations are not available,
producing a token for the recipient and change proofs retained locally.

### `ehash send`

```
ehash send <AMOUNT> [--memo <TEXT>] [--mint <URL>] [--unit <UNIT>]
```

- Outputs a Cashu token string to stdout.
- Deducts the amount (plus any swap overhead) from the local token store.
- The token encodes the mint URL, one unit (`ehash-t{i}`), and proofs.
- `--unit` (alias `--tranche`) accepts `ehash-t2`, `t2` or `2`. It is required
  when the wallet holds more than one unit.
- Proofs on the unit's active keyset are split by a swap as needed. Proofs on a
  non-active keyset (Calculating, Melting, legacy `ehash`) send **exact only**:
  the mint refuses to swap them, so the amount must be an exact combination of
  those proofs.

Example:

```
$ ehash send 100 --memo "payment for block template"
Sending 100 ehash...

Token created successfully!

cashuBo2F0gqJha...

Remaining balance: 3996 ehash
```

### `ehash receive`

```
ehash receive <TOKEN>
```

- Accepts `cashuA...` (V3) or `cashuB...` (V4) token strings.
- Swaps proofs on their unit's active keyset at the mint to prevent
  double-spending (one swap per unit); the sender's original proofs are
  invalidated and fresh proofs are stored locally.
- Proofs on a non-active keyset cannot be swapped (the mint refuses them), so
  they are stored as received. Until the receiver melts them, the sender could
  still spend them first.

Example:

```
$ ehash receive cashuBo2F0gqJha...
Receiving token...

Received 100 ehash successfully!

New balance: 100 ehash
```

## Melt Operations

Melting converts ehash tokens to satoshis via Lightning. Only keysets in the
`Melting` lifecycle state (post-coinbase maturity) can be melted. The
ehash-to-sat ratio is fixed per keyset at the time the payout enters Melting.

### `ehash melt list`

List keysets currently available for melting.

```
ehash melt list [--mint <URL>]
```

Output columns: keyset ID, ehash-to-sat ratio, remaining sats, minimum melt
amount, and time until melt window expiry.

### `ehash melt preview`

Preview how many sats a given ehash amount would yield.

```
ehash melt preview <AMOUNT> [--mint <URL>] [--keyset <ID>]
```

- `--keyset` -- Target a specific keyset (defaults to first meltable keyset).

Example:

```
$ ehash melt preview 1000
Melt Preview
--------------------------------------------------
Keyset:     00abc123def456...
Ehash in:   1000 ehash
Sats out:   50 sat
Ratio:      0.05 sat/ehash
Allowed:    yes
```

### `ehash melt pay`

Pay a Lightning invoice using ehash tokens.

```
ehash melt pay <BOLT11> [--mint <URL>]
```

Flow:
1. Parse the bolt11 invoice amount.
2. Find a meltable keyset with sufficient balance.
3. Select proofs covering the required ehash (greedy, largest-first).
4. Create a melt quote at the mint.
5. Execute the melt, sending proofs and receiving a payment preimage.
6. Remove spent proofs from the local token store.

Example:

```
$ ehash melt pay lnbc500n1pj...
Melt Request
--------------------------------------------------
Invoice:    lnbc500n1pj...
Amount:     50 sats

Using keyset: 00abc123def456...
Ehash needed: 1000 ehash

Selected 3 proofs for melt
Creating melt quote...
Executing melt...

Melt Result
--------------------------------------------------
State:    PAID
Amount:   1000 ehash melted
Preimage: abcdef0123456789...

Token balance: 3096 ehash
```

## Configuration

Settings are stored in `~/.ehash/config.toml`.

### `ehash config show`

Display current configuration and config file path.

### `ehash config set`

```
ehash config set <KEY> <VALUE>
```

Valid keys:

| Key | Description | Default |
|-----|-------------|---------|
| `mint_url` | Default mint URL | `http://127.0.0.1:3338` |

### Mint URL Resolution Order

The mint URL is resolved with the following priority:

1. `--mint` CLI flag
2. `EHASH_MINT_URL` environment variable
3. Auto-detect from `.ehash-dev/config/ehash-mint.toml` (dev environment)
4. `~/.ehash/config.toml` setting
5. Built-in default (`http://127.0.0.1:3338`)

## Environment Variables

| Variable | Purpose |
|----------|---------|
| `EHASH_WALLET_PATH` | Override wallet file location |
| `EHASH_MINT_URL` | Override default mint URL |
| `RUST_LOG` | Enable tracing output (e.g., `RUST_LOG=debug`) |

## File Layout

```
~/.ehash/
  wallet.json     # secp256k1 keypair (mode 0600)
  tokens.json     # ecash proofs (local token store)
  config.toml     # CLI configuration
```
