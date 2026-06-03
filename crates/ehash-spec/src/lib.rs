#![doc = include_str!("../docs/overview.md")]

/// Identity: EhashPubkey and bech32 "hpub" encoding.
#[doc = include_str!("../docs/identity.md")]
pub mod identity {}

/// Sv2 protocol messages between JDC and mint.
#[doc = include_str!("../docs/sv2-protocol.md")]
pub mod sv2_protocol {}

/// Keyset lifecycle state machine and payout triggers.
#[doc = include_str!("../docs/keyset-lifecycle.md")]
pub mod keyset_lifecycle {}

/// Token economics: share valuation, base reward, and block bonus.
#[doc = include_str!("../docs/token-economics.md")]
pub mod token_economics {}

/// Melt flow: redeeming ehash tokens for sats via Lightning.
#[doc = include_str!("../docs/melt-flow.md")]
pub mod melt_flow {}

/// HTTP API: Cashu endpoints and NUT-28 quote discovery.
#[doc = include_str!("../docs/http-api.md")]
pub mod http_api {}

/// CLI wallet commands and usage.
#[doc = include_str!("../docs/cli.md")]
pub mod cli {}

/// Configuration reference for ehash-mint.
#[doc = include_str!("../docs/configuration.md")]
pub mod configuration {}

/// Deployment patterns: pool mode, solo mode, and dev environment.
#[doc = include_str!("../docs/deployment.md")]
pub mod deployment {}

// Re-export key types so they appear in the generated docs.
// NOTE: ehash-sv2 message types (ShareReport, BlockFoundReport, ChainTipUpdate,
// MintConnectionSetup, RegisterChannelPubkey) have a 'decoder lifetime parameter
// and cannot be re-exported with a simple `pub use`. They are documented in the
// sv2_protocol module above.
#[doc(hidden)]
pub use ehash_core::EhashPubkey;
#[doc(hidden)]
pub use ehash_mint::{KeysetState, KeysetLifecycle, PayoutTrigger, KeysetLifecycleConfig, Settings};
