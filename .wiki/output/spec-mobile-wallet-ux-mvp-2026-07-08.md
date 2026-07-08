---
title: "Mobile Wallet UX Spec: MVP User Stories"
type: spec
date: 2026-07-08
tags: [mobile, ux, wallet, onboarding, tranche, fleet, mint, mvp]
sources: [session-interview-2026-07-08]
summary: "Complete MVP UX specification derived from user story interview. Covers onboarding, wallet tranche lifecycle, fleet monitoring, and settings."
---

# Mobile Wallet UX Spec: MVP User Stories

> Derived from user story interview (2026-07-08). Target persona: small-scale miner (home/meetup/off-grid). Design principle: "just works" surface, technical depth buried in settings.

## Persona

- Small hashrate operators: bitcoin communities, meetups, home miners, off-grid miners
- Varying technical depth — UX must not require understanding of JDC, SV2, or pool infrastructure
- Fleet size: typically 3-5 miners; beyond that, users graduate to Translator management

## Core Architecture (UX Perspective)

The app has **two independent concerns**:

1. **Wallet** — talks to mint via Iroh P2P (accumulate ehash, melt to LN)
2. **Fleet Monitor** — talks to miners on LAN via HTTP (status, config)

The app is **never in the mining data path**. Hashrate flows: Miner → JDC/Translator → Pool. The app observes and configures, it doesn't route.

---

## Flow 1: Onboarding

### Step 1 — Connect to Mint
- Entry point: "Connect to Mint" (not "Pair with Daemon")
- Input: QR scan (primary) or paste URL/string
- QR format: `ehash://connect?ticket=<jdc_iroh_id>&pair=<token>&mint=<mint_iroh_id>`
- User sees: "Connect to Mint" — JDC pairing is an invisible implementation detail

### Step 2 — Confirm Mint
- App queries mint for info (name, capabilities, terms)
- Display confirmation screen with mint details
- User confirms → wallet created

### Step 3 — Wallet View (Empty State)
- Land on wallet view with empty active tranche
- Persistent backup nudge (non-blocking, always visible until completed)
  - Key backup and config backup are **separate** actions with separate indicators
- "Add miners" indicator visible

### Key Decisions
- Mint URL provided externally (meetup organizer, community leader)
- No mint discovery/browser in MVP
- Changing mint = full destructive reset (multiple confirmation modals)
- Wallet-as-identity (nostr-compatible key curve for future social features)

---

## Flow 2: Wallet — Tranche Lifecycle

### State Machine

```
Active ehash (accumulating) → Calculating (keyset just rotated) → Sats (meltable) → Expired (forfeited)
```

Transitions driven by **mint keyset rotations**, which are **block-based** (not time-based).

### Wallet View

- **Carousel** of keyset buckets (swipe between tranches)
- **Default view**: Active keyset (most recent, accumulating — "number go up" feedback)
- User-configurable priority for landing view
- Indicators/badges for: most actionable, closest to expiry

### Within a Bucket

- Show amounts of ehash in each tranche within that keyset
- Block countdown remaining + current block height (no wall clock ever)
- Visual decay animation as expiry approaches (urgency without panic)

### Meltable State

- "Melt All" button — accepts LN invoice QR scan or paste
- Partial melt supported (pay specific invoice from larger balance)
- Standard LN payment flow — don't deviate from existing LN app patterns

### Expired State

- Greyed-out historical record
- Show what was lost (amount forfeited)
- Cheeky "thank you on behalf of the mint" message (teaches without scolding)
- User can purge expired ehash from view

### Block Validation

- Trust mint for block height info (primary source)
- Spot-check against mempool.space free API (sparingly, only when mint reports a change)
- Avoid rate limiting — don't poll mempool.space continuously

---

## Flow 3: Fleet Monitoring

### Fleet List View

- Compact list: miner label, hashrate, status indicator
- Tap to drill down into detail view
- "Add miner" action (manual IP entry as primary method)
- Labels: user-assigned, simple persisted strings (e.g., "kitchen Bitaxe")

### Miner Detail View (Drill-Down)

- **Connection status** focused (not hashrate graphs)
- Remote actions if miner supports them and is reachable (restart, frequency/voltage for Bitaxe)
- "Configure" action to set stratum endpoint (user-provided URL)
- Flag problems to user when miner is unreachable or actions unavailable

### Miner Configuration

- Configure stratum endpoint on miner (point at JDC/Translator)
- JDC endpoint: derived from mint QR or user-specified
- Translator endpoint: always user-specified
- Bitaxe is first supported miner; design miner-agnostic for future expansion

### Error Detection

- **5-minute rule**: If miner is added and monitored as healthy, but no ehash accumulates after 5 minutes, show warning
- Observable outcome (no earnings) over config inspection (validating stratum URLs)
- Don't block or alarm — just indicate the problem

---

## Flow 4: Settings (Power-User Depth)

### Available Settings

| Setting | Notes |
|---------|-------|
| Change Mint | Destructive. Multiple confirmation modals. Full wipe. |
| Key Backup | Seed phrase — standard 12/24 word display + confirm-by-re-entry |
| Config Backup | Export to file (miner labels, app config) |
| Miner Fleet | Add/remove/relabel miners |
| Translator | Suggestion when fleet grows large → link to ehash repo |

### Translator Suggestion

- When fleet exceeds threshold, app suggests: "Consider a Translator for aggregate management"
- Links to ehash repository (external setup — requires dedicated daemon on same network)
- Translator uses aggregate mode, hpub set by user

### No Notifications (MVP)

- No push notifications
- Problems indicated immediately when app is open
- "Discover next time you open" is acceptable for MVP

---

## Flow 5: Backup

### Key Backup

- Standard seed phrase flow (12/24 words)
- Display → confirm by re-entry
- Persistent badge until completed

### Config Backup

- Export miner labels, app settings to file
- Separate from key backup (different urgency)
- Persistent badge until completed

### Recovery

- Seed phrase is the only recovery path for wallet identity
- No cloud backup, no account system
- Device loss = seed phrase recovery only

---

## Anti-Patterns (Explicitly Rejected)

- ❌ Linear onboarding wizard (use progressive disclosure instead)
- ❌ Wall clock for tranche expiry (use block countdown)
- ❌ App as mining data router (monitor and configure only)
- ❌ Per-miner earnings attribution (pooled to one wallet)
- ❌ Partial mint migration (destructive = honest)
- ❌ Config inspection for error detection (observable outcomes)
- ❌ "Daemon" or "JDC" in user-facing language (mint-first framing)
- ❌ Notifications in MVP (open-app discovery is fine)

---

## Future (Post-MVP, Out of Scope)

- Push notifications for offline miners / expiring tranches
- Social features via nostr (same key curve)
- Mint discovery/browser
- Per-miner earnings attribution
- Partial mint migration
- Auto-melt policies
- Network discovery (mDNS) for miners
