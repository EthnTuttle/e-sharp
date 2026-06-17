# e# (ehash)

> **WARNING: ALPHA SOFTWARE**
>
> This software is provided **"AS IS", without warranty of any kind**, express or implied,
> including but not limited to the warranties of merchantability, fitness for a particular
> purpose, and noninfringement. **Use at your own risk.**
>
> This is experimental software under active development. It is **not suitable for
> production use** and **may result in loss of funds**. Do not use with real money or
> Bitcoin you cannot afford to lose. There is no guarantee of correctness, security,
> or continued operation.

**Stratum V2 mining shares as Cashu ecash.**

---

ehash issues [Cashu](https://cashu.tech/) ecash tokens to Bitcoin miners for their Stratum V2 shares. Miners earn tokens proportional to the work they contribute, held as cryptographic bearer proofs in their own wallets. When payouts unlock — either because a block matures or Lightning liquidity arrives at the mint — miners *melt* their tokens to pay a Lightning invoice.

The mint never custodies miners' tokens (Cashu proofs are bearer instruments held client-side) and cannot link a miner's payout to their hashrate contribution thanks to blinded signatures.

## Architecture

```
[Miners] ──SV1──> [Translator] ──SV2──> [ehash-JDC] ──SV2──> [Pool / Template Provider]
                                              │
                                        ShareReport
                                       (Noise channel)
                                              │
                                              ▼
                                        [ehash-mint]
                                         /        \
                                    Cashu API    LDK Lightning
                                   (NUT-04)      (BOLT12/11)
                                        \        /
                                         ▼      ▼
                                     [Miner Wallets]
                                   (CLI / GUI / Mobile)
```

**Pool mode** (normal): JDC acts as a sub-pool forwarding to any vanilla SV2 pool. No pool-side modifications needed.

**Solo mode** (fallback): JDC connects directly to Bitcoin Core's Template Provider. Keyset lifecycle driven by coinbase maturity (100-block confirmation).

## Features

- **Non-custodial** — miners hold their own ecash proofs; the mint only validates and signs
- **Bearer privacy** — blinded Cashu signatures prevent linking payouts to hashrate
- **Lightning-native** — melt tokens to BOLT11 invoices via the mint's embedded LDK node
- **Pool-agnostic** — works with any Stratum V2 pool; no upstream patches required
- **Automatic solo fallback** — seamless switchover when pool connectivity drops
- **Mobile companion** — P2P wallet connectivity via Iroh
- **LNURL proxy** — Lightning Address support for receiving payments

## Workspace

| Crate | Binary | Description |
|-------|--------|-------------|
| `ehash-mint` | `ehash-mint` | Main daemon: Sv2 Noise listener, Cashu HTTP API, keyset lifecycle, LDK Lightning |
| `ehash-cli` | `ehash` | CLI wallet: quote lookup (NUT-28), minting, melt, send/receive |
| `ehash-gui` | `hashboard` | Desktop GUI for managing daemon stacks and wallet operations |
| `ehash-dev` | `ehash-dev` | Development environment orchestrator (bitcoind, JDC, translator, miner, mint) |
| `ehash-lnurl-proxy` | `ehash-lnurl-proxy` | LNURL-pay proxy connecting to the mint via Iroh |
| `ehash-core` | — | Core types: `EhashPubkey`, bech32 `hpub` encoding, TLV wire format |
| `ehash-sv2` | — | Sv2 extension messages: ShareReport, BlockFoundReport, ChainTipUpdate |
| `ehash-iroh` | — | Unified Iroh P2P connectivity layer |
| `ehash-mobile-core` | — | Rust core for the mobile companion app |
| `ehash-spec` | — | Protocol specification (hostable via `cargo doc`) |
| `portalloc` | — | Cooperative port allocation for parallel tests |
| `refiner-fire` | — | egui widget library for tranche wallet visualization |

### Fork dependencies

The workspace patches several upstream crates to local forks under `forks/`:

| Fork | Purpose |
|------|---------|
| [PioneerHash/stratum](https://github.com/PioneerHash/stratum) | Sv2 protocol crates (binary, framing, codec, noise, parsers) |
| [PioneerHash/sv2-apps](https://github.com/PioneerHash/sv2-apps) | ehash-jdc and ehash-translator binaries |
| [PioneerHash/cdk](https://github.com/PioneerHash/cdk) | Cashu Development Kit with custom payment method support |
| [PioneerHash/mujina](https://github.com/PioneerHash/mujina) | CPU/Bitaxe test miner for development |

## Quick start

Prerequisites: [Nix](https://nixos.org/download/) with flakes enabled.

```bash
# Enter the development shell (provides Rust toolchain, bitcoind, lnd, cln, protoc)
nix develop

# Build all workspace crates + fork binaries
just build-all

# Launch the full dev environment (bitcoind, pool, JDC, translator, miner, mint)
just dev
```

This opens an `mprocs` TUI with all services running on regtest. Two wallet aliases (`ehash1`, `ehash2`) are pre-configured for testing.

For production deployment, see the [setup guide](docs/setup.md).

## Documentation

- **[Setup guide](docs/setup.md)** — from `nix develop` to a production `ehash-mint.toml`
- **[Architecture](docs/architecture.md)** — crate map, pool vs. solo data flow, fork dependencies
- **[Sv2 messages spec](specs/sv2-messages.md)** — wire formats for ShareReport, BlockFoundReport, etc.
- **[Keyset lifecycle spec](specs/keyset-lifecycle.md)** — state machine, payout calculation, orphan bucketing
- **[Test coverage](docs/test-coverage.md)** — E2E test inventory

## Project status

ehash is in active alpha development. The roadmap and current work are tracked on the [PioneerHash project board](https://github.com/orgs/PioneerHash/projects/2).

## License

MIT OR Apache-2.0
