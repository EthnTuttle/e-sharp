---
title: "Rust observability: tracing + OpenTelemetry + Prometheus for a Tokio daemon"
source: "https://dasroot.net/posts/2026/01/rust-observability-opentelemetry-tokio/"
type: articles
ingested: 2026-05-27
tags: [rust, observability, tracing, opentelemetry, prometheus, json-logging, tokio]
summary: "Practitioner deep-dive (Jan 2026) wiring tracing-subscriber JSON logging, OpenTelemetry spans/metrics, and Prometheus scraping for an async Rust daemon. Maps onto ehash-mint's format=json config."
credibility: medium
---

# Rust observability: tracing + OpenTelemetry + Prometheus

Concrete, current recipe for instrumenting an async Rust daemon — directly applicable since `ehash-mint` already supports `format = "json"` logs.

## Key findings

- Layer stack for a Tokio daemon: `Registry → OpenTelemetryLayer → fmt::Layer(.json()) → init()`. e#'s `format = "json"` maps onto `tracing_subscriber::fmt::Layer.json()`.
- Use `tracing_appender::non_blocking` for the JSON writer so logging never blocks async tasks — important for a money daemon under load (addresses the "blocking/unbounded logs" pitfall).
- Bridge spans to OTLP via `tracing-opentelemetry` (`OpenTelemetryLayer`) → `SdkTracerProvider` with a **batch** exporter (`http://localhost:4317`); enable `TraceContextPropagator` to keep trace context across `.await` and across the JDC↔mint hop.
- Metrics: `opentelemetry-otlp` `MetricExporter` + `PeriodicReader`; define counters (`http_requests_total`) and histograms (request duration), scrape via Prometheus → Grafana, alert on thresholds via Alertmanager.
- Production tips: dynamic/latency-based sampling (sample errors + slow spans more), filter low-value events at the subscriber, use the `valuable` crate instead of synchronously logging nested structs.

## Relevance to e#

Gives the exact wiring to take `ehash-mint`'s JSON logs and add metrics + traces. Span propagation across the JDC↔mint Sv2 hop is especially valuable for debugging share-reporting issues. Pairs with the official OpenTelemetry-Rust crate set.
