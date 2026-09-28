> Last updated: 2026-09-28 | ehash v0.1.x

# ehash Glossary

Shared terminology for the [Operators Manual](operators-manual.md) and [User Guide](user-guide.md).

---

| Term | Definition |
|------|-----------|
| **ehash** | A family of custom Cashu `CurrencyUnit`s representing proof-of-work contribution, one per tranche (`ehash-t0`, `ehash-t1`, ...). Not bitcoin-denominated. One ehash = one unit of provable mining work in its tranche. Only convertible to sats during a keyset's Melting window. |
| **tranche unit** | `ehash-t{i}`, the Cashu unit of tranche `i`. Derived from the index, never configured. Each unit has exactly one active keyset; amounts in different units are not interchangeable (they redeem at different ratios). |
| **legacy unit** | `ehash`, the single unit of mints that predate tranche units. Melt only: its tokens drain through one final payout, then melt in the `ehash` unit until their keyset expires. |
| **tombstone** | The expired keyset the legacy `ehash` unit is rotated onto at the upgrade, so the mint signs nothing more in that unit. |
| **hpub** | Bech32m-encoded compressed secp256k1 public key. The miner's pseudonymous identity. HRP: `hpub`, variant: BIP-350. Example: `hpub1q0886en7lnhwa2c2dqx99eeapvzqepdlmjxhj3e9nreuzctw9lqcc57mf0`. Case-insensitive. |
| **keyset** | A set of CDK blind-signing keys active during a single payout period. One keyset per tranche unit is ACTIVE at a time. Rotates on payout events. Identified by a hex keyset_id. |
| **cohort** | The Active keysets of all tranche units, which rotate together on one payout event under the mint's rotation lock. |
| **signed supply** | A keyset's outstanding tokens as CDK counts them: total signed minus total redeemed. The payout basis; share-time credit (`total_issued_ehash`) is informational only. |
| **swap guard** | The mint refuses (`12002`, "keyset inactive: melt or send exact") any swap whose inputs are not on their unit's Active keyset, so old-cohort tokens cannot move into a new cohort. |
| **exact send** | Sending non-active proofs as they are, with no swap and no change. The only way to transfer tokens whose keyset is Calculating, Melting or legacy. |
| **tranche** | A difficulty band that classifies shares into token tiers (Iron, Bronze, Silver, Gold, Firstfruit). Each tranche has independent `base_reward` (supply) and `weight` (redemption value). |
| **melt** | The act of burning ehash tokens to receive satoshis via a Lightning invoice. Only possible during the MELTING keyset state. Atomic: proofs are burned only after LN payment succeeds. |
| **mint** (verb) | Redeeming a paid quote for blind-signed ecash tokens. The wallet provides blinded secrets; the mint signs them without seeing the final token. |
| **mint** (noun) | The ehash-mint daemon that issues and redeems tokens. Custodial — holds mining revenue and honors redemptions. |
| **quote** | A record that a valid share was reported. In ehash, quotes are pre-PAID (proof-of-work IS the payment). Quotes expire after `quote_expiry_secs` (default 24h) if not minted. |
| **share** | A proof-of-work submission meeting the assigned difficulty target. Represented as a `ShareReport` message (73 bytes) from JDC to mint. |
| **difficulty_ratio** | `share_difficulty / network_difficulty`. Always a tiny fraction for normal shares (10^-12 to 10^-6). Determines tranche classification. |
| **base_reward** | Per-tranche scaling factor. Higher tranches have lower base_reward (supply compression = fewer but denser tokens). |
| **weight** | Per-tranche redemption weight, applied at payout: claimant `k` of tranche `i` gets `pool * w_i * S_k / sum(w_j * S_j)` of one shared pool (`S` = signed supply). Higher tranches have higher weight (more sats per token at melt). |
| **Noise** | The encryption protocol for Sv2 transport. Uses NX handshake pattern. The `authority_secret_key` authenticates the mint; JDC verifies via the corresponding public key. |
| **Sv2** | Stratum V2 — binary mining protocol. Replaced JSON-based SV1. Features: encryption (Noise), job declaration (JDC), extension channels. |
| **SV1** | Stratum V1 — legacy JSON mining protocol. ASICs speak SV1; the translator bridges to SV2. |
| **CDK** | Cashu Dev Kit — the Rust library providing blind signature mint operations, NUT compliance, and keyset management. ehash-mint wraps CDK. |
| **LDK** | Lightning Dev Kit — embedded Lightning node library. Provides melt payouts (ehash→sats). Its channel persistence is the highest-risk data in the stack. |
| **Iroh** | NAT-traversing P2P QUIC transport. Identity = Ed25519 public key (NodeId). Enables GUI/mobile connectivity without port forwarding. Discovery auto-publishes addresses. |
| **JDC** | Job Declarator Client — connects miners to a pool while forwarding share reports to the mint via Sv2 extension channel `0x0100`. |
| **Translator** | Protocol bridge: converts SV1 (ASIC) to SV2 (JDC). Listens on port 3333. Parses hpub from the `mining.authorize` username. |
| **vardiff** | Variable difficulty — the pool/JDC adjusts a miner's share target to maintain a constant submission rate (~6 shares/minute). Higher hashrate = higher difficulty = same share rate. |
| **orphan** | A block that gets reorged out of the canonical chain. Orphaned keysets are bucketed — their tokens combine with the next confirmed payout. |
| **bucketing** | When a keyset is orphaned (or rotated forward at a retarget, or migrated from the legacy unit), it waits in its tranche's bucket. The next payout pays the bucket alongside the rotating cohort. |
| **melting window** | The period (default 2016 blocks, ~2 weeks) during which tokens from a matured keyset can be redeemed for sats. After expiry, unredeemed tokens are forfeited. |
| **payout trigger** | The event that causes keyset rotation: `BlockFound` (solo mode, 100-block maturity wait) or `LnPayment` (pool mode, immediate). `Retarget` and `UnitMigration` move keysets to the bucket without a payout of their own. |
| **blind signature** | Cryptographic primitive (David Chaum): the mint signs a blinded message without seeing the plaintext. The unblinded signature is valid but unlinkable to the signing event. Provides privacy. |
| **bearer token** | A token where possession equals ownership. No identity check on redemption. Transferable by copy-paste. Standard Cashu `cashuB...` V4 encoding. |
| **NUT** | Notation, Usage, and Terminology — the specification documents for the Cashu protocol. ehash implements NUTs 1-12, 15, 17, 28. |
| **NUT-28** | Quote discovery by pubkey — allows authenticated lookup of quotes belonging to a miner's keypair (BIP340 Schnorr signature over request). |
| **pair token** | A 32-byte random token (64 hex chars) for Iroh admission control. Single-use, expires in 10 minutes. Used during initial device pairing. |
| **NodeId** | Iroh identity — Ed25519 public key derived from `iroh.key`. Survives machine migration (copy the key). Clients connect by NodeId, not IP. |
| **StateDirectory** | systemd directive (`StateDirectory=ehash-mint`) creating `/var/lib/ehash-mint` owned by the service. Stays writable under `ProtectSystem=strict`. |
| **sops-nix** | Nix-native secrets management. Encrypts secrets at rest (age); decrypts to tmpfs (`/run/secrets/`) at system activation using the machine's SSH host key. |
| **deploy-rs** | Nix deployment tool with magic rollback. Pushes new configurations to remote NixOS hosts; reverts automatically if the new version fails health checks. |
| **coinbase maturity** | Bitcoin consensus rule: coinbase outputs cannot be spent until 100 confirmations. This determines the wait time from BlockFound to MELTING. |

---

*See also: [Protocol Specification](../crates/ehash-spec/) for formal definitions.*
