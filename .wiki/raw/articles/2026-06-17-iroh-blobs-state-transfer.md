---
title: "iroh-blobs for Application State Transfer"
source: https://docs.iroh.computer/protocols/blobs + https://github.com/n0-computer/iroh-blobs + https://github.com/n0-computer/sendme
type: article
tags: [iroh, blobs, transfer, migration, blake3, verified-streaming]
ingested: 2026-06-17
quality: 4
summary: "iroh-blobs provides content-addressed, BLAKE3-verified streaming file transfer over QUIC. Collections (HashSeq) enable directory-tree transfer. Sendme CLI demonstrates the pattern. ~6% overhead. No delta sync (use iroh-docs for that)."
---

# iroh-blobs for Application State Transfer

## Protocol Architecture

- Content-addressed data transfer: blobs identified by 32-byte BLAKE3 root hashes
- Transfer uses QUIC streams with verified streaming — each chunk's integrity checked by both sender and receiver
- Default chunk size: 1KiB (tunable without affecting root hash)
- ~6% overhead over raw data size due to BLAKE3 tree structure
- Range requests: tree-hash structure enables fetching verifiable subsequences and resuming interrupted downloads

## Collections (HashSeq)

- Ordered sequences of BLAKE3 hashes referencing other blobs
- Serialized as concatenated 32-byte hashes
- First element is conventionally metadata
- Enables directory-tree transfer as a single logical unit
- Each file in directory = one blob; collection = the manifest

## API Workflow

```
# Sender
let outcome = store.blobs().add_path(path).await?;
let ticket = BlobTicket::new(endpoint_id, outcome.hash, outcome.format);

# Receiver  
downloader.download(hash, endpoint_id).await?;
store.blobs().export(hash, path).await?;
```

## Sendme CLI (Production Example)

- `sendme send <file-or-dir>` → produces a ticket
- `sendme receive <ticket>` → downloads it
- Features: BLAKE3 verified streaming, resumable downloads, NAT traversal, relay fallback, TLS encryption
- Location-transparent tickets (valid even if IP changes)
- Works for both individual files and entire directories

## Comparison with Traditional Transfer

| Dimension | iroh-blobs | rsync/scp |
|-----------|-----------|-----------|
| Verification | Per-chunk BLAKE3 (cryptographic) | End-to-end checksum only |
| NAT traversal | Built-in (QUIC + relay) | Requires SSH/port forwarding |
| Resumable | Yes (range requests) | rsync: yes, scp: no |
| Delta/incremental | No (full transfer) | rsync: yes |
| Overhead | ~6% (BLAKE3 tree) | Minimal |
| Discovery | Ticket-based (survives IP change) | DNS/IP required |
| Encryption | QUIC/TLS end-to-end | SSH tunnel |

## iroh-docs (Live Sync Alternative)

- CRDT-based key-value store layered on iroh-blobs + iroh-gossip
- Range-based set reconciliation for sync
- `doc.subscribe()` for live event stream
- Relevant for ongoing sync, but overkill for one-shot migration
- For migration: plain iroh-blobs with collections is simpler and sufficient

## Production Readiness

- Current version (0.103.0): "not yet considered production quality"
- Version 0.35: recommended for production use
- For migration tooling: acceptable risk since it's a one-shot operation, not continuous infrastructure

## Migration Use Case

For transferring ~100MB of ehash state (SQLite DB + LDK data + config + keys):
1. Package state into a directory on old machine
2. Serve via `store.blobs().add_path(state_dir)` → HashSeq collection
3. New machine downloads via ticket (contains EndpointId + hash)
4. BLAKE3 verification guarantees integrity without separate checksums
5. No SSH setup required between machines
