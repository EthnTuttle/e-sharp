---
title: "BOLT #7 onion address descriptors, Tor v3 encoding & SOCKS5 RFC 1928"
source: "https://github.com/lightning/bolts/blob/master/07-routing-gossip.md"
type: articles
ingested: 2026-07-29
tags: [bolt7, tor, onion-v3, socks5, rfc1928, address-descriptor, base32, ed25519]
summary: "BOLT #7 address descriptor types: 1=IPv4, 2=IPv6, 3=deprecated Tor v2 (12 bytes), 4=Tor v3 onion (35-byte pubkey||checksum||version + port), 5=DNS hostname. Tor v3 = base32(pubkey32||checksum2||version1)+.onion = 56 chars. SOCKS5 (RFC 1928) ATYP 0x03 carries a length-prefixed domain (max 255) that the proxy resolves — mandatory for .onion (no A record, local lookup leaks)."
credibility: high
---

# BOLT #7 onion addresses + Tor v3 + SOCKS5

The interlocking spec details that define how a Lightning onion address is stored, rendered, and dialed.

## BOLT #7 address descriptor types

- `1` = IPv4 `[4:addr][2:port]`; `2` = IPv6 `[16:addr][2:port]`.
- `3` = **deprecated Tor v2** (length 12) — skip on parse, never emit (Tor removed v2 in 2021).
- `4` = **Tor v3 onion** `[35:onion_addr][2:port]`; the 35 bytes are `ed25519_pubkey(32) || checksum(2) || version(1)` — the raw pre-base32 address.
- `5` = **DNS hostname** `[1:len][len:host][2:port]`, ASCII/Punycode, max one per node.
- Sender MUST order descriptors ascending by type.

## Tor v3 onion address encoding (Tor rend-spec)

- `onion_address = base32(PUBKEY || CHECKSUM || VERSION) + ".onion"`.
- `CHECKSUM = SHA3_256(".onion checksum" || PUBKEY || VERSION)[:2]`, `VERSION = 0x03`.
- 35 bytes → **56-char** base32 string + `.onion`. This is exactly what `SocketAddress::OnionV3` Display renders (`<56char>.onion:<port>`).

## SOCKS5 (RFC 1928) domain resolution

- CONNECT request: `VER|CMD|RSV|ATYP|DST.ADDR|DST.PORT`. **ATYP 0x03 = DOMAINNAME**: one length octet + name (no NUL), so **255-byte max**.
- RFC is agnostic about *who* resolves — passing a domain name lets the proxy resolve it. Tor's SOCKS extensions require this: a `.onion` has no DNS record; a local `getaddrinfo` fails and/or leaks. Always pass the literal `.onion:port` as a domain (0x03), never a pre-resolved IP.

## Relevance to e#

Grounds the SOCKS5 patch: `SocketAddress::OnionV3` → Display → `<56char>.onion:<port>` → `TargetAddr::Domain` → proxy resolves. A 62-char onion domain fits well under the 255-byte SOCKS5 cap.
