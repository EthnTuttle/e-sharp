//! Keyset lifecycle management for ehash mint.
//!
//! This module implements the keyset lifecycle state machine that enables
//! miners to redeem ehash tokens for sats through two payout mechanisms:
//!
//! 1. **Block Found**: Pool finds a block -> 100-block coinbase maturity -> payout available
//! 2. **LN Payment**: Inbound Lightning payment to mint -> immediate payout available
//!
//! # State Machine
//!
//! ```text
//!                          [Block Found]
//! ACTIVE ─────────────────────────────────────────> CALCULATING
//!    │                                                   │
//!    │                                                   │ [Orphaned]
//!    │                                                   v
//!    │                                               ORPHANED ──┐
//!    │                                                   ^      │
//!    │                                                   │      │ [chain]
//!    │                                                   └──────┘
//!    │                                                   │
//!    │ [LN Payment >= threshold]                         │ [100 blocks OR instant for LN]
//!    │                                                   │
//!    └────────────────> CALCULATING ─────────────────────┴──> MELTING ──> EXPIRED
//!                       (instant for LN)                         │
//!                                                                │ [timeout]
//!                                                                v
//!                                                            EXPIRED
//! ```

pub mod config;
pub mod state;
pub mod store;
pub mod manager;

pub use config::KeysetLifecycleConfig;
pub use state::{KeysetState, KeysetLifecycle, PayoutTrigger, LEGACY_UNIT};
pub use store::{
    ExpireOutcome, KeysetStore, MeltRedemption, MeltRedemptionState, MeltReserveOutcome,
};
pub use manager::{
    KeysetLifecycleManager, MaintenanceReport, ManagerError, MeltInfo, RotateCallback,
    SupplySource, LEGACY_MIGRATION_FLAG,
};
