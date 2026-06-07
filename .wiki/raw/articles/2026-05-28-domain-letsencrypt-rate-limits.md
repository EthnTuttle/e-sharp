---
title: "Let's Encrypt rate limits (official)"
source: "https://letsencrypt.org/docs/rate-limits/"
type: articles
ingested: 2026-05-28
tags: [letsencrypt, acme, rate-limits, staging, deployment]
summary: "50 certs per registered domain per 7 days; 5 duplicate certs per identifier set per 7 days; 5 failed validations per identifier per account per hour. The 5-duplicate ceiling bites during rapid redeploys. Use staging for bring-up."
credibility: high
---

# Let's Encrypt rate limits

Path: **domain**. Official LE rate-limit reference. Operational guardrail.

## Key findings

- **50 certificates per registered domain per 7-day rolling window**, refilling 1 every 202 minutes. "Registered domain" = public suffix + 1 label (so all subdomains of `example.com` share the budget).
- **5 duplicate certificates per exact identifier set per 7 days**, refilling every 34 hours — **this is the one you hit during rapid redeploys of the same hostname**.
- **5 failed validations per identifier per account per hour** — easy to hit while debugging DNS/firewall.
- **10 accounts per IP per 3 hours**; **300 new orders per account per 3 hours**.
- **Staging environment** (`https://acme-staging-v02.api.letsencrypt.org/directory`) has effectively unlimited quotas (~30000/sec) — use for any iterative testing. Caddy switches via `acme_ca` directive (global or per-site).
- A separate Feb-2026 LE post flagged moving to 45-day certs — accelerates renewal cadence but doesn't change the 7-day issuance window.

## Relevance to e#

During initial bring-up of `mint.<domain>` set `acme_ca https://acme-staging-v02.api.letsencrypt.org/directory` in Caddy. Switch to production only when the deploy is stable. Budget production redeploys against the **5-duplicate-certs / 7-day** ceiling — that's the one that bites; getting locked out of cert issuance during a money-handling-service launch is the failure mode to avoid.
