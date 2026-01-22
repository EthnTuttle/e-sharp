//! Ehash Sv2 extension messages.
//!
//! Defines the custom Sv2 messages used for reporting mining shares
//! from JDC to the ehash-mint daemon.

// Import binary_sv2 with `self` so derive macros can find it
use binary_sv2::{self, CompressedPubKey, Deserialize, Serialize, U256};
use core::fmt;

/// Custom extension type for ehash messages.
///
/// We use extension_type 0x0100 (256) to avoid conflicts with standard
/// Sv2 extensions (0x0001 = Extensions Negotiation, 0x0002 = Worker Hashrate).
/// The channel_msg bit (bit 15) is handled separately via the `channel_bit()` method.
pub const EHASH_EXTENSION_TYPE: u16 = 0x0100;

/// Message type for ShareReport within the ehash extension.
pub const MSG_TYPE_SHARE_REPORT: u8 = 0x00;

/// Message type for ShareReportAck within the ehash extension.
pub const MSG_TYPE_SHARE_REPORT_ACK: u8 = 0x01;

/// Message type for ShareReportError within the ehash extension.
pub const MSG_TYPE_SHARE_REPORT_ERROR: u8 = 0x02;

/// Message type for NetworkDifficultyUpdate within the ehash extension.
pub const MSG_TYPE_NETWORK_DIFFICULTY_UPDATE: u8 = 0x03;

/// Channel bit for share report (channel-specific message).
pub const CHANNEL_BIT_SHARE_REPORT: bool = true;

/// Channel bit for share report ack (channel-specific message).
pub const CHANNEL_BIT_SHARE_REPORT_ACK: bool = true;

/// Channel bit for share report error (channel-specific message).
pub const CHANNEL_BIT_SHARE_REPORT_ERROR: bool = true;

/// Channel bit for network difficulty update (connection-level, not channel-specific).
pub const CHANNEL_BIT_NETWORK_DIFFICULTY_UPDATE: bool = false;

/// Scaling factor for difficulty values (1 billion).
/// Multiply f64 difficulty by this before storing as u64.
/// Divide u64 by this to get f64 difficulty.
pub const DIFFICULTY_SCALE: f64 = 1_000_000_000.0;

/// Share report sent from JDC to ehash-mint.
///
/// This message contains all information needed for the mint to create
/// a pre-paid ecash quote for the miner who submitted the valid share.
/// Network difficulty is sent separately via [`NetworkDifficultyUpdate`].
///
/// # Wire Format
/// ```text
/// +-------------------+--------+------------------------------------------+
/// | Field             | Bytes  | Description                              |
/// +-------------------+--------+------------------------------------------+
/// | pubkey            | 33     | Miner's compressed secp256k1 pubkey      |
/// | share_hash        | 32     | SHA256d hash of the share                |
/// | share_difficulty  | 8      | Difficulty of this share (u64)           |
/// | block_found       | 1      | Whether this share found a block         |
/// | timestamp         | 8      | Unix timestamp (u64, LE)                 |
/// | channel_id        | 4      | Sv2 channel ID (u32, LE)                 |
/// | sequence_number   | 4      | Sequence number (u32, LE)                |
/// +-------------------+--------+------------------------------------------+
/// | Total             | 90     |                                          |
/// +-------------------+--------+------------------------------------------+
/// ```
///
/// Note: Difficulty values are stored as u64. For fractional difficulties,
/// multiply by 1e9 (1 billion) before sending. The receiver divides by 1e9.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ShareReport<'decoder> {
    /// Miner's compressed secp256k1 public key (33 bytes).
    pub pubkey: CompressedPubKey<'decoder>,
    /// SHA256d hash of the share (32 bytes).
    pub share_hash: U256<'decoder>,
    /// Difficulty value of this specific share (scaled by 1e9).
    pub share_difficulty: u64,
    /// Whether this share found a valid Bitcoin block.
    pub block_found: bool,
    /// Unix timestamp in seconds when the share was submitted.
    pub timestamp: u64,
    /// Channel ID from the mining channel.
    pub channel_id: u32,
    /// Sequence number from SubmitSharesStandard/Extended.
    pub sequence_number: u32,
}

impl<'a> ShareReport<'a> {
    /// Create a new ShareReport with raw u64 difficulty value.
    pub fn new(
        pubkey: CompressedPubKey<'a>,
        share_hash: U256<'a>,
        share_difficulty: u64,
        block_found: bool,
        timestamp: u64,
        channel_id: u32,
        sequence_number: u32,
    ) -> Self {
        Self {
            pubkey,
            share_hash,
            share_difficulty,
            block_found,
            timestamp,
            channel_id,
            sequence_number,
        }
    }

    /// Create from f64 difficulty value (automatically scaled).
    pub fn from_f64_difficulty(
        pubkey: CompressedPubKey<'a>,
        share_hash: U256<'a>,
        share_difficulty: f64,
        block_found: bool,
        timestamp: u64,
        channel_id: u32,
        sequence_number: u32,
    ) -> Self {
        Self {
            pubkey,
            share_hash,
            share_difficulty: (share_difficulty * DIFFICULTY_SCALE) as u64,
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

    // Note: into_static() is provided by the Deserialize derive macro
}

impl fmt::Display for ShareReport<'_> {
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
            "ShareReport(pubkey={}..., hash={}..., share_diff={:.2e}, block={}, ch={}, seq={})",
            pubkey_hex,
            share_hash_hex,
            self.share_difficulty_f64(),
            self.block_found,
            self.channel_id,
            self.sequence_number,
        )
    }
}

/// Network difficulty update sent from JDC to ehash-mint.
///
/// This message is sent when the network difficulty changes (every ~2016 blocks).
/// The mint uses this to calculate ecash amounts for incoming share reports.
///
/// # Wire Format
/// ```text
/// +---------------------+--------+------------------------------------------+
/// | Field               | Bytes  | Description                              |
/// +---------------------+--------+------------------------------------------+
/// | network_difficulty  | 8      | Current network difficulty (u64)         |
/// | block_height        | 4      | Block height when difficulty changed     |
/// | timestamp           | 8      | Unix timestamp (u64, LE)                 |
/// +---------------------+--------+------------------------------------------+
/// | Total               | 20     |                                          |
/// +---------------------+--------+------------------------------------------+
/// ```
#[derive(Serialize, Deserialize, Debug, Clone, Copy)]
pub struct NetworkDifficultyUpdate {
    /// Current network difficulty (scaled by 1e9).
    pub network_difficulty: u64,
    /// Block height at which this difficulty became active.
    pub block_height: u32,
    /// Unix timestamp when this update was sent.
    pub timestamp: u64,
}

impl NetworkDifficultyUpdate {
    /// Create a new NetworkDifficultyUpdate with raw u64 difficulty.
    pub fn new(network_difficulty: u64, block_height: u32, timestamp: u64) -> Self {
        Self {
            network_difficulty,
            block_height,
            timestamp,
        }
    }

    /// Create from f64 difficulty value (automatically scaled).
    pub fn from_f64_difficulty(network_difficulty: f64, block_height: u32, timestamp: u64) -> Self {
        Self {
            network_difficulty: (network_difficulty * DIFFICULTY_SCALE) as u64,
            block_height,
            timestamp,
        }
    }

    /// Get network difficulty as f64.
    pub fn network_difficulty_f64(&self) -> f64 {
        self.network_difficulty as f64 / DIFFICULTY_SCALE
    }

    // Note: into_static() is provided by the Deserialize derive macro
}

impl fmt::Display for NetworkDifficultyUpdate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "NetworkDifficultyUpdate(diff={:.2e}, height={}, ts={})",
            self.network_difficulty_f64(),
            self.block_height,
            self.timestamp,
        )
    }
}

/// Acknowledgment for a successfully received share report.
#[derive(Serialize, Deserialize, Debug, Clone, Copy)]
pub struct ShareReportAck {
    /// Channel ID from the original report.
    pub channel_id: u32,
    /// Sequence number from the original report.
    pub sequence_number: u32,
    /// The calculated ehash amount for this share.
    pub ehash_amount: u64,
    /// Quote ID prefix for redemption reference.
    pub quote_id_prefix: u64,
}

impl ShareReportAck {
    /// Create a new ShareReportAck.
    pub fn new(
        channel_id: u32,
        sequence_number: u32,
        ehash_amount: u64,
        quote_id_prefix: u64,
    ) -> Self {
        Self {
            channel_id,
            sequence_number,
            ehash_amount,
            quote_id_prefix,
        }
    }

    // Note: into_static() is provided by the Deserialize derive macro
}

impl fmt::Display for ShareReportAck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ShareReportAck(ch={}, seq={}, amount={}, quote={:016x})",
            self.channel_id, self.sequence_number, self.ehash_amount, self.quote_id_prefix
        )
    }
}

/// Error response for a failed share report.
#[derive(Serialize, Deserialize, Debug, Clone, Copy)]
pub struct ShareReportError {
    /// Channel ID from the original report.
    pub channel_id: u32,
    /// Sequence number from the original report.
    pub sequence_number: u32,
    /// Error code.
    pub error_code: u8,
}

impl ShareReportError {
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

    // Note: into_static() is provided by the Deserialize derive macro
}

impl fmt::Display for ShareReportError {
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
            "ShareReportError(ch={}, seq={}, error={})",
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

        let report = ShareReport::from_f64_difficulty(
            pubkey, share_hash, 1e6, // 1 million share difficulty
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
    fn test_network_difficulty_update() {
        // Use 1e9 which when scaled by 1e9 gives 1e18, safely within u64 range
        let update = NetworkDifficultyUpdate::from_f64_difficulty(1e9, 800000, 1700000000);

        assert_eq!(update.block_height, 800000);
        // Check difficulty conversion
        let ratio = update.network_difficulty_f64() / 1e9;
        assert!((ratio - 1.0).abs() < 0.001);
    }

    #[test]
    fn test_error_codes() {
        let err = ShareReportError::invalid_pubkey(1, 2);
        assert_eq!(err.error_code, ShareReportError::INVALID_PUBKEY);

        let err = ShareReportError::duplicate_share(1, 2);
        assert_eq!(err.error_code, ShareReportError::DUPLICATE_SHARE);
    }

    #[test]
    fn test_difficulty_scale() {
        let original = 1.234567e6;
        let scaled = (original * DIFFICULTY_SCALE) as u64;
        let recovered = scaled as f64 / DIFFICULTY_SCALE;

        let error = (recovered - original).abs() / original;
        assert!(error < 0.00001, "Error was {}", error);
    }

    #[test]
    fn test_raw_difficulty_values() {
        let pubkey: CompressedPubKey = vec![0x02u8; 33].try_into().unwrap();
        let share_hash: U256 = [0xab; 32].into();

        let report = ShareReport::new(
            pubkey,
            share_hash,
            1_000_000_000_000, // share difficulty
            true,
            1700000000,
            5,
            100,
        );

        assert_eq!(report.share_difficulty, 1_000_000_000_000);
        assert!(report.block_found);
    }
}
