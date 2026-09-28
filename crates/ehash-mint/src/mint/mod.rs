//! Mint module for creating ecash quotes from mining shares.
//!
//! This module handles the core mint functionality:
//! - Processing incoming share reports
//! - Calculating ehash token amounts
//! - Creating pre-paid CDK quotes
//! - Managing quote storage and retrieval
//! - Melting ehash tokens for sats

pub mod amount;
pub mod cdk_mint;
pub mod cohort_signatory;
pub mod epoch;
pub mod melt;
pub mod quote;

pub use amount::{calculate_ehash_amount, AmountCalculation, TrancheIssuance};
pub use cdk_mint::{
    is_ehash_unit, legacy_unit, tranche_unit, EhashCdkMint, UnitKind, EHASH_PAYMENT_METHOD,
};
pub use epoch::{EpochEntry, EpochFlush, ShareEpochAccumulator, SubFloorAccumulator, SubFloorFlush};
pub use melt::EhashMeltPayment;
pub use quote::{QuoteManager, QuoteRecord, QuoteStatus, ShareAccepted};
