---
title: "Cognitive Load and User Behavior in Financial Configuration"
source: https://www.nngroup.com/articles/working-memory-external-memory/
type: article
tags: [ux, cognitive-load, working-memory, satisficing, hicks-law, financial-ui, errors]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "Synthesis of cognitive science research on why complex financial configuration fails: working memory limits (7±2 items), satisficing behavior (users settle for 'good enough'), Hick's Law (decision time scales with options), and aesthetic-usability effect (beauty masks dysfunction). Critical for tranche UI design."
---

# Cognitive Load and User Behavior in Financial Configuration

## Working Memory Limitations (Baddeley & Hitch)

Human working memory = mental buffer with limited capacity.

**Key findings:**
- As stored items increase, performance on secondary tasks deteriorates proportionally
- Mobile exacerbates: smaller screens reduce visible context, forcing recovery of previously-seen information
- Comparison tasks collapse: evaluating multiple options (tiers, plans) requires holding numerous attributes simultaneously
- Multi-step invisibility: when earlier configuration steps become invisible, users must retain info mentally → errors and abandonment

**Design response:** Provide "external memory" — comparison tables, saved selections, visible summaries of earlier choices.

## Miller's Law (7±2)

Average person keeps 7 ± 2 items in working memory.

**Implications for tranche configuration:**
- Maximum 5-9 tranches visible simultaneously
- Break parameters into meaningful chunks (group by tranche, not by parameter type)
- Progressive disclosure for parameters beyond the essential set

## Hick's Law

"The time it takes to make a decision increases with the number and complexity of choices."

**Design strategies:**
- Minimize available choices during critical response moments
- Decompose complex tasks into sequential steps
- Highlight recommended options to guide selection
- Avoid choice overload paralysis in tranche parameter configuration

## Satisficing Behavior

"Someone settles for something that they know may not be the best possible choice but meets their essential needs."

**Critical findings:**
- Users take "just enough time to identify at least one reasonable option, select it, and move on"
- Average page visits under 1 minute; many only 10 seconds
- "Most—if not all—of your users are going to be satisficing"
- Users won't fully explore tranche configuration parameter space even when optimal settings would benefit them

**Design response:**
- Provide smart defaults (pre-configured tranche templates)
- Reduce friction to change defaults vs. building from scratch
- Show impact of current settings without requiring optimization

## Aesthetic-Usability Effect

"Visually pleasing design can mask usability problems and prevent issues from being discovered during usability testing."

**Findings (1995 Hitachi ATM study):**
- Stronger correlation between aesthetics and *perceived* usability than aesthetics and *actual* usability
- Users more tolerant of minor usability issues when design is aesthetically pleasing
- Testing contamination: attractive presentation prevents genuine flaws from being detected

**Warning for tranche configuration:** Beautiful UI can hide serious usability problems. Users will tolerate dysfunctional configuration if it looks good → test with realistic tasks, not just impressions.

## Form Complexity Threshold (NNG)

Traditional forms become completely unusable with complexity:
- Real audit: single form with 57 interaction elements spanning 3,350 pixels → 27 redesign recommendations
- Conditional logic ("if you answered 'yes' to Q25, complete Q26") creates cognitive burden
- Four thresholds signal form metaphor failure: information complexity, multi-step workflows, conditional logic, non-linear navigation

**When to abandon forms for application interfaces:**
1. Users need reference materials while configuring
2. Many sequential steps required
3. Subsequent entries depend on previous answers
4. Users need to jump between steps non-linearly

## Application to Tranche Configuration

1. **Use templates + modification** (satisficing): preset configurations for common scenarios
2. **External memory**: always-visible summary of all tranches while editing one
3. **Maximum 5-7 tranches** displayed simultaneously (Miller's Law)
4. **3-4 parameters visible** per tranche (chunking)
5. **Progressive disclosure** for advanced parameters
6. **Smart defaults** that work for 80% of users (Pareto principle)
7. **Test ugly prototypes** to avoid aesthetic-usability masking
8. **Application-style interface** (not static form) for ongoing tranche management
