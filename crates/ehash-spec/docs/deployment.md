# Deployment

This document describes the two operational modes of ehash, their network
topologies, component requirements, and startup order.

## Pool Mining Mode

Normal operation. The ehash JDC connects to any vanilla Stratum V2 pool.
The pool requires no modifications.

```text
[Miners] --> [Translator] --> [ehash JDC] --> [Vanilla Pool] --> [Bitcoin Network]
                                   |
                             ShareReport
                             RegisterChannelPubkey
                                   |
                                   v
                             [ehash-mint]
                                   ^
                         LN/on-chain payments
                        (trigger keyset lifecycle)
```

### Characteristics

- **Pool is unmodified**: any Stratum V2 pool works (SRI, DEMAND, Braiins, etc.)
- **JDC handles hpub mapping**: maps channel pubkeys to ehash wallet pubkeys
- **Message set**: `ShareReport` and `RegisterChannelPubkey` only
- **Payout triggers**:
  - Inbound BOLT12 Lightning payment to the mint (instant)
  - On-chain funding of the mint wallet (manual)
- **No coinbase access**: pool receives the coinbase, not JDC
- **No orphan risk at the ehash layer**: pool handles block propagation

### When to use

This is the default production mode. Use it whenever a trusted Stratum V2 pool
is available. Miners benefit from pool variance smoothing while still receiving
ehash tokens for every contributed share.

## Solo Mining Mode

Fallback mode. JDC connects directly to a Template Provider and submits blocks
to the Bitcoin network without a pool intermediary.

```text
[Miners] --> [Translator] --> [ehash JDC] --> [Template Provider] --> [Bitcoin Network]
                                   |
                    ShareReport + BlockFoundReport
                         + ChainTipUpdate
                    + RegisterChannelPubkey
                    + MintConnectionSetup
                                   |
                                   v
                             [ehash-mint]
                          (coinbase-based lifecycle)
```

### Characteristics

- **Full message set**: all five Sv2 message types are active
- **`MintConnectionSetup`** provides the coinbase `script_pub_key` so the
  Template Provider pays JDC's address
- **`BlockFoundReport`** sent when a miner's share meets network difficulty
- **`ChainTipUpdate`** forwarded on every `SetNewPrevHash` from the Template
  Provider, carrying the tip's `prev_hash`, absolute BIP34 height and `n_bits` —
  enabling the mint to track confirmations, detect orphans, and rotate keysets at a
  difficulty retarget so epochs stay separated
- **Coinbase maturity**: keyset enters MELTING only after 100 confirmations
- **Orphan detection**: mint compares expected `prev_hash` chain; falls back to
  Bitcoin RPC `getblock` for verification
- **LN payments still work**: BOLT12 inbound payments can also trigger rotation

### When to use

Solo mode activates automatically when the pool connection is lost. It is also
useful for small operations that want full sovereignty over block rewards and do
not need pool variance smoothing.

## Mode Switching

JDC switches modes automatically based on pool connectivity:

1. **Pool connection lost** -- JDC enters `JdMode::SoloMining`:
   - Begins sending `BlockFoundReport` and `ChainTipUpdate` to the mint
   - Sends `MintConnectionSetup` with coinbase `script_pub_key`
   - Template Provider provides block templates directly

2. **Pool reconnects** -- JDC returns to pool mode:
   - Stops sending `BlockFoundReport` and `ChainTipUpdate`
   - Shares resume flowing to the pool

3. **In-flight keysets preserved**: any keyset in `Calculating` state (waiting
   for confirmations) continues its lifecycle across mode switches. The mint
   tracks chain tips independently of which mode produced them.

## Component Requirements

| Component          | Pool Mode | Solo Mode | Notes                                    |
|--------------------|-----------|-----------|------------------------------------------|
| bitcoind           | Optional  | Required  | Orphan detection via RPC, coinbase query |
| Template Provider  | Not used  | Required  | Provides block templates to JDC          |
| LDK Node           | Optional  | Optional  | Enables Lightning melts (BOLT12 offers)  |
| Vanilla SV2 Pool   | Required  | Not used  | Any pool, no modifications needed        |
| ehash-mint         | Required  | Required  | Core daemon                              |
| ehash JDC          | Required  | Required  | Sub-pool / share reporter                |
| Translator Proxy   | Required  | Required  | Sv1-to-Sv2 bridge for legacy miners      |

## Service Dependencies and Startup Order

Services must start in dependency order. Arrows indicate "must be ready before":

```text
bitcoind --> ehash-mint --> JDC --> Translator --> (miners connect)
                |
                +--> LDK Node (if enabled, needs bitcoind RPC)
```

### Detailed startup sequence

1. **bitcoind** -- must be synced and RPC reachable
2. **ehash-mint** -- connects to bitcoind RPC (if configured), starts:
   - Sv2 Noise listener (waits for JDC)
   - HTTP API (Cashu endpoints + lifecycle)
   - Keyset lifecycle manager
   - LDK node (if configured)
   - BOLT12 payment processor
   - Periodic maintenance loop
3. **ehash JDC** -- connects to ehash-mint via Noise, then to pool or Template
   Provider; sends `MintConnectionSetup` followed by `RegisterChannelPubkey`
4. **Translator Proxy** -- connects to JDC, opens Sv1 listener for miners
5. **Miners** -- connect to Translator and begin hashing

### Graceful shutdown

`ehash-mint` shuts down on `SIGINT`/`SIGTERM`:
- Closes the Sv2 listener (no new connections)
- Aborts the maintenance loop
- Active keysets persist in the database and resume on next start

## Network Exposure

| Endpoint          | Default Bind         | Protocol         | Purpose                          |
|-------------------|----------------------|------------------|----------------------------------|
| Sv2 listener      | `0.0.0.0:34266`     | Noise-encrypted TCP | Accepts JDC connections        |
| HTTP API          | `127.0.0.1:8092`    | HTTP (plaintext)   | Cashu NUT endpoints + lifecycle |
| LDK peer port     | `0.0.0.0:9735`      | Lightning p2p      | Peer connections for channels   |

### Security considerations

- **Sv2 listener** uses Noise NK handshake with a static authority keypair.
  Only JDCs possessing the correct authority public key can connect. Safe to
  expose to the internet.
- **HTTP API** binds to localhost by default. Place behind a reverse proxy
  (nginx, caddy) with TLS for public access. Exposes Cashu wallet endpoints
  and keyset lifecycle queries.
- **LDK peer port** is standard Lightning protocol. Expose to the internet for
  channel connectivity. Channels are required for BOLT12 melt payouts.

## Configuration Reference

Relevant configuration sections (TOML):

```toml
[sv2]
listen_host = "0.0.0.0"
listen_port = 34266
authority_public_key = "<hex>"
authority_secret_key = "<hex>"

[mint]
listen_host = "127.0.0.1"
listen_port = 8092
base_reward = 1000000
block_bonus_multiplier = 100
quote_expiry_secs = 86400

[keyset]
coinbase_maturity_blocks = 100
melting_expiry_blocks = 1209600      # 2 weeks
mint_fee_percent = 2.0
state_check_interval_secs = 60
retarget_detection_enabled = true    # epoch separation on difficulty retarget
retarget_require_epoch_boundary = true
retarget_poll_interval_secs = 600

[bitcoin_rpc]                        # Optional in pool mode
host = "127.0.0.1"
port = 8332
user = "bitcoin"
password = "bitcoin"

[ldk]                                # Optional
enabled = true
network = "bitcoin"
listen_host = "0.0.0.0"
listen_port = 9735

[database]
path = "./ehash-mint.db"
```
