//! Ehash Sv2 extension messages.
//!
//! Defines the custom Sv2 messages used for reporting mining shares
//! from JDC to the ehash-mint daemon.

use binary_sv2::{self, CompressedPubKey, Deserialize, Serialize, U256};
use core::fmt;

/// Custom extension type for ehash messages.
/// Uses the high bit (0x8000) to indicate a custom extension per Sv2 spec.
pub const EHASH_EXTENSION_TYPE: u16 = 0x8000;

/// Message type for EhashShareReport within the ehash extension.
pub const MSG_TYPE_EHASH_SHARE_REPORT: u8 = 0x00;

/// Message type for EhashShareReportAck within the ehash extension.
pub const MSG_TYPE_EHASH_SHARE_REPORT_ACK: u8 = 0x01;

/// Message type for EhashShareReportError within the ehash extension.
pub const MSG_TYPE_EHASH_SHARE_REPORT_ERROR: u8 = 0x02;

/// Share report sent from JDC to ehash-mint.
///
/// This message contains all information needed for the mint to create
/// a pre-paid ecash quote for the miner who submitted the valid share.
///
/// # Wire Format
/// ```text
/// +-------------------+--------+------------------------------------------+
/// | Field             | Bytes  | Description                              |
/// +-------------------+--------+------------------------------------------+
/// | pubkey            | 33     | Miner's compressed secp256k1 pubkey      |
/// | share_hash        | 32     | SHA256d hash of the share                |
/// | share_difficulty  | 8      | Difficulty of this share (u64)           |
/// | network_difficulty| 8      | Current network difficulty (u64)         |
/// | block_found       | 1      | Whether this share found a block         |
/// | timestamp         | 8      | Unix timestamp (u64, LE)                 |
/// | channel_id        | 4      | Sv2 channel ID (u32, LE)                 |
/// | sequence_number   | 4      | Sequence number (u32, LE)                |
/// +-------------------+--------+------------------------------------------+
/// | Total             | 98     |                                          |
/// +-------------------+--------+------------------------------------------+
/// ```
///
/// Note: Difficulty values are stored as u64. For fractional difficulties,
/// multiply by 1e9 (1 billion) before sending. The receiver divides by 1e9.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct EhashShareReport<'decoder> {
    /// Miner's compressed secp256k1 public key (33 bytes).
    pub pubkey: CompressedPubKey<'decoder>,
    /// SHA256d hash of the share (32 bytes).
    pub share_hash: U256<'decoder>,
    /// Difficulty value of this specific share (scaled by 1e9).
    pub share_difficulty: u64,
    /// Current network difficulty at the time of share submission (scaled by 1e9).
    pub network_difficulty: u64,
    /// Whether this share found a valid Bitcoin block.
    pub block_found: bool,
    /// Unix timestamp in seconds when the share was submitted.
    pub timestamp: u64,
    /// Channel ID from the mining channel.
    pub channel_id: u32,
    /// Sequence number from SubmitSharesStandard/Extended.
    pub sequence_number: u32,
}

/// Scaling factor for difficulty values (1 billion).
/// Multiply f64 difficulty by this before storing as u64.
/// Divide u64 by this to get f64 difficulty.
pub const DIFFICULTY_SCALE: f64 = 1_000_000_000.0;

impl<'a> EhashShareReport<'a> {
    /// Create a new EhashShareReport with raw u64 difficulty values.
    pub fn new(
        pubkey: CompressedPubKey<'a>,
        share_hash: U256<'a>,
        share_difficulty: u64,
        network_difficulty: u64,
        block_found: bool,
        timestamp: u64,
        channel_id: u32,
        sequence_number: u32,
    ) -> Self {
        Self {
            pubkey,
            share_hash,
            share_difficulty,
            network_difficulty,
            block_found,
            timestamp,
            channel_id,
            sequence_number,
        }
    }

    /// Create from f64 difficulty values (automatically scaled).
    pub fn from_f64_difficulty(
        pubkey: CompressedPubKey<'a>,
        share_hash: U256<'a>,
        share_difficulty: f64,
        network_difficulty: f64,
        block_found: bool,
        timestamp: u64,
        channel_id: u32,
        sequence_number: u32,
    ) -> Self {
        Self {
            pubkey,
            share_hash,
            share_difficulty: (share_difficulty * DIFFICULTY_SCALE) as u64,
            network_difficulty: (network_difficulty * DIFFICULTY_SCALE) as u64,
            block_found,
            timestamp,
            channel_id,
            sequence_number,
        }
    }

    /// Get share difficulty as f64.
    pub fn share_difficulty_f64(&self) -> f64 {
        self.share_difficulty as f64 / DIFFICULTY_SCALE
    }

    /// Get network difficulty as f64.
    pub fn network_difficulty_f64(&self) -> f64 {
        self.network_difficulty as f64 / DIFFICULTY_SCALE
    }

    /// Get the pubkey bytes as a slice.
    pub fn pubkey_bytes(&self) -> &[u8] {
        self.pubkey.inner_as_ref()
    }

    /// Get the share hash bytes as a slice.
    pub fn share_hash_bytes(&self) -> &[u8] {
        self.share_hash.inner_as_ref()
    }

    /// Get the share hash as a hex string (big-endian for display).
    pub fn share_hash_hex(&self) -> String {
        self.share_hash
            .inner_as_ref()
            .iter()
            .rev()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Get the pubkey as a hex string.
    pub fn pubkey_hex(&self) -> String {
        self.pubkey
            .inner_as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}

impl fmt::Display for EhashShareReport<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pubkey_hex: String = self
            .pubkey
            .inner_as_ref()
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();
        let share_hash_hex: String = self
            .share_hash
            .inner_as_ref()
            .iter()
            .rev()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();

        write!(
            f,
            "EhashShareReport(pubkey={}..., hash={}..., diff={:.2e}, block={}, ch={}, seq={})",
            pubkey_hex,
            share_hash_hex,
            self.share_difficulty_f64(),
            self.block_found,
            self.channel_id,
            self.sequence_number,
        )
    }
}

/// Acknowledgment for a successfully received share report.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct EhashShareReportAck {
    /// Channel ID from the original report.
    pub channel_id: u32,
    /// Sequence number from the original report.
    pub sequence_number: u32,
    /// The calculated ehash amount for this share.
    pub ehash_amount: u64,
    /// Quote ID prefix for redemption reference.
    pub quote_id_prefix: u64,
}

impl fmt::Display for EhashShareReportAck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "EhashShareReportAck(ch={}, seq={}, amount={}, quote={:016x})",
            self.channel_id, self.sequence_number, self.ehash_amount, self.quote_id_prefix
        )
    }
}

/// Error response for a failed share report.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct EhashShareReportError {
    /// Channel ID from the original report.
    pub channel_id: u32,
    /// Sequence number from the original report.
    pub sequence_number: u32,
    /// Error code.
    pub error_code: u8,
}

impl EhashShareReportError {
    pub const INVALID_PUBKEY: u8 = 1;
    pub const DUPLICATE_SHARE: u8 = 2;
    pub const INVALID_SHARE_DATA: u8 = 3;
    pub const MINT_ERROR: u8 = 4;
    pub const INTERNAL_ERROR: u8 = 5;

    pub fn invalid_pubkey(channel_id: u32, sequence_number: u32) -> Self {
        Self {
            channel_id,
            sequence_number,
            error_code: Self::INVALID_PUBKEY,
        }
    }

    pub fn duplicate_share(channel_id: u32, sequence_number: u32) -> Self {
        Self {
            channel_id,
            sequence_number,
            error_code: Self::DUPLICATE_SHARE,
        }
    }

    pub fn invalid_share_data(channel_id: u32, sequence_number: u32) -> Self {
        Self {
            channel_id,
            sequence_number,
            error_code: Self::INVALID_SHARE_DATA,
        }
    }

    pub fn mint_error(channel_id: u32, sequence_number: u32) -> Self {
        Self {
            channel_id,
            sequence_number,
            error_code: Self::MINT_ERROR,
        }
    }

    pub fn internal_error(channel_id: u32, sequence_number: u32) -> Self {
        Self {
            channel_id,
            sequence_number,
            error_code: Self::INTERNAL_ERROR,
        }
    }
}

impl fmt::Display for EhashShareReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let error_str = match self.error_code {
            1 => "invalid-pubkey",
            2 => "duplicate-share",
            3 => "invalid-share-data",
            4 => "mint-error",
            5 => "internal-error",
            _ => "unknown-error",
        };
        write!(
            f,
            "EhashShareReportError(ch={}, seq={}, error={})",
            self.channel_id, self.sequence_number, error_str
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_share_report_creation() {
        let pubkey: CompressedPubKey = vec![0x02u8; 33].try_into().unwrap();
        let share_hash: U256 = [0xab; 32].into();

        // Use smaller difficulty values that fit well in u64 with scaling
        let report = EhashShareReport::from_f64_difficulty(
            pubkey, share_hash, 1e6, // 1 million (fits well with 1e9 scaling)
            1e9, // 1 billion
            false, 1700000000, 1, 42,
        );

        assert_eq!(report.channel_id, 1);
        assert_eq!(report.sequence_number, 42);
        assert!(!report.block_found);
        // Check difficulty conversion (within 0.1% tolerance)
        let ratio = report.share_difficulty_f64() / 1e6;
        assert!((ratio - 1.0).abs() < 0.001);
    }

    #[test]
    fn test_error_codes() {
        let err = EhashShareReportError::invalid_pubkey(1, 2);
        assert_eq!(err.error_code, EhashShareReportError::INVALID_PUBKEY);

        let err = EhashShareReportError::duplicate_share(1, 2);
        assert_eq!(err.error_code, EhashShareReportError::DUPLICATE_SHARE);
    }

    #[test]
    fn test_difficulty_scale() {
        // Test that scaling preserves reasonable precision for typical difficulty values
        // Note: With 1e9 scaling and u64, max representable is ~1.8e10
        let original = 1.234567e6; // Use a value that fits well
        let scaled = (original * DIFFICULTY_SCALE) as u64;
        let recovered = scaled as f64 / DIFFICULTY_SCALE;

        // Should be within 0.001% of original
        let error = (recovered - original).abs() / original;
        assert!(error < 0.00001, "Error was {}", error);
    }

    #[test]
    fn test_raw_difficulty_values() {
        // Test using raw u64 difficulty values directly
        let pubkey: CompressedPubKey = vec![0x02u8; 33].try_into().unwrap();
        let share_hash: U256 = [0xab; 32].into();

        let report = EhashShareReport::new(
            pubkey,
            share_hash,
            1_000_000_000_000, // Raw u64 value
            1_000_000_000_000_000,
            true,
            1700000000,
            5,
            100,
        );

        assert_eq!(report.share_difficulty, 1_000_000_000_000);
        assert_eq!(report.network_difficulty, 1_000_000_000_000_000);
        assert!(report.block_found);
    }
}
