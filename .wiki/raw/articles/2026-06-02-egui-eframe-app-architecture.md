---
title: "egui/eframe App Architecture and Async Integration"
source: https://docs.rs/eframe/latest/eframe/ + https://github.com/emilk/egui/discussions/521
type: article
tags: [egui, eframe, tokio, async, gui, rust]
ingested: 2026-06-02
quality: 5
summary: "Core eframe App trait pattern, panel system, and the canonical tokio integration pattern for running async background tasks alongside the egui render loop."
---

# egui/eframe App Architecture and Async Integration

## eframe App Trait

The `App` trait is the entry point for all eframe applications:

- **Required**: `ui(&mut self, ui: &mut Ui, frame: &mut Frame)` called each repaint cycle
- **Optional**: `logic()` (pre-UI logic, no painting), `save()` (persistence on shutdown + periodic intervals), `auto_save_interval()`, `on_exit()`, `raw_input_hook()`, `persist_egui_memory()`
- Entry point: `eframe::run_native("Title", NativeOptions { viewport, renderer, .. }, Box::new(|cc| Ok(Box::new(MyApp::new(cc)))))`
- `NativeOptions` supports viewport configuration (window size, decorations), renderer selection (wgpu or glow), and persistence path customization

## Persistence via Storage Trait

- Uses RON serialization via the `Storage` trait with `get_value(key)` / `set_value(key, value)`
- On native it writes to a configurable path (`~/.local/share/APP_ID/app.ron` on Linux)
- Requires the `"persistence"` feature flag
- Apps persist custom data via `App::save(&self, storage: &mut dyn Storage)` callback
- The `APP_KEY` convention: store entire app state under a single key, deserialized on startup via `CreationContext::storage`
- egui automatically persists its own Memory (window positions, panel sizes, collapsing headers)

## Panel System

- `Panel::left(id)`, `Panel::right(id)`, `Panel::top(id)`, `Panel::bottom(id)` factory methods
- Configuration: `default_size()`, `min_size()`, `max_size()`, `exact_size()`, `resizable()`, `show_separator_line()`
- Ordering rule: first panel added is outermost, last innermost. `CentralPanel` must always be added last
- Collapsible animations via `show_collapsible()` and `show_switched()`
- `ScrollArea::vertical().show()` for scrollable regions (log viewers)

## Context Threading Model

- `Context` is **Send + Sync + Clone** with interior mutability via `RwLock`
- All methods take `&self` and use closure-based access
- Can clone the context and call `request_repaint()` from any thread -- critical for async integration

## Tokio Integration (Canonical Pattern)

From egui discussion #521 and parasyte/egui-tokio-example:

1. Create `tokio::runtime::Runtime` on a background thread with `rt.block_on(async { loop { sleep(...).await } })`
2. Hold an `_enter` guard so `tokio::spawn()` works from the main thread
3. Communication: `std::sync::mpsc` channels (NOT `tokio::sync::mpsc`) since UI thread is synchronous
4. In `ui()` method, poll with `self.rx.try_recv()` -- non-blocking check each frame
5. After spawning async work, call `ctx.request_repaint()` to wake UI thread

### Key Pitfalls
- Never use `tokio::sync::Mutex` in sync code paths; use standard `Arc<Mutex<T>>` or prefer channels
- Without `ctx.request_repaint()`, updates only appear when user moves mouse
- `arcswap` crate as lock-free alternative for shared state

## Status Indicators

- `painter().circle_filled(center, 5.0, Color32::GREEN)` for running
- `RichText::new("text").color(Color32::RED)` for styled text
- `ProgressBar::new(0.65).fill(Color32::GREEN).animate(true).show_percentage()`

## egui_dock (Dockable Tabs)

- IDE-style dockable/tabbable panels with drag-and-drop
- Implement `TabViewer` trait with `title()` and `ui()` methods
- `DockArea::new(&mut dock_state).show_inside(ui, &mut my_tab_viewer)`
- Programmatic layout: `tree.split_left(NodeIndex::root(), 0.3, vec![tab])`
