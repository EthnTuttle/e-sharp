---
title: "egui Daemon Dashboard Architecture"
type: concept
tags: [egui, eframe, tokio, gui, architecture]
created: 2026-06-02
updated: 2026-06-02
confidence: high
sources:
  - 2026-06-02-egui-eframe-app-architecture
  - 2026-06-02-egui-daemon-manager-prior-art
---

# egui Daemon Dashboard Architecture

The canonical pattern for an egui application managing async daemon processes.

## App Structure

```rust
struct EhashGui {
    slots: [SlotState; 4],
    active_slot: usize,
    cmd_tx: std::sync::mpsc::Sender<SlotCommand>,
    event_rx: std::sync::mpsc::Receiver<SlotEvent>,
    ctx: egui::Context,  // cloned for background repaint triggers
}
```

Entry point: `eframe::run_native("ehash-gui", NativeOptions { .. }, Box::new(|cc| Ok(Box::new(EhashGui::new(cc)))))`.

## Tokio Integration

The GUI thread is synchronous; all daemon management runs on a background tokio runtime:

1. Spawn `tokio::runtime::Runtime` on a dedicated thread, hold `EnterGuard`
2. App struct holds `Sender<SlotCommand>` (to workers) and `Receiver<SlotEvent>` (from workers)
3. In the `ui()` method, poll `self.event_rx.try_recv()` non-blocking each frame
4. Workers call `ctx.request_repaint()` after sending events to wake the UI

Use `std::sync::mpsc` (not `tokio::sync::mpsc`) since the GUI thread is synchronous.

## Layout Pattern

```
+-- TopPanel (toolbar: slot selector tabs, global status) --+
|                                                           |
| +-- LeftPanel ---+ +-- CentralPanel ----------------+ |
| | Service list   | | Active service detail:         | |
| | - bitcoind [G] | |   Log viewer (ScrollArea)      | |
| | - pool [G]     | |   Stats / hashrate             | |
| | - jdc [Y]      | |   Start/Stop/Restart buttons   | |
| | - translator   | |                                 | |
| | - mint [G]     | |                                 | |
| | - mujina [R]   | |                                 | |
| +----------------+ +---------------------------------+ |
|                                                           |
+-- BottomPanel (status bar: slot summary, uptime) ---------+
```

Status indicators: `painter().circle_filled(center, 5.0, color)` where GREEN=running, YELLOW=starting, RED=stopped.

## Dockable Alternative (egui_dock)

For power users, `egui_dock` provides IDE-style dockable tabs:
- Implement `TabViewer` trait: one tab per service, drag-to-rearrange
- Programmatic splits: `tree.split_left(NodeIndex::root(), 0.3, vec![log_tab])`
- Layout persists via egui's Storage trait

## Worker-Channel Pattern (from dockeye)

```rust
enum SlotCommand {
    StartService { slot: usize, service: ServiceId },
    StopService { slot: usize, service: ServiceId },
    RestartSlot(usize),
    StopSlot(usize),
}

enum SlotEvent {
    ServiceStateChanged { slot: usize, service: ServiceId, state: ServiceState },
    LogLine { slot: usize, service: ServiceId, line: String },
    SlotReady(usize),
    Error { slot: usize, msg: String },
}
```

## Persistence Split

- **egui Storage** (RON, automatic): window positions, panel sizes, collapse state, dock layout
- **Custom JSON** (separate file): slot definitions, connection profiles, port assignments, last-known state

## Refiner's Fire: Loosely Coupled Wallet UI Crate

The wallet/forge visualization ("Refiner's Fire") is extracted as a separate library crate with a data-in/events-out boundary. Hashboard hosts it but does not own it — the same crate will eventually embed in a standalone mobile app. The interface: wallet state struct in, renders into any `egui::Ui`, emits melt-request events out. Knows nothing about Iroh, daemons, or data fetching. (See: `raw/notes/2026-06-12-ll-refiners-fire-gui-design.md`, Lesson 3)

## See Also

- [[rust-process-supervision]] -- process spawning and supervision layer
- [[multi-slot-orchestration]] -- port allocation and data isolation per slot
- [[remote-connectivity-options]] -- SSH vs Iroh for reaching remote hosts
- [[json-state-persistence]] -- state file format and atomic writes
- [[tranche-configuration-ui-patterns]] -- UI/UX patterns for difficulty-tranche keyset configuration
- [[tranche-configuration-mobile-patterns]] -- mobile-specific tranche configuration patterns
