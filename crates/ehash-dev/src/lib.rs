//! ehash-dev: Development environment manager for ehash.
//!
//! This crate provides a devimint-style process manager for running
//! a local ehash development environment. It manages:
//!
//! - Bitcoin Core (regtest)
//! - SV2 Pool (from sv2-apps)
//! - JDS (Job Declarator Server from sv2-apps)
//! - Template Provider (from sv2-apps)
//! - ehash-jdc (ehash-aware Job Declarator Client)
//! - ehash-translator (ehash-aware SV1->SV2 translator)
//!
//! # Usage
//!
//! ```bash
//! # Start all services
//! ehash-dev up
//!
//! # Stop all services
//! ehash-dev down
//!
//! # View logs
//! ehash-dev logs
//!
//! # Generate blocks and fund wallets
//! ehash-dev fund
//! ```

pub mod config;
pub mod env;
pub mod polling;
pub mod process;
pub mod services;
pub mod test_keys;
pub mod wallet;

pub use config::DevConfig;
pub use env::DevEnvironment;
pub use process::{ProcessHandle, ProcessManager};
pub use test_keys::*;
pub use wallet::init_or_load_wallet;
