---
title: "Multi-Thumb Slider Motor Performance and Accessibility"
type: concept
tags: [fitts-law, steering-law, multi-thumb, slider, accessibility, motor-performance, ux, ehash-gui]
volatility: warm
created: 2026-06-06
updated: 2026-06-06
confidence: high
sources:
  - 2026-06-06-mackenzie-fitts-law-hci-1992
  - 2026-06-06-accot-zhai-steering-law
  - 2026-06-06-multi-thumb-slider-patterns
  - 2026-06-06-egui-slider-widget-source
summary: "Motor-performance models (Fitts' Law, Accot-Zhai steering law) applied to multi-thumb slider design. Quantitative guidance on thumb sizing, track width, drag bandwidth limits, and accessibility patterns (ARIA, keyboard nav, touch targets) for custom egui range controls."
---

# Multi-Thumb Slider Motor Performance and Accessibility

> Multi-thumb sliders for tranche boundary configuration must be designed with quantitative motor-performance models. Fitts' Law sizes the thumb targets, the steering law constrains track width for drag speed, and ARIA patterns ensure keyboard and screen-reader accessibility.

## Fitts' Law for Thumb Target Sizing

MacKenzie (1992) provides the foundational model for slider target acquisition:

```
MT = a + b * log2(A/W + 1)    (Shannon formulation)
```

Where:
- **MT** = movement time (ms)
- **A** = amplitude (distance to target)
- **W** = target width (thumb size)
- **a, b** = empirically determined constants

### Dragging vs Pointing

| Mode | Model | Bandwidth |
|------|-------|-----------|
| Pointing | MT = 230 + 166 * ID | 6.0 bits/s |
| Dragging | MT = 135 + 249 * ID | 4.0 bits/s |

Dragging operates at **33% lower information throughput** than pointing. However, due to lower intercept (135 vs 230), drag outperforms point-select for short distances.

**Crossover point: 2.72cm** -- below this distance, continuous drag is faster than click-to-position. This favors slider-style controls for fine adjustments within a constrained range.

### Thumb Sizing Guidance

Thumb size (W) directly determines the Index of Difficulty:
- Larger thumbs reduce ID and predicted movement time
- W3C ARIA minimum: **44px touch target**
- For mouse: 16-24px minimum, 20px recommended for comfort
- For touch: 44-48px minimum, scaled for finger occlusion

### Error Rate Normalization

Use effective target width (We) via z-score adjustment to compare slider implementations across studies:
```
We = 4.133 * SD_endpoints
```

## Accot-Zhai Steering Law for Track Width

The steering law predicts constrained-path navigation time:

```
T = a + b * (A / W)
```

Where W is the track (path) width. Key insight: **instantaneous drag speed is proportional to path width**:
```
ds/dT = W(s) / b
```

### Practical Implications

1. **Doubling track width halves the width-dependent component of traversal time**
2. Narrow slider tracks force slower, more precise movement
3. For multi-thumb sliders, the interactive hit zone around each thumb determines manipulation speed
4. Variable-width paths (non-uniform tracks) can be modeled via the integral form

### Design Recommendations

| Track height | Drag speed impact | Use case |
|-------------|-------------------|----------|
| 4-8px | Slowest, most precise | Fine parameter tuning |
| 12-16px | Balanced | Desktop range sliders |
| 20-32px | Fast, less precise | Touch interfaces |
| 44px+ | Maximum speed | Mobile thumb-operated |

## Multi-Thumb Coordination

### W3C ARIA Multi-Thumb Pattern

Requirements for accessible multi-thumb sliders:
- Each thumb maintains constant tab order even when visual positions swap
- Thumbs can have dependent constraints (one limits the other) or operate independently
- `aria-valuemin`, `aria-valuemax`, `aria-valuenow` per thumb
- `aria-label` distinguishing each thumb's purpose (e.g., "Lower difficulty bound", "Upper difficulty bound")

### Collision and Overlap Prevention

| Strategy | Library | Behavior |
|----------|---------|----------|
| `margin` | noUiSlider | Minimum distance between handles |
| `pushable` | rc-slider | Handles push adjacent handles when colliding |
| `allowCross: false` | rc-slider | Prevents handles from crossing each other |
| Min distance enforcement | Material UI | onChange handler rejects invalid positions |

For tranche boundaries: `allowCross: false` + minimum segment width enforced in the value-mapping layer.

### Visual Differentiation

- Opposing arrow designs on handles distinguish dual-thumb interfaces (Baymard)
- Colored segments between thumbs (noUiSlider `connect` property)
- Labels above/beside thumbs to avoid finger occlusion (NNG)

## Keyboard Navigation

Essential for accessibility and power-user workflows:

```
Tab/Shift+Tab     -> Move focus between thumbs
Arrow Left/Right  -> Decrease/increase value by step
Page Up/Down      -> Large step (10x normal)
Home/End          -> Jump to min/max
```

egui provides `ui.input()` for arrow key events and `Memory::move_focus` (0.33+) for focus management between thumbs.

## Touch and Mobile Considerations

- **50%+ of users misinterpret dual-point range sliders** (Baymard) -- always pair with text input
- Motor precision difficulty compounds on touch interfaces (NNG)
- Increase thumb hit targets to 44px minimum (W3C)
- Add "snap to nearest valid value" for imprecise touch input
- Consider replacing slider with numeric stepper on very small screens
- `onChangeComplete` (only on release) preferred over continuous onChange to avoid jitter

## Usability Research Summary

| Finding | Source | Implication |
|---------|--------|-------------|
| 50%+ misinterpret dual-point sliders | Baymard | Always provide text input fallback |
| 83% incorrectly use linear scales | Baymard | Non-linear mandatory for clustered data |
| Sliders inappropriate for exact values | NNG | Text field pairing is non-optional |
| Live-updating results improve exploration | Baymard | 250-500ms feedback latency target |
| Dense ranges compound usability | NNG | Limit to 4-7 thumbs maximum |

## See Also

- [[egui-custom-widget-interaction-model]] -- Response drag lifecycle used for thumb interaction
- [[egui-custom-slider-rendering-and-layout]] -- rendering thumbs and segments
- [[non-linear-slider-value-mapping]] -- perceptual correctness of the value axis
- [[tranche-configuration-ui-patterns]] -- application: how these constraints shaped the tranche UI design
- [[tranche-configuration-mobile-patterns]] -- mobile-specific adaptations

## Sources

- [MacKenzie Fitts' Law HCI (1992)](../../../raw/articles/2026-06-06-mackenzie-fitts-law-hci-1992.md)
- [Accot-Zhai Steering Law](../../../raw/articles/2026-06-06-accot-zhai-steering-law.md)
- [Multi-thumb slider patterns (W3C + libraries)](../../../raw/articles/2026-06-06-multi-thumb-slider-patterns.md)
- [egui Slider source](../../../raw/articles/2026-06-06-egui-slider-widget-source.md)
