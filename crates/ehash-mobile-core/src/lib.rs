// NOTE: UniFFI proc-macro annotations (`#[uniffi::export]`) will be added in
// Phase 2 when the Android build pipeline (cargo-ndk + AAR) is established.
// Public types are already designed to be UniFFI-compatible (simple structs,
// primitive fields, no lifetimes or generics).

pub mod bitaxe;
pub mod daemon;
pub mod error;
pub mod lifecycle;
pub mod onboarding;
pub mod types;
pub mod wallet;

pub use bitaxe::{BitaxeDevice, BitaxeSystemInfo, ConfigureRequest, TranslatorInfo};
pub use daemon::DaemonConnection;
pub use error::Error;
pub use lifecycle::LifecycleTracker;
pub use onboarding::ConnectPayload;
pub use types::*;
pub use wallet::EhashWallet;
