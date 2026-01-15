//! Process management utilities.
//!
//! Provides abstractions for spawning, monitoring, and killing child processes
//! with graceful shutdown support.

mod handle;
mod manager;

pub use handle::ProcessHandle;
pub use manager::ProcessManager;
