---
title: "egui Response Struct - Interaction State Machine (emilk/egui response.rs)"
source: https://github.com/emilk/egui/blob/master/crates/egui/src/response.rs
type: article
tags: [egui, response, interaction, drag, state-machine, technical]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "Complete interaction state machine for custom widgets: drag_started/dragged/drag_stopped lifecycle, interact_pointer_pos() for coordinate mapping, mark_changed() for value signaling."
---

# egui Response Struct - Interaction State Machine (emilk/egui response.rs)

## Key Findings

- drag_started/dragged/drag_stopped form a three-state lifecycle for drag interaction handling
- interact_pointer_pos() is the primary method for getting pointer coordinates during active interaction
- mark_changed() must be called by widgets to signal value changes to parent UI code
- drag_delta() provides frame-to-frame movement while total_drag_delta() gives cumulative displacement
- Response.interact(sense) allows adding sensing capabilities after initial allocation

## Content

The Response struct provides the complete interaction state machine for custom widgets:

Click: clicked() returns true if clicked this frame via mouse/touch/keyboard. clicked_by(button) detects specific mouse button.

Drag lifecycle: drag_started() true only on first drag frame; dragged() true while actively dragging; drag_stopped() true when released; drag_delta() gives Vec2 movement since last frame; total_drag_delta() gives Option<Vec2> from start.

Hover/Focus: hovered() true if pointer hovers or widget clicked; has_focus() for keyboard focus; contains_pointer() true even if other widgets are being dragged.

Position: interact_pointer_pos() -> Option<Pos2> gives pointer position during click or drag - critical for mapping screen coords to values.

Data tracking: changed() indicates underlying data modified; mark_changed() signals content changes to consumers.

Extension: interact(sense) retroactively adds sensing capabilities post-creation.

The Flags bitset tracks twelve boolean states for frame-accurate interaction detection. This forms the foundation for all custom widget interaction handling - widgets inspect Response fields to determine what happened this frame and update their state accordingly.
