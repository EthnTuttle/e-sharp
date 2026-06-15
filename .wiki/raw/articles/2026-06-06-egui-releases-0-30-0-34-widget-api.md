---
title: "egui Releases 0.30-0.34: Custom Widget API Evolution (2025-2026)"
source: https://github.com/emilk/egui/releases
type: article
tags: [egui, releases, API-evolution, atom-layout, plugin, breaking-changes]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "egui 0.30-0.34 API evolution: per-widget styling (0.34), AtomLayout composable building blocks (0.32), Plugin trait for widget inspection (0.33), StrokeKind breaking change (0.31)."
---

# egui Releases 0.30-0.34: Custom Widget API Evolution (2025-2026)

## Key Findings

- egui 0.34 (March 2026) introduces per-widget styling and Atom system for composable widget internals, directly enabling custom slider/control development
- The AtomLayout system (0.32) provides composable building blocks that dramatically simplify custom widget layout mathematics
- Plugin trait (0.33) enables widget inspection tooling and hook-based input/output processing for advanced custom widget ecosystems
- StrokeKind requirement in 0.31 is a breaking change requiring all custom widget Painter::rect calls to specify stroke positioning
- Response::interact (0.30) allows pre-construction interaction queries, enabling conditional rendering based on interaction state

## Content

Key API changes affecting custom widget development across egui 0.30-0.34:

0.34.0 (March 2026) - 'More Ui, less Context': Per-widget style capability enables applying custom styling directly to individual widgets. Atom prefix/suffix support added to DragValue and TextEdit. Response::parent_id added for querying widget hierarchy. Ui now derefs to Context (ui.input() instead of ui.ctx().input()). Panel unification replaces SidePanel/TopBottomPanel.

0.33.0 (October 2025): Plugin trait introduced (egui::Plugin) replacing Context::on_begin_pass/end_pass. Plugin::on_widget_under_pointer facilitates building widget inspector tools. Ui::take_available_space() helper added. Memory::move_focus for focus management.

0.32.0 (2025): AtomLayout provides composable building blocks for widget internals. IntoAtoms trait supports flexible text and image combinations. Response::intrinsic_size reports unwrapped dimensions. Example demonstrates minimal button implementation using AtomLayout reducing layout math significantly. Ui::place added for widget placement without cursor updates.

0.31.0: CornerRadius replaces Rounding using u8 values. StrokeKind parameter required for rectangle painting (Inside/Outside/Centered). Tessellator improvements for fewer vertices.

0.30.0: Response::interact enables querying interaction states before widget construction via Context::read_response. UiBuilder::layer_id provides explicit layer assignment. Layer transform support for coordinate transformations.
