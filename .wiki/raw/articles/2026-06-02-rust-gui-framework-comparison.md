---
title: "Rust GUI Framework Comparison for Daemon Dashboard"
source: https://github.com/emilk/egui + https://github.com/iced-rs/iced + https://github.com/DioxusLabs/dioxus + https://github.com/tauri-apps/tauri + https://slint.dev/ + https://htmx.org/essays/a-real-world-react-to-htmx-port/
type: article
tags: [gui, egui, iced, dioxus, tauri, slint, htmx, comparison, rust]
ingested: 2026-06-02
quality: 4
summary: "Comparison of egui, iced, Dioxus, Tauri, Slint, and axum+htmx for a daemon management dashboard. egui wins on iteration speed; web UI wins on remote access."
---

# Rust GUI Framework Comparison for Daemon Dashboard

## Use Case Requirements

- Process management dashboard with real-time logs
- Status indicators (green/red/yellow dots)
- Start/stop controls for multiple daemons
- Connection to remote hosts (SSH or Iroh)
- Up to 4 concurrent "slots" with parallel stacks
- JSON persistence for restarts

## egui (v0.34.3, May 2026) -- 29.3k stars

**Strengths:**
- Immediate mode: fast iteration, simple state model, no message passing required
- Context is Send+Sync+Clone -- easy async integration
- Rich ecosystem: egui_dock (tabs), egui_logger, egui_tracing, egui_plot
- 1-2ms/frame CPU cost; only repaints on interaction (low idle CPU)
- Chipmunk Log Viewer rewrote frontend to egui (May 2026) -- validates log viewing use case
- Multi-window support via native viewports

**Weaknesses:**
- "Large UI in scroll area can be slow" -- documented limitation affecting log viewers
- Not native look-and-feel (custom rendering)
- Text rendering less polished than native
- Not "production ready" per some assessments (LogRocket rates it experimental)

**Best for**: Developer-facing tools, rapid prototyping, single-user dashboards

## iced (v0.14.0, Dec 2025) -- 30.6k stars

**Strengths:**
- Elm Architecture (state/messages/view/update) -- enforced separation
- First-class async via futures -- natural for daemon communication
- Dual renderer: wgpu + tiny-skia software fallback
- Used in production: sniffnet (37K stars), halloy (4K stars)

**Weaknesses:**
- Explicitly "experimental software" -- API evolves with breaking changes
- More boilerplate than egui
- Steeper learning curve (Elm model unfamiliar to most Rust devs)

**Best for**: Complex stateful apps where architectural discipline matters

## Dioxus (v0.7.9, May 2026) -- 36.2k stars

**Strengths:**
- React-inspired signals-based reactivity
- Subsecond Rust hot-patching for fast dev iteration
- Built-in fullstack (Axum backend, WebSocket/SSE)
- Desktop via webview (stable) or WGPU (experimental)
- Same codebase for desktop AND web (remote access "for free")
- Portable binaries under 3MB

**Weaknesses:**
- Smaller component ecosystem
- Desktop rendering via webview adds Electron-like overhead
- WGPU native renderer still experimental

**Best for**: Hybrid desktop+web from single codebase

## Tauri (v2.11.2, May 2026) -- Extremely active

**Strengths:**
- Rust backend + system webview (no bundled Chromium)
- Built-in: bundler, self-updater, system tray, notifications
- Frontend in any web framework (React, Svelte, Vue, htmx)
- Cross-platform: Windows, macOS, Linux, iOS, Android
- System tray ideal for background daemon monitoring

**Weaknesses:**
- Two-language split (Rust + JS/TS)
- Webview rendering inconsistencies across platforms
- Heavier development setup

**Best for**: Production desktop apps that need rich web-tech UI

## Slint

**Strengths:**
- Declarative DSL, Material 3 components, Figma pipeline
- Sub-300KiB RAM (embedded-optimized)
- Native look on supported platforms

**Weaknesses:**
- GPL for open-source, commercial license needed otherwise
- Less flexible for dynamic UIs
- Embedded focus doesn't match this use case

## Web UI: axum + htmx

**Strengths:**
- Remote access inherent -- no extra work for multi-host monitoring
- Battle-tested patterns for real-time (SSE/WebSocket)
- No desktop binary distribution needed
- 67% less code than equivalent React (htmx port case study)
- 96% fewer dependencies

**Weaknesses:**
- Requires running a server (even locally)
- Less responsive than native for rapid interactions
- No offline capability without extra work

**Best for**: Multi-user, multi-host monitoring; accessible from anywhere

## Recommendation Ranking (for ehash daemon dashboard)

1. **egui** -- fastest to prototype, proven for dev tools, direct Rust state access, good enough for internal tooling. Log performance solvable with virtualized scrolling. Matches the project's Rust-only philosophy.
2. **axum + htmx** -- if remote access from any browser matters more than desktop UX. Dramatically simpler for multi-host scenarios.
3. **Dioxus fullstack** -- if you want both desktop app AND web dashboard from same code.
4. **Tauri** -- if desktop polish + web UI flexibility needed, but heavier setup.
5. **iced** -- best architecture for complex state, but "experimental" and more boilerplate.
6. **Slint** -- wrong fit (embedded focus, licensing friction).
