---
title: "OpenTelemetry — Rust (official docs)"
source: "https://opentelemetry.io/docs/languages/rust/"
type: articles
ingested: 2026-05-27
tags: [rust, opentelemetry, observability, metrics, traces, crates]
summary: "Official OpenTelemetry Rust docs: canonical crate set and signal-maturity caveats. Logs/Metrics are more mature than Traces; the 0.2x crates break API frequently."
credibility: high
---

# OpenTelemetry — Rust (official)

Authoritative ground truth for which OTel crates are canonical and their stability caveats.

## Key findings

- Canonical crate set: `opentelemetry` + `opentelemetry-sdk` (core), `opentelemetry-otlp` (primary export path), `opentelemetry-prometheus` (Prometheus-compatible metrics endpoint), plus vendor exporters (Jaeger, Datadog, etc.).
- **Signal maturity caveat:** components are still under active development (Logs/Metrics generally more mature than Traces) — pin versions deliberately and watch releases for breaking changes (the Rust OTel crates break API frequently across 0.2x releases).
- `opentelemetry-appender-tracing` routes `tracing`-emitted logs into the OTel logs pipeline if you want logs unified with traces/metrics rather than just stdout JSON.

## Relevance to e#

Pin OTel crate versions explicitly in `ehash-mint` — the frequent API breaks would otherwise cause churn. If you only need metrics+logs, you can adopt OTel incrementally and leave tracing on stdout JSON until the trace crates stabilize. Use `opentelemetry-prometheus` to expose a scrape endpoint.
