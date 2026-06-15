---
title: "Accot-Zhai Steering Law (1997/2007) - Constrained Path Navigation Model"
source: https://en.wikipedia.org/wiki/Accot%E2%80%93Zhai_steering_law
type: article
tags: [steering-law, fitts-law, constrained-path, slider-track, drag-performance, academic]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "Steering law predicts constrained path navigation time as T = a + b*(A/W) where track width W is the primary design lever -- doubling width halves the constrained component of interaction time."
---

# Accot-Zhai Steering Law (1997/2007) - Constrained Path Navigation Model

## Key Findings

- Slider drag traversal time follows T = a + b*(A/W) where W is track width -- doubling width halves the constrained component of interaction time
- Instantaneous drag speed is proportional to available path width: ds/dT = W(s)/b, meaning narrow tracks force slower precise movement
- The law is mathematically derived from Fitts' Law by modeling constrained paths as infinite sequences of point targets
- Variable-width paths (non-uniform slider tracks) can be modeled via the integral form, enabling prediction for non-linear scale sliders
- Track width is the primary design lever for drag performance -- a multi-thumb slider's interactive hit zone width directly determines manipulation speed

## Content

The steering law predicts time to navigate through constrained 2D paths (tunnels), directly applicable to slider track interaction:

General form: T = a + b * integral_C (ds/W(s))
Simplified (constant width): T = a + b*(A/W)

Key insight: instantaneous speed ds/dT = W(s)/b -- user speed is proportional to path width. Wider tracks permit faster navigation.

Derived from Fitts' Law via integral calculus: model a tunnel as N sequential goals at infinitesimal distances, apply Fitts' law to each, take limit as N approaches infinity. This mathematical derivation from first principles demonstrates theoretical grounding.

For multi-thumb sliders, the steering law predicts that: (1) Track width directly determines maximum drag speed; (2) Narrower slider tracks exponentially increase manipulation time; (3) Performance degrades predictably as track constraints tighten. The relationship T = a + b*(A/W) means doubling track width halves the width-dependent component of traversal time.

Extended to 3D (Kattinakere 2007): T = a + b*sqrt[(A/W)^2 + (A/t)^2] for layered/above-surface interactions. Practically, the law informs optimal sizing of slider tracks, hover zones, and interactive hit areas for drag-based controls.
