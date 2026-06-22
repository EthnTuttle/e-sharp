---
title: "Voltage Flow 2.0 Shutdown: LSP Failure Case Study"
source: https://voltage.cloud/blog/deprecating-flow-2-0---paving-the-way-for-a-superior-solution
type: article
tags: [voltage, lsp, shutdown, failure, case-study, risk]
date: 2026-06-22
confidence: high
summary: "Voltage Flow 2.0 deprecation (Sept 2024): 2-month wind-down, users responsible for cooperative channel closes, 'static nature of channel provisioning' cited as core limitation. Combined with Mutiny (Dec 2024), demonstrates LSP shutdown pattern."
---

# Voltage Flow 2.0 Shutdown: LSP Failure Case Study

## Timeline

- **September 1, 2024**: Halted new channel creation
- **November 1, 2024**: Channel closures commenced
- **Reason**: "Liquidity lock-up issues, added application complexity"
- **Core limitation cited**: "Static nature of channel provisioning" — couldn't adapt dynamically to merchant/app needs

## User Impact

- Users instructed to "perform cooperative channel closes at their earliest convenience"
- Self-serve migration only — no automatic path
- No details on users who didn't close cooperatively (presumed force-closed after Nov 1)
- Replacement platform was promised but no timeline given

## Pattern: 2-Month Wind-Down

Both known LSP shutdowns followed a similar pattern:
1. Announcement with immediate halt of new services
2. ~2 month grace period for user recovery
3. Channel closures initiated
4. Users bear all recovery burden

## Combined Shutdown Evidence

| Provider | Shutdown | Grace Period | Reason |
|----------|----------|--------------|--------|
| Voltage Flow 2.0 | Sept 2024 | 2 months | Liquidity lock-up, static provisioning |
| Mutiny Wallet | Dec 2024 | ~1 month | LDK LSP economics untenable |

## Lessons for LSP Selection

1. **Cooperative shutdown is the best case** — users get 1-2 months to close channels cooperatively
2. **Worst case**: LSP disappears without notice → force-close → timelock wait (1-14 days for funds)
3. **Mitigation**: Maintain channels with 2+ peers so one shutdown doesn't halt all operations
4. **Self-sovereign recovery**: LDK/Zeus 12-word seed recovery doesn't depend on LSP being alive (unlike Phoenix)
5. **Financial sustainability signal**: Providers with alternative revenue (SDK licensing, enterprise) survive; pure LSP-as-business models fail

## Implications for e# Mint

- A 2-month wind-down is acceptable for a mint IF backup channels exist
- With only one LSP: shutdown = ~1-14 days of no Lightning receiving (force-close timelock)
- With 2+ channels: shutdown of one peer = continued operation on remaining channels
- Monitor LSP health: revenue model changes, team departures, reduced community engagement as early warning signals
