---
title: "Non-Linear Slider Value Mapping"
type: concept
tags: [slider, value-mapping, logarithmic, weber-fechner, perception, non-linear, hashrate, ehash-gui]
volatility: warm
created: 2026-06-06
updated: 2026-06-06
confidence: high
sources:
  - 2026-06-06-weber-fechner-perceptual-slider-scales
  - 2026-06-06-egui-slider-widget-source
  - 2026-06-06-multi-thumb-slider-patterns
summary: "Perceptual and mathematical foundations for non-linear slider-to-value transforms. Weber-Fechner law justifies logarithmic mapping for hashrate/difficulty sliders spanning orders of magnitude. Covers implementation via normalized intermediary, snapping to discrete values, and domain-specific formatting."
---

# Non-Linear Slider Value Mapping

> Linear slider mapping is perceptually wrong for values spanning orders of magnitude. The Weber-Fechner law establishes that human perception follows a logarithmic function -- equal physical slider movements should produce equal proportional changes in the mapped value. For mining difficulty (2^10 to 2^40+), logarithmic mapping is mandatory.

## Weber-Fechner Law

The foundational psychophysical relationship:

```
p = alpha * ln(S / S0)
```

Perception (p) is proportional to the logarithm of stimulus intensity (S). The just-noticeable difference (JND) follows Weber's law: `dS_JND = k * S` -- humans detect proportional changes regardless of baseline magnitude.

**Practical consequence**: "If a stimulus varies as a geometric progression (multiplied by a fixed factor), the corresponding perception is altered in an arithmetic progression (constant additive amounts)."

Equal linear slider increments do NOT produce equal perceptual steps.

## Mapping Pipeline

egui Slider uses a three-stage pipeline that can be extended for non-linear transforms:

```
Screen position (pixels)
    -> remap_clamp(pos, position_range, 0.0..=1.0)   // NORMALIZED (linear in screen space)
    -> value_from_normalized(normalized, range, spec)  // DOMAIN VALUE (apply transform here)
```

### Linear (default)
```rust
fn value_from_normalized(n: f64, range: RangeInclusive<f64>) -> f64 {
    lerp(range, n)  // min + n * (max - min)
}
```

### Logarithmic (for hashrate/difficulty)
```rust
fn value_from_normalized_log(n: f64, min: f64, max: f64) -> f64 {
    let log_min = min.ln();
    let log_max = max.ln();
    (log_min + n * (log_max - log_min)).exp()
}

fn normalized_from_value_log(value: f64, min: f64, max: f64) -> f64 {
    let log_min = min.ln();
    let log_max = max.ln();
    (value.ln() - log_min) / (log_max - log_min)
}
```

### Power Law (Stevens' alternative)
```rust
fn value_from_normalized_power(n: f64, min: f64, max: f64, exponent: f64) -> f64 {
    min + n.powf(exponent) * (max - min)
}
```

Stevens' power law (`p = a * S^b`) provides a more general model where the exponent varies by domain.

## Mining Difficulty Application

For a hashrate difficulty slider spanning 2^10 to 2^40:
- **Linear mapping**: 99.9% of the range clusters at the right end (2^39 to 2^40 occupies 50% of the value range but should use negligible screen space)
- **Logarithmic mapping**: each equal slider increment = doubling difficulty, matching perceptual expectation
- **Result**: 30 doublings spread evenly across the slider width

### Implementation for ehash Tranches
```rust
// Difficulty as power-of-2 exponent (10..40)
fn difficulty_from_normalized(n: f64, min_exp: f64, max_exp: f64) -> u64 {
    let exp = min_exp + n * (max_exp - min_exp);
    2u64.pow(exp.round() as u32)  // snap to power-of-2
}
```

## Snapping to Discrete Values

egui's `smart_aim::best_in_range_f64()` snaps to perceptually "nice" values during drag. For custom controls:

1. **Power-of-2 snapping**: Round to nearest 2^n for difficulty targets
2. **Step-constrained snapping**: Ant Design pattern with `marks` + `step: null` constrains to predefined intervals
3. **Discrete tick marks**: Material UI `step` + `marks={true}` for snapping to increments

### Implementation Pattern
```rust
fn snap_to_nearest_power_of_2(value: f64) -> f64 {
    let log2_val = value.log2();
    let snapped_exp = log2_val.round();
    2.0_f64.powf(snapped_exp)
}
```

## Custom Formatting

DragValue's `custom_formatter` and `custom_parser` callbacks enable domain-specific display:

```rust
// Display difficulty as "2^24" or "16.7M" rather than raw integer
slider.custom_formatter(|val, _| {
    let exp = (val as f64).log2();
    if exp == exp.round() {
        format!("2^{}", exp as u32)
    } else {
        format_hashrate_human(val)
    }
})
```

## Weber-Fechner Limitations

Weber's law fails near zero/threshold:
- Slider endpoints need special UI treatment when values approach zero
- Minimum tranche size should have a floor enforced in the UI
- Consider a "dead zone" at the low end where small movements have no effect

## See Also

- [[egui-custom-widget-interaction-model]] -- the allocate/sense/respond pipeline where value mapping plugs in
- [[egui-custom-slider-rendering-and-layout]] -- rendering the fill rect correctly for non-linear scales
- [[multi-thumb-slider-motor-performance]] -- why track width matters for drag precision
- [[tranche-configuration-ui-patterns]] -- application: difficulty tranche boundary configuration
- [[financial-modeling-interface-evolution]] -- historical context for financial parameter controls

## Sources

- [Weber-Fechner perceptual slider scales](../../../raw/articles/2026-06-06-weber-fechner-perceptual-slider-scales.md)
- [egui Slider source](../../../raw/articles/2026-06-06-egui-slider-widget-source.md)
- [Multi-thumb slider patterns](../../../raw/articles/2026-06-06-multi-thumb-slider-patterns.md)
