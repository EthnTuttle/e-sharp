> Last updated: 2026-09-28 | ehash v0.1.x

# ehash User Guide

## Table of Contents

1. [What is ehash?](#1-what-is-ehash)
2. [Quick Start](#2-quick-start)
3. [Mining Setup](#3-mining-setup)
4. [ehash-cli Reference](#4-ehash-cli-reference)
5. [ehash-forge (GUI Wallet)](#5-ehash-forge-gui-wallet)
6. [Token Lifecycle](#6-token-lifecycle)
7. [Tranches Explained](#7-tranches-explained)
8. [Mobile App (Preview)](#8-mobile-app-preview)
9. [FAQ & Troubleshooting](#9-faq--troubleshooting)

---

## 1. What is ehash?

ehash turns your mining shares into ecash tokens you can redeem for sats — enabling any community to run their own mining pool with variance-smoothed payouts, no FPPS-scale capital required.

```
    Mine shares        Earn tokens         Redeem for sats
   ┌─────────┐       ┌───────────┐       ┌──────────────┐
   │  ASIC   │ ───── │   ehash   │ ───── │  Lightning   │
   │ hashing │       │  tokens   │       │   invoice    │
   └─────────┘       └───────────┘       └──────────────┘
```

**How it works:**
- You point your miner at an ehash translator (like connecting to any pool)
- Every valid share you submit earns you ehash tokens
- Tokens are blind-signed ecash — the mint can't see who redeems what
- When a payout event happens (block found or Lightning payment received), a melting window opens
- During the window, you burn tokens and receive sats to any Lightning invoice

**Key properties:**
- **No accounts.** Your identity is a disposable keypair. Generate a new one anytime.
- **Privacy.** Blind signatures make token issuance and redemption unlinkable. The mint knows aggregate stats but not your spending patterns.
- **Bearer tokens.** Tokens are yours. Transfer them to anyone by copy-paste or QR code. No permission needed.
- **No minimum withdrawal.** Melt any amount above 1,000 sats during the window.

---

## 2. Quick Start

Five steps from "I have an ASIC" to "I earned my first tokens":

**Step 1: Generate your identity**

```bash
ehash wallet init
```

This creates a keypair and prints your `hpub1...` address. That address is your mining identity.

**Step 2: Configure your mint**

```bash
ehash config set mint_url https://mint.yourmintdomain.com
```

Your operator will give you the mint URL.

**Step 3: Configure your ASIC**

In your miner's pool settings:
- **URL:** `stratum+tcp://translator-host:3333`
- **Username:** your `hpub1...` address (from step 1)
- **Password:** anything (ignored)

**Step 4: Wait for shares**

Your miner submits shares. Each valid share creates a quote (a claim for ehash tokens) at the mint. Check your pending quotes:

```bash
ehash quotes list --state paid
```

**Step 5: Mint your tokens**

```bash
ehash mint --all
```

This redeems all paid quotes for blind-signed tokens. Check your balance:

```bash
ehash balance
```

You now hold ehash tokens. When the next melting window opens, you can convert them to sats.

---

## 3. Mining Setup

### Connecting your ASIC

ehash uses a translator that speaks SV1 stratum (the protocol your ASIC already knows). Connect your miner to the translator like you would any pool:

| Setting | Value |
|---------|-------|
| Pool URL | `stratum+tcp://<translator-host>:3333` |
| Username | Your `hpub1...` address |
| Password | Anything (e.g., `x`) |

The translator converts SV1 to SV2 and forwards your shares to JDC, which reports them to the mint.

### Username format

Your username is your hpub address. Optionally add a worker suffix separated by a dot:

```
hpub1q0886en7lnhwa2c2dqx99eeapvzqepdlmjxhj3e9nreuzctw9lqcc57mf0
hpub1q0886en7lnhwa2c2dqx99eeapvzqepdlmjxhj3e9nreuzctw9lqcc57mf0.worker1
hpub1q0886en7lnhwa2c2dqx99eeapvzqepdlmjxhj3e9nreuzctw9lqcc57mf0.rig2.gpu0
```

Worker suffixes are informational — all shares credit to the same hpub regardless of suffix. Use suffixes to identify individual machines in your monitoring.

### Generating your hpub identity

```bash
# Create a new wallet (generates random keypair)
ehash wallet init

# View your public key
ehash wallet show
```

Output:
```
Wallet path:       /home/you/.ehash/wallet.json
Public key (hex):  02a1b2c3...
Public key (hpub): hpub1q0886en7lnhwa2c2dqx99eeapvzqepdlmjxhj3e9nreuzctw9lqcc57mf0
```

The `hpub` line is what you put in your miner's username field.

**Important:** Back up your wallet file (`~/.ehash/wallet.json`). Loss of this file means you cannot claim your tokens. The wallet contains your private key which proves ownership of your quotes.

### Multiple miners, one identity

Use the same hpub across all your miners. All shares accumulate into the same quote pool. Differentiate machines with worker suffixes for monitoring purposes.

---

## 4. ehash-cli Reference

### `ehash wallet init`

Create a new wallet with a random keypair.

```bash
ehash wallet init
ehash wallet init --force  # overwrite existing wallet
```

### `ehash wallet show`

Display your public key in hex and hpub format.

```bash
ehash wallet show
```

### `ehash wallet import`

Import an existing secret key (64 hex characters = 32 bytes).

```bash
ehash wallet import a1b2c3d4...your-64-char-hex-secret-key
```

### `ehash config set`

Set configuration values (persisted to `~/.ehash/config.json`).

```bash
ehash config set mint_url https://mint.example.com
```

### `ehash config show`

Display current configuration.

```bash
ehash config show
```

### `ehash quotes list`

List your pending quotes at the configured mint. Requires your wallet (for NUT-28 signature auth).

```bash
ehash quotes list                    # all quotes
ehash quotes list --state paid       # only redeemable quotes
ehash quotes list --unit ehash-t0    # filter by unit (ehash = all tranches)
ehash quotes list --mint https://other-mint.com  # override mint URL
```

### `ehash quotes show`

Show details of a specific quote.

```bash
ehash quotes show <quote-id>
```

### `ehash mint`

Redeem paid quotes for blind-signed ecash tokens.

```bash
ehash mint --all                     # mint all paid quotes
ehash mint <quote-id>                # mint a specific quote
ehash mint --mint https://other.com  # override mint URL
```

### `ehash balance`

Show your current token balance (stored locally in your wallet), per mint, per
unit and per keyset.

```bash
ehash balance
```

Each tranche is its own unit (`ehash-t0` for Iron, `ehash-t1` for Bronze, and so
on), so your balance is listed per unit. Amounts in different units are not
interchangeable: they redeem at different ratios. The "splittable" part of a
unit's balance is on that unit's active keyset. The rest (on a keyset that is
Calculating or Melting, or in the legacy `ehash` unit) can be melted or sent
exact only.

### `ehash melt list`

List keysets currently in MELTING state (available for redemption).

```bash
ehash melt list
```

### `ehash melt preview`

Preview how many sats you'd receive for a given ehash amount.

```bash
ehash melt preview 5000                # preview melting 5000 ehash
ehash melt preview 5000 --keyset 00abc  # specify keyset
```

### `ehash melt pay`

Execute a melt: burn tokens and pay a Lightning invoice.

```bash
ehash melt pay lnbc500n1pj...your-bolt11-invoice
```

The mint validates the keyset is in MELTING state, burns your token proofs, pays your invoice via Lightning, and confirms the payment.

### `ehash send`

Create a transferable token string.

```bash
ehash send 1000                      # send 1000 ehash
ehash send 1000 --memo "thanks"      # include a memo
ehash send 1000 --unit t2            # send Silver (ehash-t2) tokens
```

Outputs a `cashuB...` token string you can give to anyone. A token carries a
single unit; `--unit` is required when your wallet holds more than one.

**Non-active proofs send exact only.** The mint only swaps (splits) proofs on a
unit's active keyset. Once a payout rotates your keyset, its proofs can still be
sent, but only as they are: the amount must be an exact combination of those
proofs, with no change. Melting them is usually the better option.

### `ehash receive`

Receive tokens from a Cashu token string. Proofs on their unit's active keyset are swapped at the mint to prevent double-spend. Proofs on any other keyset cannot be swapped and are stored as received, so the sender could still spend them first; melt them promptly.

```bash
ehash receive cashuBthequoted...token...string
```

---

## 5. ehash-forge (GUI Wallet)

> **Audience: Miners/Users.** ehash-forge is the desktop client for miners. Operators use [hashboard](mainnet-hashboard.md) instead.

ehash-forge is a desktop GUI wallet built with egui. It provides visual balance management, minting, melting, and translator status monitoring.

### Installation

```bash
# Build from the ehash flake
nix build .#ehash-forge

# Or run directly
nix run .#ehash-forge
```

### First launch

On first launch, ehash-forge needs to connect to your ehash-mint instance. There are two ways:

**Option A: QR code pairing**

1. Your operator generates a pair token on the mint (this needs the mint's operator secret, so only the operator can do it)
2. The mint displays a QR code (or text: `ehash://connect?ticket=<node_ticket>&pair=<token>`)
3. Scan or paste it in the forge pairing dialog

**Option B: Manual pairing**

1. Get the mint's Iroh node ticket from your operator
2. Get a pair token (valid for 10 minutes, single-use)
3. Enter both in the forge connection settings

After pairing, your device's NodeId is added to the mint's allowlist. Future connections are automatic.

### Balance view

The main screen shows:
- Total ehash balance across all tranches
- Per-tranche breakdown (Iron, Bronze, Silver, Gold, Firstfruit)
- Estimated sat value based on current melt ratios
- Keyset states (which are meltable now)

### Minting flow

1. Click "Mint" to check for paid quotes
2. Select quotes to redeem (or "Mint All")
3. Tokens are blind-signed and added to your local balance

### Melting flow

1. Click "Melt" when a keyset is in MELTING state
2. Enter the ehash amount to melt
3. Provide a Lightning invoice (or generate one from your LN wallet)
4. Confirm — the mint burns your proofs and pays your invoice

### Translator status tab

Shows the connection status of the local translator:
- Connected miners (by worker suffix)
- Share submission rate
- JDC upstream connection health
- Current pool/solo mode

---

## 6. Token Lifecycle

Understanding how shares become sats:

```
┌────────────────────────────────────────────────────────────────────┐
│                     Token Lifecycle                                 │
│                                                                    │
│  1. SHARE      2. QUOTE       3. TOKEN       4. MELT     5. SATS  │
│  ─────────    ──────────     ─────────      ────────    ────────  │
│  Miner        Mint auto-     Wallet         Wallet      Lightning │
│  submits      creates PAID   redeems for    burns       invoice   │
│  valid        quote (no      blind-signed   tokens      paid by   │
│  share        action         ecash          during      mint      │
│               needed)                       window                 │
└────────────────────────────────────────────────────────────────────┘
```

**Step by step:**

1. **Share submitted** — Your ASIC finds a share meeting the difficulty target. JDC reports it to the mint (73 bytes, fire-and-forget).

2. **Quote created (auto-PAID)** — The mint classifies the share by tranche, computes the ehash amount, and creates a pre-paid quote. Unlike normal Cashu (where you pay to get a quote), proof-of-work IS the payment. Quotes are auto-minted every 30 seconds.

3. **Mint tokens** — Your wallet queries quotes via NUT-28 (authenticated by your keypair), then redeems them for blind-signed tokens. The blind signature means the mint signs without seeing the final token — it can't link issuance to future redemption.

4. **Keyset rotates** — A payout event occurs:
   - **Solo mode:** Your pool finds a block (wait 100 confirmations for maturity)
   - **Pool mode:** An inbound Lightning payment exceeds the threshold
   - The active keyset of every tranche transitions to MELTING. Each tranche gets a new active keyset for future shares.

5. **Melt tokens** — During the melting window (~2 weeks), burn your tokens by providing a Lightning invoice. The mint pays the invoice and records the redemption atomically.

6. **Expiry** — If you don't melt within the window, tokens expire. Unredeemed sats stay with the operator. Enable notifications to avoid this.

### Key timing

| Event | Duration |
|-------|----------|
| Share → Quote created | Immediate (auto, every 30s batch) |
| Quote → Mintable | Immediate (quotes are pre-PAID) |
| Quote expiry (if not minted) | 24 hours |
| Keyset active period | Until next payout trigger |
| CALCULATING → MELTING | Seconds (LN) or ~17 hours (100 blocks) |
| Melting window | ~2 weeks (2016 blocks) |

---

## 7. Tranches Explained

Your hardware determines which tranche your tokens belong to. This happens automatically — you don't need to do anything.

### What are tranches?

Tranches are difficulty tiers. The pool assigns your miner a difficulty target based on your hashrate (vardiff). That difficulty determines which tranche your shares fall into:

| Tranche | Your Hardware | Character |
|---------|--------------|-----------|
| **Iron** | Bitaxe, Nerdminer (<2 TH/s) | Abundant tokens, low per-token value |
| **Bronze** | S9, S19, S21 singles (2-500 TH/s) | Moderate supply and value |
| **Silver** | S21 farms (500 TH/s - 16 PH/s) | Fewer tokens, higher per-token value |
| **Gold** | Medium farms (16-500 PH/s) | Scarce, high value |
| **Firstfruit** | Large operations (500+ PH/s) | Very scarce, highest per-token value |

### Why different tiers?

Higher-difficulty shares are harder to produce — they represent more provable work per share. The tranche system reflects this:

- **Supply compression**: Higher tiers mint fewer tokens per share (lower `base_reward`)
- **Value concentration**: Higher tiers get a larger share of the sat pool at melt time (higher `weight`)
- **Net effect**: A Firstfruit token is worth many times more sats than an Iron token

This creates a natural scarcity gradient. Iron tokens are common and fast-moving. Firstfruit tokens are rare and individually valuable.

### What this means for you

- **Bitaxe miner**: You produce many Iron tokens per day. Each is worth a small amount of sats. High liquidity, steady accumulation.
- **S21 miner**: You produce Bronze/Silver tokens. Fewer per day, but each worth more at melt time.
- **Farm operator**: You produce Gold/Firstfruit tokens. Scarce but high-value. Each token represents significant proven work.

Your tranche is determined by each share's difficulty — you can't choose it. Most of a Bitaxe's shares are Iron and most of an S21's are Bronze, but a lucky high-difficulty share is paid in the tranche it lands in (luck passthrough).

### Redemption math (simplified)

A payout brings one sat pool (less the mint fee). It is divided among the
rotating keysets and any bucketed ones by weight times outstanding tokens:

```
keyset_slice = pool * weight * keyset_tokens / sum(weight_j * tokens_j)
your_payout  = your_tokens * keyset_slice / keyset_tokens
```

`tokens` counts what was actually minted and not yet melted on each keyset, so
quotes nobody mints do not dilute anyone. Every token of a tranche earns the
same rate at a given payout, and a tranche with 10x the weight earns 10x the
sats per token.

In practice: check your expected payout with `ehash melt preview <amount>` or the melt preview endpoint.

---

## 8. Mobile App (Preview)

> **Audience: Miners/Users.** The mobile app is the companion wallet for miners on the go.

The ehash mobile app connects to your mint via Iroh P2P for balance monitoring and token management on the go.

### QR pairing

1. Open the mobile app and tap "Connect to Mint"
2. Your operator shows you a pairing QR code (or gives you a text ticket + pair token)
3. Scan the QR code — the app connects via Iroh and registers your device
4. Pairing is one-time; future connections are automatic

The QR encodes: `ehash://connect?ticket=<iroh_node_ticket>&pair=<64-hex-token>`

### Features

- **Balance monitoring** — View total ehash balance and per-tranche breakdown
- **Push notifications** — Get notified when:
  - New tokens are available to mint
  - A keyset transitions to MELTING (time to redeem!)
  - A melt completes (sats received)
- **Auto-melt** — Optionally auto-redeem tokens when melting windows open (requires a configured Lightning wallet for invoice generation)
- **Mining status** — See real-time hashrate and share submission from your miners

### Auto-melt

When enabled, the app tracks keyset state transitions. When a keyset moves to MELTING:
1. The app generates a Lightning invoice from your configured wallet
2. Submits a melt request to the mint
3. Sats arrive in your Lightning wallet automatically

This ensures you never miss a melting window.

---

## 9. FAQ & Troubleshooting

### "My shares aren't showing up"

1. **Check your hpub format.** The username must be a valid bech32m string starting with `hpub1`. Verify with `ehash wallet show`.
2. **Check translator connection.** Is your miner connected? Look for accepted shares in your miner's dashboard.
3. **Check JDC connection to mint.** The JDC must be connected to the mint's Sv2 listener. Ask your operator to verify `RegisterChannelPubkey` messages are arriving.
4. **Wait for the batch.** Quotes are created in ~30-second batches. Give it a minute.
5. **Check mint URL.** Run `ehash config show` to verify you're pointed at the right mint.

### "Keyset expired before I could melt"

The melting window is approximately 2 weeks (2016 blocks). If you missed it:
- Unredeemed tokens are forfeited — there is no recovery
- Enable push notifications in the mobile app or check `ehash melt list` regularly
- Consider enabling auto-melt if you have a Lightning wallet that can generate invoices

Ask your operator about the configured `melting_expiry_blocks` — some mints may use longer windows.

### "Melt failed"

Common causes:
- **LN channel lacks liquidity** — The mint's Lightning node doesn't have enough outbound capacity. Try a smaller amount or wait for channels to rebalance.
- **Invoice amount mismatch** — The invoice must match the sat amount for your ehash quantity at the current ratio. Use `ehash melt preview` first.
- **Keyset not in MELTING state** — Check `ehash melt list`. If the keyset shows a different state, you can't melt yet (or the window already closed).
- **Invoice expired** — Generate a fresh invoice and try again.

### "How do I check my payout ratio?"

```bash
# Via CLI — list meltable keysets with ratios
ehash melt list

# Preview what you'd receive
ehash melt preview 5000

# Via API directly
curl -s https://mint.example.com/v1/keysets/lifecycle | jq '.[] | select(.state == "Melting")'
curl -s https://mint.example.com/v1/keysets/melt/preview -d '{"keyset_id":"00abc","ehash_amount":5000}'
```

### "Can I use multiple workers?"

Yes. Use the same hpub with different suffixes:

```
hpub1q08...c57mf0.worker1    (ASIC #1)
hpub1q08...c57mf0.worker2    (ASIC #2)
hpub1q08...c57mf0.bitaxe     (Bitaxe)
```

All shares credit to the same hpub. Suffixes are for your monitoring only — they don't affect token accounting.

### "Are my tokens safe if the GUI crashes?"

Yes. Tokens are stored in your local wallet file (`~/.ehash/wallet.json` for CLI, or the forge data directory for GUI). The GUI is just a viewer — it doesn't hold tokens in memory. If ehash-forge crashes:
- Your tokens remain in the wallet file
- No melt operations are interrupted (the mint handles atomicity)
- Restart the GUI and your balance reappears

### "What happens during downtime?"

If the mint goes offline temporarily:
- Your ASIC keeps hashing (JDC falls back to solo mining within ~2 seconds)
- Shares are buffered (up to 10,000 reports) with exponential backoff retry
- When the mint comes back, buffered shares are replayed — no accounting loss
- Minting/melting operations will fail until connectivity returns; just retry

### "Can I transfer tokens to someone else?"

Yes. ehash tokens are bearer instruments:

```bash
# Sender
ehash send 1000 --memo "for you"
# Outputs: cashuBtoken...string...here

# Receiver (different person/wallet)
ehash receive cashuBtoken...string...here
```

The receiver's wallet performs a swap at the mint (to prevent double-spend). After receiving, the tokens belong to them completely.

### "How do I check if I'm connected to the right mint?"

```bash
# Show your configured mint
ehash config show

# Query mint info
curl -s https://mint.example.com/v1/info | jq '{name, description}'
```

Verify the mint name and public key with your operator.

---

## Glossary

| Term | Definition |
|------|-----------|
| **ehash** | Custom ecash unit representing proof-of-work contribution |
| **hpub** | Your mining identity — a bech32m-encoded public key (like a Bitcoin address but for mining) |
| **keyset** | A set of signing keys tied to one payout period. Rotates on block found or LN payment. |
| **tranche** | A difficulty tier (Iron/Bronze/Silver/Gold/Firstfruit) determined by your hardware |
| **melt** | Converting tokens to sats — you burn tokens and receive a Lightning payment |
| **mint** | Converting share quotes into blind-signed tokens you hold locally |
| **quote** | A record of shares you've submitted, waiting to be minted into tokens |
| **blind signature** | Cryptographic technique — the mint signs your token without seeing the final form, preserving privacy |
| **melting window** | The ~2-week period when you can redeem tokens for sats |
| **vardiff** | The pool adjusts your share difficulty to match your hashrate (automatic) |
| **bearer token** | A token where possession = ownership. Like cash — whoever holds it can spend it. |
| **Cashu** | The ecash protocol ehash uses for blind-signed tokens |
| **Lightning** | Bitcoin's payment network — how you receive sats when melting |

---

*See also: [Operators Manual](operators-manual.md) (for deployment details) | [Protocol Specification](../crates/ehash-spec/) (for technical depth)*
