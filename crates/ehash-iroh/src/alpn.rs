//! ALPN protocol identifiers for ehash Iroh connections.

/// ALPN for ehash RPC protocol version 1.
pub const ALPN_EHASH_RPC_V1: &[u8] = b"/ehash/rpc/1";

/// ALPN for ehash SV2 tunneling over Iroh version 1.
pub const ALPN_EHASH_SV2_V1: &[u8] = b"/ehash/sv2/1";
