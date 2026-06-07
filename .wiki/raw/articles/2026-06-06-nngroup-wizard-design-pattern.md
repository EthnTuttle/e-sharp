---
title: "Wizard Design Pattern"
source: https://www.nngroup.com/articles/wizards/
type: article
tags: [ux, wizard, multi-step, form-design, configuration, financial-ui]
ingested: 2026-06-06
quality: 5
confidence: high
summary: "Nielsen Norman Group research on wizard design patterns — step-by-step processes for complex, infrequent tasks. Key requirements: progress indication, state preservation, self-sufficient steps, smart defaults. Optimal for tranche setup workflows."
---

# Wizard Design Pattern (Nielsen Norman Group)

A wizard is "a step-by-step process that allows users to input information in a prescribed order and in which subsequent steps may depend on information entered in previous ones."

## When to Use Wizards

**Optimal for:**
- Novice users unfamiliar with domain expertise
- Infrequent processes like configuration or setup
- Complex workflows performed occasionally

**Poor for:**
- Repetitive data entry tasks (spreadsheet-style input)
- Expert users with established mental models
- Situations requiring frequent information comparison across steps

## Key Design Advantages

- Decreased overwhelm compared to lengthy forms
- Fewer form-submission errors
- Enhanced screen real estate per step
- Personalized paths — users see only relevant steps based on inputs

## Critical Design Recommendations

1. **Clear Process Communication**: Display step lists/diagrams with current-step highlighting
2. **Enforce Sequential Order**: Restrict skipping ahead to minimize decision fatigue
3. **Descriptive Navigation**: Replace generic "Next/Previous" with context-specific language
4. **State Preservation**: Enable mid-process exits with saved progress (critical for lengthy configurations)
5. **Self-Sufficient Steps**: Each step contains all necessary information without referencing other steps
6. **Accessible Help Systems**: Position explanations adjacent to fields (not overlaying)
7. **Smart Defaults**: Reuse previous selections as defaults for returning users

## Common Pitfalls

- Blocking access to background information needed for current decisions
- Limiting user control and creative flexibility inappropriately
- Not providing save functionality for graceful interruption
- Excessive click-through requirements for frequent processes

## Application to Tranche Configuration

Wizard pattern optimal for initial tranche setup (infrequent, complex):
- Step 1: Number of tranches + naming
- Step 2: Difficulty thresholds per tranche
- Step 3: Payout parameters
- Step 4: Review + confirm

Not optimal for ongoing tranche adjustment (frequent, expert users → use direct manipulation).
