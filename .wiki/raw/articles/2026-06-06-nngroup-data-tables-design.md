---
title: "Data Table Design for Record Comparison and Editing"
source: https://www.nngroup.com/articles/data-tables/
type: article
tags: [ux, data-tables, editing, comparison, financial-ui, tranche-management]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "Nielsen Norman Group research on data table design supporting four core tasks: finding, comparing, editing, and acting on records. Tables superior to cards for tranche comparison. Inline editing vs nonmodal panels tradeoffs."
---

# Data Table Design (Nielsen Norman Group)

"Tables are space efficient and well suited for comparing records and for detecting patterns in the data" — superior to card-based displays for multi-record comparison.

## Four Core User Tasks

### 1. Finding Records
- Human-readable identifiers in first column
- Logically ordered columns reflecting importance
- Discoverable filtering with clear indicators of active filters

### 2. Comparing Data
- Frozen headers for orientation
- Visual aids: zebra striping, hover highlighting
- Column hiding/reordering for focused comparison
- Challenge: cognitive load when comparing distant columns/rows

### 3. Viewing/Editing Single Records

**Editing approach tradeoffs:**
| Approach | Pros | Cons |
|----------|------|------|
| Inline editing | Fast, low context-switch | Works only for narrow tables |
| Nonmodal panel | Preserves table visibility (preferred) | Requires screen real estate |
| Modal dialog | Focus on single record | Obscures reference data |
| Accordion expansion | Compact | Risks clutter |

### 4. Taking Actions
- Single-record actions: work for 1-2 options, crowded with more
- Batch actions: checkboxes + select-all for multi-record operations

## Design Principles

- Support visual scanning with strategic borders and highlighting
- Maintain spatial orientation through frozen columns
- Scale advantage over card UIs for large datasets
- Hover state for row identification

## Application to Tranche Management

Tables ideal for tranche overview/comparison:
- Columns: tranche name, difficulty range, payout rate, active miners, total shares
- Nonmodal side panel for editing individual tranche parameters
- Batch actions for enabling/disabling multiple tranches
- Frozen first column (tranche name) for orientation during horizontal scroll
