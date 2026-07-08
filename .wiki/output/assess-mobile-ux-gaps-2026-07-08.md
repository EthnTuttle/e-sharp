---
title: "Assessment: Mobile Wallet UX Gap Analysis"
type: assessment
date: 2026-07-08
tags: [assessment, mobile, ux, wallet, gap-analysis, android, mvp]
sources: [spec-mobile-wallet-ux-mvp-2026-07-08.md, session-codebase-audit-2026-07-08]
summary: "Gap analysis of Android mobile app against MVP UX spec. 8 high-priority gaps, 7 partial implementations, 6 compliant items. Covers onboarding, wallet tranche lifecycle, fleet monitoring, and settings."
---

# Assessment: Mobile Wallet UX Gap Analysis

> Audited 2026-07-08 against [spec-mobile-wallet-ux-mvp-2026-07-08.md](spec-mobile-wallet-ux-mvp-2026-07-08.md). Methodology: parallel agent-driven code review of all Android Kotlin UI files, Rust mobile core, and string resources.

## Executive Summary

The Android app has solid infrastructure (QR scanning, Iroh pairing, miner probing, melt flow, 4-state keyset model) but the UX layer doesn't match the MVP spec derived from user story interviews. The primary gaps are: missing mint confirmation step, wrong post-pairing landing screen, vertical list instead of carousel for tranches, absent QR-to-melt wiring, no user-assigned miner labels, and no earning-silence detection.

**Compliance: 6 complete / 7 partial / 8 missing** out of 21 spec requirements.

---

## Onboarding Flow

### ✓ Compliant

| # | Requirement | Evidence |
|---|---|---|
| O1 | "Connect to Mint" label | strings.xml line 78, 237 |
| O2 | QR scan + manual paste input | PairingScreen.kt: scanner route + manual entry |

### ⚠ Partial

| # | Requirement | Current State | Gap |
|---|---|---|---|
| O3 | Persistent backup nudge | `OutlinedButton("Backup Mnemonic")` on WalletScreen | No persistent badge; no tracking of completion state; not always-visible |

### ✗ Missing

| # | Requirement | Impact | Implementation Notes |
|---|---|---|---|
| O4 | Mint info confirmation screen | User connects blindly — no trust signal | Add `PairingState.ConfirmingMint`; call `mintHealthCheck()` after QR parse; display mint name/status/terms |
| O5 | Post-pairing lands on Wallet view | User sees Dashboard first, must navigate to wallet | EhashApp.kt line 207: change `navController.navigate("dashboard")` → `"wallet"` |
| O6 | "Add miners" indicator on Wallet view | No prompt to set up miners from wallet | Add conditional card/banner when fleet is empty |

---

## Wallet / Tranche Lifecycle

### ✓ Compliant

| # | Requirement | Evidence |
|---|---|---|
| W1 | Partial melt (amount selection) | MeltScreen.kt: Slider + OutlinedTextField, coerced to [0, maxMeltable] |
| W2 | Four-state color badges | KeysetStateBadge: Green/Yellow/Blue/Grey for Active/Calculating/Melting/Expired |

### ⚠ Partial

| # | Requirement | Current State | Gap |
|---|---|---|---|
| W3 | Block countdown | `computeMeltingAlerts()` calculates blocks→time; shows "2d", "5h" | Block height stored in ViewModel but never rendered to user; no "Block #N" display |
| W4 | State-specific card content | Badge colors correct | No expanded content per state (melt CTA, decay visual, lost-amount display) |

### ✗ Missing

| # | Requirement | Impact | Implementation Notes |
|---|---|---|---|
| W5 | Carousel / HorizontalPager | Core UX pattern not implemented; tranches in vertical LazyColumn | Replace `LazyColumn { items(balance.tranches) }` with `HorizontalPager`; add page indicator dots |
| W6 | Default to active keyset | No sort/priority logic; arbitrary API order | Sort tranches: Active first; set pager initial page to index 0 |
| W7 | Visual decay animation | No urgency signal as expiry approaches | Animate card opacity/saturation based on `blocksRemaining / totalWindow` ratio |
| W8 | QR scan in melt flow | QrScannerScreen exists but not wired to MeltScreen | Add scan button in EnterDestinationStep; wire scanner callback to autofill |
| W9 | "Melt All" button | Only per-tranche "Melt" buttons | Add prominent "Melt All" on carousel card for meltable state |
| W10 | Expired: show loss + purge + thank-you | Grey badge only | Add lost-sats calculation, "Remove" button, cheeky message |
| W11 | Mempool.space block validation | No external block source | Add spot-check on mint block-change events; cache result; rate-limit |

---

## Fleet Monitoring

### ✓ Compliant

| # | Requirement | Evidence |
|---|---|---|
| F1 | Compact fleet list | DeviceCard with hostname, hashrate, status badge |
| F2 | Manual IP entry (primary) | ManualIpDialog + FAB in DeviceListScreen |
| F3 | Configure stratum endpoint | ConfigurationSection in BitaxeDetailScreen; editable URL/port/user |

### ⚠ Partial

| # | Requirement | Current State | Gap |
|---|---|---|---|
| F4 | Tap to drill-down | Works from DashboardScreen (LocalMinerCard.onClick) | DeviceListScreen cards have NO onClick — primary fleet view is non-interactive |
| F5 | Remote restart | Restart API implemented in BitaxeApiClient | Only triggered via "Save & Restart"; no standalone restart button |
| F6 | Miner-agnostic design | Bitaxe-specific naming and API | Tightly coupled; expansion requires interface extraction (acceptable for MVP) |

### ✗ Missing

| # | Requirement | Impact | Implementation Notes |
|---|---|---|---|
| F7 | User-assigned persisted labels | Can't identify miners by human name | Add `label: String?` to BitaxeDevice; update DeviceStore serialization; add edit UI |
| F8 | Connection status focused detail | Detail view prioritizes hashrate/temp over connectivity | Restructure BitaxeDetailScreen: connection status section at top, stats below |
| F9 | 5-minute earning silence warning | Misconfigured miners go undetected | Track `addedTimestamp`; cross-reference wallet balance delta; show banner after 5min |

---

## Settings & Configuration

### ✓ Compliant

| # | Requirement | Evidence |
|---|---|---|
| S1 | No push notifications | No FCM; in-app alerts only while app is open |
| S2 | Unreachable miners flagged immediately | DashboardScreen shows `isUnreachable` status |

### ⚠ Partial

| # | Requirement | Current State | Gap |
|---|---|---|---|
| S3 | Change mint (destructive wipe) | Single AlertDialog "Reset App"; clears all stores | Only 1 confirmation; labeled "Reset App" not "Change Mint"; spec requires multiple modals |
| S4 | Key backup (seed display) | 12-word grid + screenshot protection + 60s clipboard clear | No confirm-by-re-entry verification step; no backup-completed tracking |

### ✗ Missing

| # | Requirement | Impact | Implementation Notes |
|---|---|---|---|
| S5 | Config backup (export to file) | Device loss = fleet config lost forever | Add JSON export via ContentResolver/SAF; include device labels, settings |
| S6 | Miner relabel/remove in settings | Fleet management incomplete | Add swipe-to-delete or long-press menu on device cards; edit dialog for labels |
| S7 | Translator suggestion at fleet threshold | Users don't know when to scale up | Check fleet size; when >N, show card linking to ehash repo README |

---

## Priority Matrix

### P0 — Blocks core UX (spec-critical)

| Gap | Effort | Files |
|---|---|---|
| W5: Carousel tranche view | Medium | WalletScreen.kt |
| O4: Mint confirmation screen | Medium | PairingScreen.kt, PairingViewModel.kt |
| W8: QR scan in melt flow | Low | MeltScreen.kt |
| F7: User-assigned labels | Medium | BitaxeDevice.kt, DeviceStore.kt, DeviceListScreen.kt |
| S4: Seed re-entry confirmation | Medium | BackupScreen.kt |
| O5: Post-pairing → Wallet | Low | EhashApp.kt line 207 |

### P1 — Important for MVP quality

| Gap | Effort | Files |
|---|---|---|
| W7: Visual decay animation | Medium | WalletScreen.kt (TrancheCard) |
| W3: Block height display | Low | WalletScreen.kt, WalletViewModel.kt |
| F9: 5-min earning silence | High | DeviceListViewModel.kt, WalletViewModel.kt |
| W10: Expired state UX | Medium | WalletScreen.kt (TrancheCard) |
| S3: Multi-confirm mint change | Low | SettingsScreen.kt |
| F4: Drill-down from DeviceListScreen | Low | DeviceListScreen.kt |

### P2 — Polish / Future

| Gap | Effort | Files |
|---|---|---|
| W11: Mempool.space validation | Medium | WalletViewModel.kt, new API client |
| S5: Config export to file | Medium | New screen + ContentResolver |
| S7: Translator suggestion | Low | DeviceListViewModel.kt or SettingsScreen.kt |
| F5: Standalone restart button | Low | BitaxeDetailScreen.kt |
| F8: Connection-first detail layout | Medium | BitaxeDetailScreen.kt |
| W6: Sort tranches by state | Low | WalletViewModel.kt |
| O6: "Add miners" indicator on wallet | Low | WalletScreen.kt |

---

## Architecture Notes

**Key file locations:**

| Concern | Android (Kotlin/Compose) | Rust Core |
|---|---|---|
| Onboarding | `ui/pairing/PairingScreen.kt`, `PairingViewModel.kt` | `ehash-mobile-core/src/onboarding.rs` |
| Wallet | `ui/wallet/WalletScreen.kt`, `WalletViewModel.kt` | `ehash-mobile-core/src/wallet.rs` |
| Melt | `ui/wallet/MeltScreen.kt`, `MeltViewModel.kt` | `ehash-mobile-core/src/mint_connection.rs` |
| Fleet | `ui/devices/DeviceListScreen.kt`, `DeviceListViewModel.kt` | N/A (pure Kotlin/HTTP) |
| Miner detail | `ui/devices/BitaxeDetailScreen.kt`, `BitaxeDetailViewModel.kt` | N/A |
| Settings | `ui/settings/SettingsScreen.kt`, `SettingsViewModel.kt` | N/A |
| Navigation | `EhashApp.kt` | N/A |
| Persistence | `daemon/DaemonStore.kt`, `discovery/DeviceStore.kt`, `wallet/WalletStore.kt` | N/A |
| Strings | `res/values/strings.xml` | N/A |

**Data flow:**
- App ↔ Mint: Iroh P2P (via `EhashRustBridge` FFI calls to mobile-core)
- App ↔ Miners: LAN HTTP (Kotlin `BitaxeApiClient`, Ktor-based)
- Wallet state: Polled from mint via `getBalance()` every 10s
- Fleet state: Polled from miners via `/api/system/info` every 5s

---

## Recommendations

1. **Start with navigation + confirmation** (O4, O5) — these are the first-touch experience and set the tone.
2. **Carousel is the biggest single UX change** (W5) — all other wallet improvements (decay, block display, melt-all) build on top of it.
3. **Labels before 5-min warning** (F7 before F9) — labels are simpler and unlock the fleet management story; earning-silence requires cross-system correlation.
4. **Batch the low-effort wins** (O5, W3, F4, S3, O6) — navigation fix, block display, drill-down wiring, extra confirmation dialog, and wallet indicator are all under 50 lines each.
