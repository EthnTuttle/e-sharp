---
title: "Plan: Operators Manual and User Guide"
type: plan
format: roadmap
sources:
  - wiki/topics/ehash-deployment-playbook.md
  - wiki/concepts/bitcoin-lightning-mint-operations.md
  - wiki/concepts/systemd-units-and-hardening.md
  - wiki/concepts/secrets-management.md
  - wiki/concepts/stateful-data-backups-and-custody.md
  - wiki/concepts/reverse-proxy-and-network-exposure.md
  - wiki/concepts/observability-and-logging.md
  - wiki/concepts/machine-migration-via-iroh.md
  - wiki/concepts/tranche-difficulty-band-calibration.md
  - wiki/topics/ehash-gui-daemon-manager.md
  - output/spec-ehash-protocol-2026-06-21.md
  - crates/ehash-mint/example.config.toml
generated: 2026-06-23
---

# Plan: Operators Manual and User Guide

> Generated from [e-sharp local wiki](.wiki/) (12 articles consulted)

## Executive Summary

Two standalone documentation artifacts for the ehash project: (1) an **Operators Manual** covering deployment, configuration, security, monitoring, backups, and maintenance for mint operators; (2) a **User Guide** covering miner setup, wallet usage (CLI + GUI), token lifecycle, and troubleshooting for end users. Both draw heavily from the wiki's compiled research and the protocol specification, restructured for their respective audiences.

## Architecture Decisions

### Decision 1: Two separate documents, not one

**Context**: The [protocol spec](output/spec-ehash-protocol-2026-06-21.md) already covers the full system from an engineering perspective. Operators and miners have fundamentally different concerns.
**Options considered**:
- Option A: Single combined doc with operator/miner sections
- Option B: Two standalone documents with shared glossary
**Decision**: Option B — distinct documents avoid forcing miners through deployment content and vice versa. A shared glossary/terminology section is extracted into both.
**Consequences**: Some overlap in "how the system works" introductions; mitigated by keeping those brief and linking to the spec for depth.

### Decision 2: Format as spec.html-style rendered documents

**Context**: The project already has `crates/ehash-spec` for rustdoc-rendered specifications. The operators manual and user guide serve a similar "living reference" role.
**Options considered**:
- Option A: Markdown files in `.wiki/output/` (wiki artifacts)
- Option B: Markdown in `docs/` at repo root (shipped with code)
- Option C: Chapters in `crates/ehash-spec` (rustdoc-rendered)
**Decision**: Option B — `docs/operators-manual.md` and `docs/user-guide.md` at repo root. They're code-adjacent, versioned with the release, and can be rendered by any static site tool or read raw.
**Consequences**: Needs a `docs/` directory. Can later be pulled into mdbook or spec.html if desired.

### Decision 3: Configuration reference stays in example.config.toml

**Context**: The [example.config.toml](crates/ehash-mint/example.config.toml) is already extensively commented (220 lines of annotated config). Duplicating it in the manual creates drift.
**Options considered**:
- Option A: Full config reference chapter in the manual
- Option B: Reference the example.config.toml and only explain decision rationale
**Decision**: Option B — the operators manual explains *why* and *when* to set each section, linking to the example for the canonical *what*. A quick-reference table of the most important parameters is included inline.
**Consequences**: Reader needs access to the repo (or the example ships with the binary).

### Decision 4: CLI reference generated from --help, not hand-written

**Context**: `ehash-cli` uses clap with subcommands (wallet, quotes, mint, melt, send, receive, config). The authoritative reference is the binary's `--help` output.
**Options considered**:
- Option A: Hand-written CLI chapter with examples
- Option B: Script that extracts `--help` into markdown + hand-written workflow examples
**Decision**: Option A for now (hand-written with examples), since the CLI is still evolving and a generation script adds maintenance. Each command gets a 2-3 line description + example invocation.
**Consequences**: Must be updated when CLI changes. Phase 5 adds a "check docs against --help" CI step.

---

## Implementation Phases

### Phase 1: Operators Manual — Structure & Core Content (estimated effort: 4-6 hours)

**Goal**: Write the operators manual covering deployment through daily operations.

**Tasks**:
- [ ] Create `docs/` directory at repo root
- [ ] Write `docs/operators-manual.md` with the following chapters:
  1. **Overview** — what ehash-mint is, what it manages (custodial mint, multi-service stack)
  2. **Prerequisites** — hardware, OS, Nix flake, Bitcoin Core synced
  3. **Installation** — `nix build`, binary placement, NixOS module (from [deployment playbook](wiki/topics/ehash-deployment-playbook.md))
  4. **Configuration** — walkthrough of each TOML section with rationale; quick-reference table of critical params; env var override pattern (from [example.config.toml](crates/ehash-mint/example.config.toml))
  5. **Secrets & Key Management** — sops-nix setup, LoadCredential delivery, what each secret protects (from [secrets-management](wiki/concepts/secrets-management.md))
  6. **Service Management** — systemd unit setup, hardening drop-in, ordering (After=bitcoind), crash-loop protection, SIGTERM handling (from [systemd-units-and-hardening](wiki/concepts/systemd-units-and-hardening.md))
  7. **Network & Firewall** — port map (3333/8092/34266/9735), TLS proxy (Caddy), Sv2 Noise boundary, LAN vs public exposure (from [reverse-proxy](wiki/concepts/reverse-proxy-and-network-exposure.md))
  8. **Backups & Disaster Recovery** — three loss domains, SQLite backup procedure, LDK continuous persistence, key custody (from [backups](wiki/concepts/stateful-data-backups-and-custody.md))
  9. **Monitoring & Logging** — JSON log format, journald, Prometheus metrics, key metrics to watch (from [observability](wiki/concepts/observability-and-logging.md))
  10. **Tranche Configuration** — 5-band system, hardware mapping, calibration rationale (from [tranche-calibration](wiki/concepts/tranche-difficulty-band-calibration.md))
  11. **Keyset Lifecycle Operations** — state machine overview, payout triggers, melting window, orphan handling (from [protocol spec §5](output/spec-ehash-protocol-2026-06-21.md))
  12. **Upgrades** — backup-before-upgrade rule, keyset rotation safety, CDK migration notes
  13. **Machine Migration** — full Iroh-based migration procedure (from [migration](wiki/concepts/machine-migration-via-iroh.md))
  14. **Troubleshooting** — common failure modes table (LDK persistence failure, SQLite WAL lock, Noise handshake timeout, rate limit triggered, stale chain tip)

**Dependencies**: Protocol spec and wiki articles (all already written)
**Validation**: Manual covers all sections from the deployment playbook; an operator with Linux + Nix experience can follow it end-to-end
**Wiki grounding**: Synthesizes [deployment playbook](wiki/topics/ehash-deployment-playbook.md), [operations](wiki/concepts/bitcoin-lightning-mint-operations.md), [systemd](wiki/concepts/systemd-units-and-hardening.md), [secrets](wiki/concepts/secrets-management.md), [backups](wiki/concepts/stateful-data-backups-and-custody.md), [network](wiki/concepts/reverse-proxy-and-network-exposure.md), [observability](wiki/concepts/observability-and-logging.md), [migration](wiki/concepts/machine-migration-via-iroh.md)

---

### Phase 2: User Guide — Structure & Core Content (estimated effort: 3-4 hours)

**Goal**: Write the user guide for miners using ehash to earn and redeem tokens.

**Tasks**:
- [ ] Write `docs/user-guide.md` with the following chapters:
  1. **What is ehash?** — 1-page explainer: mine shares → earn ecash tokens → redeem for sats. Privacy properties. No accounts.
  2. **Quick Start** — minimal path from "I have an ASIC" to "I received my first tokens" (5 steps)
  3. **Mining Setup**:
     - Connecting your ASIC to ehash-translator (SV1 stratum, port 3333)
     - Username format: `hpub1...` or `hpub1....worker1`
     - Generating your hpub identity (key generation)
  4. **ehash-cli Reference**:
     - `wallet create` / `wallet info` — identity management
     - `config set-mint` — point at your mint
     - `quotes list` / `quotes check` — see pending share credits
     - `mint` — redeem quotes for blind-signed tokens
     - `balance` — check token balance
     - `melt quote` / `melt` — burn tokens, receive sats via Lightning
     - `send` / `receive` — transfer tokens peer-to-peer
  5. **ehash-forge (GUI Wallet)**:
     - Installation and first launch
     - Connecting to a mint (Iroh pairing via QR or ticket)
     - Balance view, minting, melting workflow
     - Translator status monitoring
  6. **Token Lifecycle** — how shares become tokens, keyset rotation, melting windows, expiry (user-friendly version of spec §4-5)
  7. **Tranches Explained** — what the tiers mean for your hardware class, why token values differ
  8. **Mobile App** (preview) — QR pairing flow, auto-melt, push notifications
  9. **FAQ & Troubleshooting**:
     - "My shares aren't showing up" (check hpub format, translator connection, JDC logs)
     - "Keyset expired before I melted" (expiry window, notification setup)
     - "Melt failed" (LN channel liquidity, invoice amount vs ratio)
     - "How do I check my payout ratio?" (lifecycle endpoint, melt preview)

**Dependencies**: Phase 1 (shared terminology), CLI code review
**Validation**: A miner with a Bitaxe or S21 can follow the quick-start without reading the operators manual
**Wiki grounding**: Based on [protocol spec §2-4](output/spec-ehash-protocol-2026-06-21.md) (identity, wire protocol, token economics), [tranche calibration](wiki/concepts/tranche-difficulty-band-calibration.md), [GUI topic](wiki/topics/ehash-gui-daemon-manager.md)

---

### Phase 3: Diagrams & Visual Aids (estimated effort: 1-2 hours)

**Goal**: Add ASCII/mermaid diagrams that make both documents scannable.

**Tasks**:
- [ ] Operators Manual diagrams:
  - System architecture (adapted from spec §1 diagram)
  - Network exposure map (port/protocol/boundary table as visual)
  - Keyset state machine (from spec §5.1)
  - Backup decision tree (three loss domains)
  - Migration sequence diagram
- [ ] User Guide diagrams:
  - Mining-to-sats flow (simplified 8-step from spec §15)
  - Token lifecycle (ACTIVE → MELTING → EXPIRED, user perspective)
  - Tranche hardware mapping (visual tier chart)
  - CLI workflow diagram (quotes → mint → balance → melt)

**Dependencies**: Phase 1-2 content finalized
**Validation**: Each diagram is self-explanatory without surrounding text
**Wiki grounding**: Diagrams derived from [protocol spec](output/spec-ehash-protocol-2026-06-21.md) §1, §5, §15

---

### Phase 4: Cross-references & Glossary (estimated effort: 1 hour)

**Goal**: Link the two documents together and ensure consistent terminology.

**Tasks**:
- [ ] Create shared glossary section (included in both or as `docs/glossary.md`):
  - ehash, hpub, keyset, tranche, melt, quote, share, difficulty_ratio, Noise, Sv2, CDK, LDK
- [ ] Add "For operators" callouts in user guide (e.g., "Ask your operator about the melting window")
- [ ] Add "For miners" callouts in operators manual (e.g., "Miners will need the authority_public_key for wallet config")
- [ ] Cross-link to protocol spec for deep dives
- [ ] Add version/date header to both docs

**Dependencies**: Phase 1-3
**Validation**: No undefined terms; a reader of either doc can find the other
**Wiki grounding**: Terminology from [protocol spec §2](output/spec-ehash-protocol-2026-06-21.md)

---

### Phase 5: Validation & CI Integration (estimated effort: 1-2 hours)

**Goal**: Ensure docs stay accurate as the code evolves.

**Tasks**:
- [ ] Walk through operators manual against a fresh dev environment (`ehash-dev` stack)
- [ ] Walk through user guide quick-start against the running stack
- [ ] Verify all config parameters mentioned exist in `example.config.toml`
- [ ] Verify all CLI commands mentioned match current `ehash-cli --help` output
- [ ] Add `docs/` to CI linting (markdownlint or similar)
- [ ] Optional: add a "docs freshness" check that flags if `example.config.toml` changes without a docs update

**Dependencies**: Phase 1-4, running dev stack
**Validation**: Both docs are tested against actual software behavior, not just wiki knowledge
**Wiki grounding**: Testing approach from [CI/CD Pipeline](wiki/concepts/cicd-pipeline.md)

---

## Risks & Mitigations

| Risk | Source | Mitigation |
|------|--------|------------|
| Config format changes break docs | Active development | Phase 5 CI check; reference example.config.toml rather than duplicating |
| CLI commands renamed/added | ehash-cli uses clap (evolving) | Hand-written examples are cheap to update; add --help extraction later |
| Tranche parameters not finalized | [tranche-calibration](wiki/concepts/tranche-difficulty-band-calibration.md) notes "design" | Use "default/example" framing, not "these are the production values" |
| LDK backup section becomes stale | LDK persistence API may evolve | Ground in principles (blocking persistence) not specific API calls |
| Mobile app not yet shipped | ehash-mobile-core exists but is pre-release | Mark as "Preview" section in user guide |

## Open Questions

- Should the docs ship as mdbook (multi-page, searchable) or single-file markdown?
- Is there a domain/hosting plan for rendered docs (GitHub Pages, custom site)?
- Should the user guide include pool-mode vs solo-mode setup, or is solo-mode operator-only?
- Should there be a separate "ehash-forge Quick Start" for users who never touch the CLI?

## Sources Consulted

- [e# Deployment Playbook](wiki/topics/ehash-deployment-playbook.md) — deployment path structure, recommended Nix-native flow
- [Bitcoin/Lightning/Mint Operations](wiki/concepts/bitcoin-lightning-mint-operations.md) — service operational contracts
- [systemd Units & Hardening](wiki/concepts/systemd-units-and-hardening.md) — unit config, sandbox, money-daemon pitfalls
- [Secrets Management](wiki/concepts/secrets-management.md) — sops-nix, delivery patterns, threat model
- [Stateful Data, Backups & Key Custody](wiki/concepts/stateful-data-backups-and-custody.md) — three loss domains, LDK as sharpest edge
- [Reverse Proxy & Network Exposure](wiki/concepts/reverse-proxy-and-network-exposure.md) — heterogeneous port model
- [Observability & Logging](wiki/concepts/observability-and-logging.md) — tracing stack, metrics priority
- [Machine Migration via Iroh](wiki/concepts/machine-migration-via-iroh.md) — full migration procedure
- [Tranche Difficulty Band Calibration](wiki/concepts/tranche-difficulty-band-calibration.md) — hardware mapping, 5-band design
- [ehash-gui: Daemon Manager](wiki/topics/ehash-gui-daemon-manager.md) — GUI architecture for operator tooling
- [Spec: ehash Protocol](output/spec-ehash-protocol-2026-06-21.md) — architecture, config, API, token economics, lifecycle
- [example.config.toml](crates/ehash-mint/example.config.toml) — annotated configuration reference
