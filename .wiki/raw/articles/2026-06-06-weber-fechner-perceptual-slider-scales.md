---
title: "Weber-Fechner Law: Perceptual Basis for Non-Linear Slider Scales"
source: https://en.wikipedia.org/wiki/Weber%E2%80%93Fechner_law
type: article
tags: [weber-fechner, perception, logarithmic, non-linear, slider-mapping, academic]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "Human perception follows p = alpha*ln(S/S0) -- logarithmic, not linear -- justifying non-linear slider-to-value mappings where each equal physical movement produces equal perceptual change."
---

# Weber-Fechner Law: Perceptual Basis for Non-Linear Slider Scales

## Key Findings

- Human perception follows p = alpha*ln(S/S0) -- logarithmic, not linear, justifying non-linear slider-to-value mappings
- Just-noticeable difference is proportional to current magnitude (dS = kS), meaning equal linear slider steps produce unequal perceived changes
- For difficulty/hashrate values spanning orders of magnitude, logarithmic slider mapping ensures each equal physical movement produces equal perceptual change
- Weber's law fails near zero/threshold -- slider endpoints and minimum values need special UI treatment
- Stevens' power law (p = a*S^b) provides alternative mapping model where the exponent b varies by sensory domain, offering flexibility for different parameter types

## Content

Fechner's law establishes the logarithmic relationship between physical stimulus and perceived sensation:

p = alpha * ln(S/S0)

Perception is proportional to the logarithm of stimulus intensity. Weber's underlying principle: just-noticeable difference (JND) follows dS_JND = kS -- humans detect proportional changes regardless of baseline magnitude.

For slider design this means: 'if a stimulus varies as a geometric progression (multiplied by a fixed factor), the corresponding perception is altered in an arithmetic progression (constant additive amounts).' Equal linear slider increments do NOT produce equal perceptual steps.

Practical implications for hashrate/difficulty sliders: (1) Audio volume: equal slider distance should map to dB (logarithmic) changes; (2) Mining difficulty: spans many orders of magnitude, requiring log-scale mapping; (3) Brightness: perception follows approximate log progression.

Stevens's power law offers alternative: p = a*S^b (power function), adopted by many researchers as more general. Both models agree that linear physical scales misrepresent perceptual experience.

Limitation: 'Weber's law always fails at low intensities, near and below absolute detection threshold' -- slider endpoints need special treatment when values approach zero.

For a hashrate difficulty slider spanning e.g. 2^10 to 2^40, linear mapping would make 99.9% of the range clustered at the right end. Logarithmic mapping (each equal slider increment = doubling difficulty) matches perceptual expectation.
