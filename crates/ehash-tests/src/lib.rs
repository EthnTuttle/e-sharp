//! ehash-tests: Integration test framework for ehash.
//!
//! This crate provides test utilities and fixtures for running integration
//! tests against the ehash stack. It includes comprehensive logging to make
//! debugging failures easy.
//!
//! # Logging Strategy
//!
//! All test output is structured for easy ingestion:
//! - Service logs are captured to files and can be dumped on failure
//! - Errors include full context with timestamps
//! - Test assertions include detailed diff output
//!
//! # Usage
//!
//! ```rust,ignore
//! use ehash_tests::TestEnv;
//!
//! #[tokio::test]
//! async fn test_something() {
//!     let env = TestEnv::new().await.unwrap();
//!     // ... run test
//!     env.shutdown().await;
//! }
//! ```

pub mod fixtures;
pub mod logging;
pub mod assertions;

pub use fixtures::TestEnv;
pub use logging::{TestLogger, LogCapture};
