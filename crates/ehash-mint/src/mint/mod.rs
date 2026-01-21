//! Mint module for creating ecash quotes from mining shares.
//!
//! This module handles the core mint functionality:
//! - Processing incoming share reports
//! - Calculating ehash token amounts
//! - Creating pre-paid CDK quotes
//! - Managing quote storage and retrieval

pub mod amount;
pub mod cdk_mint;
pub mod quote;

pub use amount::{calculate_ehash_amount, calculate_ehash_amount_raw, AmountCalculation};
pub use cdk_mint::{EhashCdkMint, EHASH_PAYMENT_METHOD, ehash_unit};
pub use quote::{QuoteManager, QuoteRecord, QuoteStatus};
