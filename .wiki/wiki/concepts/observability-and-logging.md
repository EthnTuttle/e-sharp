---
title: "Observability & Logging for ehash-mint"
category: concept
sources:
  - raw/articles/2026-05-27-rust-tracing-opentelemetry-observability.md
  - raw/articles/2026-05-27-opentelemetry-rust-official.md
created: 2026-05-27
updated: 2026-05-27
tags: [observability, tracing, opentelemetry, prometheus, grafana, json-logging, rust, metrics]
aliases: [ehash metrics, tracing setup, prometheus grafana ehash]
confidence: medium
volatility: hot
verified: 2026-05-27
summary: "ehash-mint already emits JSON logs via the Rust tracing ecosystem; this extends it to OpenTelemetry spans, Prometheus metrics, and Grafana, with span propagation across the JDC↔mint hop. Pin OTel crate versions — they break API frequently."
---

# Observability & Logging for ehash-mint

> The mint config already exposes `format = "json"`, so it uses the Rust `tracing` ecosystem. Production observability extends that into the three signals — logs, metrics, traces — so you can see share throughput, melt activity, and failures across the stack.

## Logging: build on what's there

The layer stack for a Tokio daemon is `Registry → OpenTelemetryLayer → fmt::Layer(.json()) → init()`. e#'s `format = "json"` maps onto `tracing_subscriber::fmt::Layer` with `.json()`. Two practical rules:

- Wrap the JSON writer in `tracing_appender::non_blocking` so logging never blocks async tasks — important for a money daemon under load (and it addresses the unbounded/blocking-logs pitfall).
- Use the `valuable` crate instead of synchronously logging deeply nested structs.

journald captures stdout when run under systemd (see [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md))), so JSON-to-stdout is a reasonable default before adding a collector.

## Metrics and traces with OpenTelemetry

- **Crate set** (official): `opentelemetry` + `opentelemetry-sdk` (core), `opentelemetry-otlp` (export), `opentelemetry-prometheus` (scrape endpoint). `opentelemetry-appender-tracing` unifies `tracing` logs into the OTel pipeline.
- **Metrics**: define counters (e.g. `shares_reported_total`, `melts_total`) and histograms (request/melt duration) via `opentelemetry-otlp` `MetricExporter` + `PeriodicReader`; scrape with Prometheus → Grafana; alert on thresholds with Alertmanager.
- **Traces**: bridge spans to OTLP via `tracing-opentelemetry` (`OpenTelemetryLayer`) with a **batch** exporter; enable `TraceContextPropagator` to keep trace context across `.await` and **across the JDC↔mint Sv2 hop** — valuable for debugging share-reporting end to end.
- **Sampling**: use dynamic/latency-based sampling (sample errors and slow spans more heavily) and filter low-value events at the subscriber.

## Caveat: pin your versions

The OpenTelemetry Rust crates are **still under active development** (Logs/Metrics more mature than Traces) and **break API frequently across 0.2x releases**. Pin versions explicitly in `ehash-mint`'s `Cargo.toml`. A pragmatic adoption order: keep JSON logs on stdout/journald first, add Prometheus metrics next (most stable + highest operational value), and add OTLP traces last once the trace crates settle.

## See Also

- [[systemd-units-and-hardening|systemd Units & Hardening]] ([systemd Units & Hardening](../concepts/systemd-units-and-hardening.md)) — journald captures the JSON logs
- [[cicd-pipeline|CI/CD Pipeline]] ([CI/CD Pipeline](../concepts/cicd-pipeline.md)) — version pinning enforced in CI
- [[ehash-deployment-playbook|e# Deployment Playbook]] ([e# Deployment Playbook](../topics/ehash-deployment-playbook.md))

## Sources

- [Rust observability: tracing + OpenTelemetry + Prometheus](../../raw/articles/2026-05-27-rust-tracing-opentelemetry-observability.md) — the concrete layer-stack wiring
- [OpenTelemetry — Rust (official)](../../raw/articles/2026-05-27-opentelemetry-rust-official.md) — canonical crates + maturity caveats
