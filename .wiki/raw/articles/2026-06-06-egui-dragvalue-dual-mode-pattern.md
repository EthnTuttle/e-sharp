---
title: "egui DragValue: Dual-Mode State Machine Pattern for Interactive Controls"
source: https://github.com/emilk/egui/blob/master/crates/egui/src/widgets/drag_value.rs
type: article
tags: [egui, drag-value, state-machine, dual-mode, custom-formatter, atom-system]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "Canonical pattern for interactive numeric controls: dual-mode state machine (drag vs text-edit) sharing single widget ID, full-precision memory storage, Atom composable layout, custom_formatter/parser extension points."
---

# egui DragValue: Dual-Mode State Machine Pattern for Interactive Controls

## Key Findings

- Dual-mode state machine (drag vs text-edit) sharing a single widget ID is the canonical pattern for building interactive numeric controls in egui
- Full-precision value stored in memory while displaying rounded values prevents accumulated rounding errors during continuous drag
- Atom system enables composable prefix/suffix layout without custom geometry calculations - new in egui 0.32+
- custom_formatter and custom_parser callbacks provide extension points for domain-specific value display (e.g., hashrate units, difficulty notation)
- Sense::click_and_drag() introduces latency as egui must distinguish click initiation from drag start before responding

## Content

DragValue employs dual-mode interaction determined by keyboard focus: is_kb_editing = ui.memory(|mem| mem.has_focus(id)). When focused via keyboard, renders as editable TextEdit; otherwise displays as draggable Button.

Drag Interaction Mechanics: delta_points = mdelta.x - mdelta.y (increases right and up). Stores full-precision value in memory while displaying rounded values. Uses emath::smart_aim::best_in_range_f64() to snap to perceptually nice values. Shift modifier reduces speed by 10x for fine control.

The widget uses Sense::click_and_drag() to capture both interactions: response.clicked() triggers text edit mode and selects all text; response.dragged() enables continuous value updates; response.changed() marks widget as modified.

Atom/Layout Pattern: atoms.extend_left(prefix.into_atoms()); atoms.extend_right(suffix.into_atoms()); During render, maps over atoms replacing value atom with formatted RichText, preserving prefix/suffix positioning.

Key Architectural Insights: (1) Unified ID with mode switching - single widget ID handles both button and text-edit states via focus rather than separate instances; (2) Memory slots for temporary data persist across frames only for active widget; (3) custom_formatter and custom_parser replace entire numeric pipeline without modifying core logic; (4) Shift-drag for precision is built into the delta calculation layer.
