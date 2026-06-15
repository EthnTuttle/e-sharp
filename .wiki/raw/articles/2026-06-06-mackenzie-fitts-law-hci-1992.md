---
title: "MacKenzie (1992): Movement Time Prediction in Human-Computer Interfaces"
source: https://www.yorku.ca/mack/GI92.html
type: article
tags: [fitts-law, HCI, pointing, dragging, slider-design, academic]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "Landmark Fitts' Law paper for HCI showing dragging operates at 4.0 bits/s vs 6.0 bits/s for pointing (33% bandwidth reduction), with crossover at 2.72cm below which drag outperforms point-select."
---

# MacKenzie (1992): Movement Time Prediction in Human-Computer Interfaces

## Key Findings

- Dragging operates at 4.0 bits/s bandwidth vs 6.0 bits/s for pointing -- a 33% reduction in information throughput during continuous drag
- The Shannon formulation ID = log2(A/W + 1) is recommended for modeling slider target acquisition, ensuring mathematically valid difficulty indices
- Crossover at 2.72cm: below this distance, continuous drag outperforms point-select, favoring slider adjustments for fine-tuning
- Slider thumb size directly determines the W parameter in Fitts' equation -- larger thumbs reduce index of difficulty and predicted movement time
- Error rate normalization via effective target width (We) enables valid comparison of different slider implementation performance

## Content

MacKenzie's landmark 1992 paper applies Fitts' Law to HCI, providing separate empirical models for pointing and dragging:

Pointing model: MT = 230 + 166 x ID (6.0 bits/s bandwidth)
Dragging model: MT = 135 + 249 x ID (4.0 bits/s bandwidth)

The Shannon formulation is advocated: ID = log2(A/W + 1), ensuring positive difficulty ratings. Dragging exhibits 33% lower information processing rates than pointing. However, due to lower intercept values, drag operations can outperform point-select for short distances.

Critical crossover finding: at 2.72cm movement amplitude, point-select becomes faster than stroke-through dragging. Below this threshold, continuous drag is superior.

For slider controls, this means: (1) Drag bandwidth is inherently limited to ~4 bits/s vs 6 bits/s for discrete clicks; (2) Slider thumb targets should be sized using W in the Fitts equation -- larger thumbs reduce ID and thus movement time; (3) Short-range adjustments (< 2.72cm) favor drag semantics over click-to-position; (4) The model MT = a + b*log2(A/W+1) can predict slider acquisition time given thumb size W and travel distance A.

Error rate normalization using z-score adjustment of effective target width enables valid cross-study comparison of slider interaction performance.
