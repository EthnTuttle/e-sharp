uniffi::setup_scaffolding!();

pub mod bitaxe;
pub mod daemon;
pub mod mint_connection;
pub mod error;
pub mod lifecycle;
pub mod onboarding;
pub mod proof_store;
pub mod swap;
pub mod types;
pub mod wallet;

pub use bitaxe::{BitaxeDevice, BitaxeSystemInfo, ConfigureRequest, DecodedTicket, Sv1Address, TranslatorInfo};
pub use daemon::{DaemonConnection, HarvestResult};
pub use mint_connection::MintConnection;
pub use error::Error;
pub use lifecycle::LifecycleTracker;
pub use onboarding::ConnectPayload;
pub use proof_store::{ImportResult, ProofStore, StoredProof};
pub use swap::SwapResult;
pub use types::*;
pub use wallet::EhashWallet;
