//! Mobile companion pairing helpers.
//!
//! Pairing token generation and the NodeId allowlist live in
//! [`ehash_iroh::admission::AdmissionPolicy`] — the single source of truth the
//! Iroh accept loop validates incoming `pair` requests against. This module
//! only provides QR/pairing-URI formatting on top of that.

pub mod qr;
