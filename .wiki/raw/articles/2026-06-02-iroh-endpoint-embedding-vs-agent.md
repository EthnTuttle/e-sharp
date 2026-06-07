---
title: "Iroh Endpoint Placement: Embedded vs Standalone Agent"
source: https://docs.rs/iroh/latest/iroh/ + https://github.com/n0-computer/iroh + https://www.iroh.computer/blog/smaller-is-better
type: article
tags: [iroh, architecture, embedded, agent, endpoint]
ingested: 2026-06-02
quality: 5
summary: "Iroh is designed as an embedded library (one Endpoint per process). Running 3-4 endpoints per host is trivially cheap. Standalone agent pattern fights the framework's design intent."
---

# Iroh Endpoint Placement: Embedded vs Standalone Agent

## Key Finding: Iroh Is an Embedded Library

From documentation, source code, and blog posts:
- Iroh self-describes as an "embedded networking library" — `cargo add iroh`
- The docs recommend "only create a single instance per application"
- Each Endpoint binds 2 UDP sockets (one IPv4, one IPv6) — minimal resource footprint
- Designed to run on phones and ESP32 microcontrollers — 3-4 endpoints on a mining host is negligible
- No standalone daemon mode exists or is planned
- The Router pattern lets one Endpoint multiplex multiple protocol handlers

## Option A: Embedded (Recommended)

Each daemon (ehash-mint, ehash-jdc) gets its own iroh Endpoint:

```
ehash-mint startup:
  1. Load/generate iroh SecretKey (e.g., ~/.ehash-mint/iroh.key)
  2. Endpoint::bind(presets::N0).secret_key(key).await?
  3. Register protocol handlers: StatusProtocol, ConfigProtocol, LogStreamProtocol
  4. Print NodeId to logs
  5. Run existing daemon logic unchanged
```

Advantages:
- Aligns with iroh's design intent
- Fine-grained identity (one NodeId per service = per-service ACLs)
- Failure isolation (mint endpoint dying doesn't affect JDC management)
- No IPC layer between agent and daemons
- Consistent with existing per-service Noise keys in Sv2

## Option B: Standalone Agent (Not Recommended)

Single `ehash-agent` binary with one Endpoint managing all local daemons.

Problems:
- Fights iroh's embedded design philosophy
- Single point of failure for ALL management
- Requires IPC between agent and daemons (Unix sockets? Another protocol?)
- Coarser trust model (one NodeId per host)
- Duplicates what systemd already provides for process lifecycle

## Option C: Hybrid (Overkill for Now)

Agent for lifecycle + embedded endpoints for direct data streaming.

Most complex; not justified unless you need both lifecycle management AND direct daemon access from different consumers.

## Resource Analysis

Per endpoint on one host:
- 2 UDP sockets (OS-assigned ports, no conflicts)
- TLS crypto state (~few KB)
- Tokio tasks for relay connection + NAT traversal
- Total: negligible on a machine already running bitcoind + LN nodes

## Evolution Path

Start with Option A. If host-level orchestration (restart the mint from GUI when mint's own endpoint is dead) is needed later, add a lightweight supervisor that also has an iroh Endpoint — but daemons remain directly addressable. This is A evolving to C, without upfront C complexity.
