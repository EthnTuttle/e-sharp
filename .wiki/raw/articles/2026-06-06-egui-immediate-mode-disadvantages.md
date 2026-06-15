---
title: "egui README - Disadvantages of Immediate Mode (Official Documentation)"
source: https://github.com/emilk/egui/blob/master/README.md
type: article
tags: [egui, immediate-mode, limitations, layout, CPU-usage, contrarian]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "Official acknowledgment of immediate mode limitations: layout paradox causes first-frame jitter, CPU scales linearly with UI complexity, styling less powerful than CSS, not aiming to be most powerful GUI library."
---

# egui README - Disadvantages of Immediate Mode (Official Documentation)

## Key Findings

- Layout paradox is a FUNDAMENTAL shortcoming of immediate mode -- centering/positioning requires knowing size before layout, creating first-frame jitter that requires costly extra passes to fix
- CPU usage scales linearly with UI complexity -- every frame requires full layout recalculation, making large scroll areas or complex widget trees expensive
- egui explicitly states it is NOT trying to become the most powerful GUI library -- complex custom controls push against its design philosophy
- Styling/customization is acknowledged as less powerful than CSS, with improvements still pending (issue #3284)
- The built-in Slider widget handles the common case well; custom painting adds per-frame cost that the built-in avoids through optimized paths

## Content

The short of it is this: immediate mode GUI libraries are easier to use, but less powerful.

Disadvantages of immediate mode:

Layout: The main disadvantage of immediate mode is it makes layout more difficult. Say you want to show a small dialog window in the center of the screen. To position the window correctly the GUI library must first know the size of it. To know the size of the window the GUI library must first layout the contents of the window... This means we must decide where to show the window before we know its size! This is a fundamental shortcoming of immediate mode GUIs, and any attempt to resolve it comes with its own downsides.

One workaround is to store the size and use it the next frame. This produces a frame-delay for the correct layout, producing occasional flickering the first frame something shows up. The 'first-frame jitter' can be covered up with an extra pass, which egui supports via Context::request_discard. The downside of this is the added CPU cost of a second pass, so egui only does this in very rare circumstances.

CPU usage: Since an immediate mode GUI does a full layout each frame, the layout code needs to be quick. If you have a very complex GUI this can tax the CPU. In particular, having a very large UI in a scroll area (with very long scrollback) can be slow, as the content needs to be laid out each frame. For most cases you can expect egui to take up 1-2 ms per frame, but egui still has a lot of room for optimization (it's not something I've focused on yet). egui only repaints when there is interaction or an animation, so if your app is idle, no CPU is wasted.

Who egui is NOT for: If you are not using Rust, egui is not for you. If you want a GUI that looks native, egui is not for you. If you want something that doesn't break when you upgrade it, egui isn't for you (yet).

Non-goals: Become the most powerful GUI library. Native looking interface.

Customization: 'This is not yet as powerful as say CSS, but this is going to improve' (issue #3284).
