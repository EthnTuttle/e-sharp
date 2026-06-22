---
title: "Liquidity Advertisements (BOLT PR #878 / option_will_fund)"
source: https://github.com/lightning/bolts/pull/878
type: article
tags: [liquidity-ads, dual-funding, decentralized, bolt, protocol]
date: 2026-06-21
confidence: high
summary: "Protocol specification for decentralized liquidity provisioning via Lightning gossip: nodes advertise willingness to lease channel funds with enforced timelocks, dual fee structure, and integration with v2 channel protocol."
---

# Liquidity Advertisements (option_will_fund)

BOLT PR #878 defines a decentralized protocol for Lightning nodes to advertise willingness to lease funds for channel capacity. This is the protocol-level alternative to centralized LSPs — any node can become a liquidity provider by simply advertising terms in gossip.

## Mechanism

1. **Advertisement**: Node adds `option_will_fund` TLVs to its `node_announcement` gossip message, specifying fee terms and lease parameters
2. **Discovery**: Channel seekers see advertisements via standard gossip protocol
3. **Purchase**: Seeker initiates v2 channel protocol (dual-funding flow) referencing the advertised terms
4. **Enforcement**: Lessor's funds locked via CSV timelock until lease expiration — cannot be unilaterally withdrawn

## Fee Structure

Dual-component pricing:
- `funding_fee_base_sat`: Fixed base fee for providing liquidity
- `funding_fee_proportional_basis`: Proportional fee in thousandths of a satoshi per leased sat

Additionally, the lessor commits to maximum routing fee limits during the lease:
- `channel_fee_base_max_msat`: Maximum base routing fee during lease
- `channel_fee_proportional_basis_max`: Maximum proportional routing fee during lease

## Lease Parameters

- **Duration**: ~4,032 blocks (approximately 28 days) standard lease period
- **Enforcement**: CSV (Check Sequence Verify) timelocks on lessor's funds
- **Commitment**: Lessor cannot close channel or withdraw funds until lease expires

## Integration with Dual-Funding (v2 Channel Protocol)

Liquidity ads integrate exclusively with the v2 channel protocol's dual-funding flow:
1. Opener initiates `open_channel2` referencing a known advertisement
2. Lessor responds with `will_fund` TLVs specifying:
   - Actual funding amount
   - Weight contribution
   - Fee terms
   - Channel policy commitments for lease duration

## Security Considerations

### HTLC Lockup Vulnerability
HTLCs routed during leased channels could outlive lease terms, potentially allowing indefinite fund locking. If a lease expires while HTLCs are pending, the lessor's funds remain locked until HTLC resolution.

### Griefing Protection
- Eclair #2982 (January 2025): Added `lock-utxos-during-funding` to mitigate liquidity ads griefing attacks
- Eclair #2848: Implemented extensible liquidity ads with additional protections

### `update_blockheight` Mechanism
504-block inactivity trigger for channel closure recommendations — prevents stale channels from locking capital indefinitely.

## Comparison with Centralized Approaches

| Property | Liquidity Ads | Lightning Pool | LSPs (LSPS) |
|----------|--------------|----------------|-------------|
| Discovery | Public gossip (decentralized) | Public auction (centralized) | Feature bit + direct connection |
| Pricing | Advertised in gossip | Auction-determined | Negotiated per-order |
| Enforcement | CSV timelocks (trustless) | Contract-based | Trust-based (non-atomic) |
| Censorship resistance | High (gossip-based) | Low (centralized operator) | Medium (multiple LSPs possible) |
| Open source | Fully | Protocol open, some proprietary | Fully (bLIPs) |
| Implementation | CLN, Eclair | Lightning Labs only | LDK, various |

## Implementation Status

- **Core Lightning**: Experimental support via CLN #4639
- **Eclair**: Full implementation including griefing protections and on-the-fly funding integration
- **Eclair #2861**: Combined liquidity ads with on-the-fly funding via dual-funding or splicing
- **LDK**: In progress (as of 2025-2026)
- **LND**: Not implemented

## Relationship to LSPs

Liquidity ads represent the **decentralized alternative** to the LSP model:
- Any node can become a liquidity provider by advertising in gossip
- No central marketplace, no proprietary APIs, no vendor lock-in
- Trustless enforcement via timelocks (vs. trust-based LSPS delivery)
- But: no JIT channel capability, no mobile wallet onboarding flow, no webhook notifications

In practice, LSPs may USE liquidity ads internally for their own liquidity management, while still offering LSPS-based APIs to end-user wallets. Phoenix/ACINQ's architecture demonstrates this: they use liquidity ads + splicing internally while providing a seamless mobile UX.

## Future Implications

If liquidity ads + splicing mature and achieve broad implementation:
- **LSPs could become optional** for users with existing channels
- **New user onboarding** still requires some form of LSP (can't receive first payment without inbound capacity)
- **Fee competition** becomes more transparent (gossip-based vs. opaque LSP pricing)
- **Capital efficiency** improves (shorter leases, dynamic resizing via splicing)
