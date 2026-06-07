---
title: "Progressive Disclosure"
source: https://www.nngroup.com/articles/progressive-disclosure/
type: article
tags: [ux, progressive-disclosure, complexity-management, form-design, financial-ui]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "Nielsen Norman Group research on progressive disclosure — showing essential options initially, revealing advanced features on demand. Two-level max before usability degrades. Directly applicable to tranche configuration complexity management."
---

# Progressive Disclosure (Nielsen Norman Group)

Progressive disclosure addresses a fundamental design tension: users want both powerful features and simplicity. The approach involves showing only essential options initially, then revealing advanced features upon request.

## Core Strategy

Two-part approach:
1. Display a limited set of important options initially
2. Offer specialized options in secondary screens when needed

## Benefits

- **Learnability**: Novice users focus on relevant features
- **Efficiency**: Advanced users avoid scanning unnecessary options
- **Error reduction**: Hidden complexity prevents mistakes

## Key Findings

- Users develop better mental models when features are prioritized
- Successful implementation requires correct feature split (frequently-needed features appear initially; rarely-used options defer)
- Clear progression mechanics with obvious buttons/links and descriptive labels
- Designs rarely exceed **two disclosure levels** before usability deteriorates
- 3+ levels = consider simplifying the design entirely

## Two Approaches

- **Staged disclosure (wizards)**: Sequential steps presented linearly
- **Progressive disclosure**: Hierarchy with optional exploration

## Feature Prioritization

Relies on:
- Task analysis
- Field studies
- Usage statistics

## Failure Modes

- Multi-level disclosure fails: "users often get lost when moving between the levels"
- Over-deferring creates friction: hotel reservation example shows hiding payment info initially improved exploration but created friction during necessary transitions
- Wrong feature split destroys usability: must include everything users frequently need upfront

## Application to Financial Configuration

For tranche configuration interfaces:
- Basic parameters (difficulty threshold, reward rate) should surface immediately
- Advanced settings (redemption constraints, time locks) are secondary
- Never exceed 2 disclosure levels for tranche parameters
