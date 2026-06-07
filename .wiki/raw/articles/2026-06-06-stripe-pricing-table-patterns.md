---
title: "Stripe Pricing Table: Modern Tier Configuration Patterns"
source: https://docs.stripe.com/payments/checkout/pricing-table
type: article
tags: [fintech, pricing-tiers, stripe, configuration, mobile-first, component-patterns]
ingested: 2026-06-06
quality: 4
confidence: high
summary: "Stripe's embeddable pricing table component — supports flat-rate, per-seat, and tiered pricing. Max 4 products × 3 prices each. Features: tier highlighting ('Recommended'), custom CTAs per tier, responsive web component, currency localization. Industry standard for 2024-2026 tier configuration."
---

# Stripe Pricing Table Patterns

## Configuration Constraints

- Maximum 4 products and 3 prices per product
- Distributed as web component (`<stripe-pricing-table>`)
- Built-in responsive design and localization
- Custom CTA per tier with dynamic variables (`{PRODUCT_ID}`, `{CUSTOMER_EMAIL}`)

## Tier Differentiation Patterns

1. **Product highlighting**: "Recommended" badge on featured tier
2. **Marketing features API**: Structured bullet-point features attached to each tier
3. **Visual customization**: Colors/fonts per tier for brand differentiation
4. **Quantity adjustment**: Optional "Let customers adjust quantity" for usage-based tiers
5. **Free trial configuration**: Per-tier trial support

## Design Principles

- Horizontal card layout for tier comparison (desktop)
- Stacked cards on mobile (responsive)
- Clear visual hierarchy: tier name → price → features → CTA
- Recommended tier gets visual emphasis (badge + styling)
- Currency localization built-in (format by locale)

## Key Implementation Pattern

Each tier is a self-contained card with:
- Name + subtitle
- Price (with billing period)
- Feature list (bulleted)
- CTA button (tier-specific action)

## Application to ehash Tranche Display

Stripe's tier card pattern translates to tranche overview:
- Each tranche = card with: difficulty range, payout rate, active miner count, share volume
- "Recommended" badge → "Default" or "Most Active" tranche indicator
- Feature bullets → tranche characteristics (min difficulty, max difficulty, fee rate)
- CTA → "Configure" or "View Details"
