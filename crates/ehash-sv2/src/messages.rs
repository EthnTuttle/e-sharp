//! Ehash Sv2 extension messages.
//!
//! Defines the custom Sv2 messages used for reporting mining shares
//! from JDC to the ehash-mint daemon.
//!
//! # Message Types
//! - `ShareReport` (0x00): Regular share submission
//! - `BlockFoundReport` (0x01): Share that found a valid Bitcoin block
//! - `RegisterChannelPubkey` (0x02): Register hpub for a channel
//! - `ChainTipUpdate` (0x03): New chain tip notification for keyset lifecycle
//! - `MintConnectionSetup` (0x04): Mint→JDC setup message sent after handshake
//!
//! # Design
//! - Fire-and-forget: JDC sends, mint processes, no ack/error responses
//! - `difficulty_ratio` is pre-computed as `share_difficulty / network_difficulty`
//! - Block found status is encoded in the message type (not a field)

use binary_sv2::{self, B0255, CompressedPubKey, Deserialize, Serialize, U256};
use core::fmt;

/// Custom extension type for ehash messages.
///
/// We use extension_type 0x0100 (256) to avoid conflicts with standard
/// Sv2 extensions (0x0001 = Extensions Negotiation, 0x0002 = Worker Hashrate).
pub const EHASH_EXTENSION_TYPE: u16 = 0x0100;

/// Message type for ShareReport (regular share, no block found).
pub const MSG_TYPE_SHARE_REPORT: u8 = 0x00;

/// Message type for BlockFoundReport (share that found a block).
pub const MSG_TYPE_BLOCK_FOUND_REPORT: u8 = 0x01;

/// Message type for RegisterChannelPubkey (register hpub for a channel).
pub const MSG_TYPE_REGISTER_CHANNEL_PUBKEY: u8 = 0x02;

/// Message type for ChainTipUpdate (new chain tip notification).
pub const MSG_TYPE_CHAIN_TIP_UPDATE: u8 = 0x03;

/// Message type for MintConnectionSetup (sent from mint to JDC after handshake).
pub const MSG_TYPE_MINT_CONNECTION_SETUP: u8 = 0x04;

/// Channel bit for share report (connection-level, not channel-specific).
pub const CHANNEL_BIT_SHARE_REPORT: bool = false;

/// Channel bit for block found report (connection-level, not channel-specific).
pub const CHANNEL_BIT_BLOCK_FOUND_REPORT: bool = false;

/// Channel bit for register channel pubkey (connection-level).
pub const CHANNEL_BIT_REGISTER_CHANNEL_PUBKEY: bool = false;

/// Channel bit for chain tip update (connection-level).
pub const CHANNEL_BIT_CHAIN_TIP_UPDATE: bool = false;

/// Channel bit for mint connection setup (connection-level).
pub const CHANNEL_BIT_MINT_CONNECTION_SETUP: bool = false;

/// Size of ShareReport/BlockFoundReport on the wire (73 bytes).
/// 33 (pubkey) + 32 (share_hash) + 8 (difficulty_ratio as f64)
pub const SHARE_REPORT_SIZE: usize = 73;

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
/// | difficulty_ratio  | 8      | share_difficulty / network_difficulty    |
/// +-------------------+--------+------------------------------------------+
/// | Total             | 73     |                                          |
/// +-------------------+--------+------------------------------------------+
/// ```
///
/// The `difficulty_ratio` is the pre-computed ratio of share difficulty to
/// network difficulty. This is what the mint uses to calculate the ecash amount:
/// `amount = difficulty_ratio * base_reward * multiplier`
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ShareReport<'decoder> {
    /// Miner's compressed secp256k1 public key (33 bytes).
    /// This is the hpub parsed from the miner's user_identity.
    pub pubkey: CompressedPubKey<'decoder>,
    /// SHA256d hash of the share (32 bytes).
    /// Used for deduplication.
    pub share_hash: U256<'decoder>,
    /// Pre-computed difficulty ratio: share_difficulty / network_difficulty.
    /// Stored as raw f64 bits (IEEE 754).
    pub difficulty_ratio: u64,
}

impl<'a> ShareReport<'a> {
    /// Create a new ShareReport.
    ///
    /// # Arguments
    /// * `pubkey` - Miner's compressed secp256k1 public key (33 bytes)
    /// * `share_hash` - SHA256d hash of the share (32 bytes)
    /// * `difficulty_ratio` - Pre-computed share_difficulty / network_difficulty
    pub fn new(pubkey: CompressedPubKey<'a>, share_hash: U256<'a>, difficulty_ratio: f64) -> Self {
        Self {
            pubkey,
            share_hash,
            difficulty_ratio: difficulty_ratio.to_bits(),
        }
    }

    /// Get the difficulty ratio as f64.
    pub fn difficulty_ratio(&self) -> f64 {
        f64::from_bits(self.difficulty_ratio)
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
            "ShareReport(pubkey={}..., hash={}..., ratio={:.2e})",
            pubkey_hex,
            share_hash_hex,
            self.difficulty_ratio(),
        )
    }
}

/// Block found report sent from JDC to ehash-mint.
///
/// Identical to ShareReport but indicates a share that found a valid Bitcoin block.
/// The message type (0x01) encodes that this is a block-finding share.
///
/// # Wire Format
/// Same as ShareReport (73 bytes).
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct BlockFoundReport<'decoder> {
    /// Miner's compressed secp256k1 public key (33 bytes).
    pub pubkey: CompressedPubKey<'decoder>,
    /// SHA256d hash of the share (32 bytes).
    pub share_hash: U256<'decoder>,
    /// Pre-computed difficulty ratio: share_difficulty / network_difficulty.
    pub difficulty_ratio: u64,
}

impl<'a> BlockFoundReport<'a> {
    /// Create a new BlockFoundReport.
    pub fn new(pubkey: CompressedPubKey<'a>, share_hash: U256<'a>, difficulty_ratio: f64) -> Self {
        Self {
            pubkey,
            share_hash,
            difficulty_ratio: difficulty_ratio.to_bits(),
        }
    }

    /// Get the difficulty ratio as f64.
    pub fn difficulty_ratio(&self) -> f64 {
        f64::from_bits(self.difficulty_ratio)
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

impl fmt::Display for BlockFoundReport<'_> {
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
            "BlockFoundReport(pubkey={}..., hash={}..., ratio={:.2e}) 💰",
            pubkey_hex,
            share_hash_hex,
            self.difficulty_ratio(),
        )
    }
}

/// Register a pubkey for an already-opened channel.
///
/// Sent from translator to JDC after `mining.authorize` is received,
/// to associate the miner's hpub with their channel for ehash token issuance.
///
/// This message solves the timing problem where the channel must be opened
/// before the miner's authorize message is received (to provide extranonce
/// in the subscribe response), but the hpub is only known after authorize.
///
/// # Wire Format
/// ```text
/// +------------+--------+--------------------------------+
/// | Field      | Bytes  | Description                    |
/// +------------+--------+--------------------------------+
/// | channel_id | 4      | Channel ID (little-endian u32) |
/// | pubkey     | 33     | Compressed secp256k1 pubkey    |
/// +------------+--------+--------------------------------+
/// | Total      | 37     |                                |
/// +------------+--------+--------------------------------+
/// ```
///
/// # Timing
/// JDC must receive this message within 5 seconds of channel open,
/// otherwise the downstream is disconnected. Shares received before
/// this message are buffered and processed once the pubkey is registered.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct RegisterChannelPubkey<'decoder> {
    /// Channel ID to associate with this pubkey.
    pub channel_id: u32,
    /// Miner's compressed secp256k1 public key (33 bytes).
    /// This is the hpub parsed from the miner's authorize request.
    pub pubkey: CompressedPubKey<'decoder>,
}

impl<'a> RegisterChannelPubkey<'a> {
    /// Create a new RegisterChannelPubkey message.
    ///
    /// # Arguments
    /// * `channel_id` - The channel ID to associate with this pubkey
    /// * `pubkey` - Miner's compressed secp256k1 public key (33 bytes)
    pub fn new(channel_id: u32, pubkey: CompressedPubKey<'a>) -> Self {
        Self { channel_id, pubkey }
    }

    /// Get the pubkey bytes as a slice.
    pub fn pubkey_bytes(&self) -> &[u8] {
        self.pubkey.inner_as_ref()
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

impl fmt::Display for RegisterChannelPubkey<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pubkey_hex: String = self
            .pubkey
            .inner_as_ref()
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();

        write!(
            f,
            "RegisterChannelPubkey(channel_id={}, pubkey={}...)",
            self.channel_id, pubkey_hex
        )
    }
}

/// Chain tip update sent from JDC to ehash-mint.
///
/// This message notifies the mint of new chain tips for keyset lifecycle
/// management. It is derived from `SetNewPrevHash` messages from the
/// Template Provider.
///
/// The mint uses these updates to:
/// 1. Track block confirmations for keysets in CALCULATING state
/// 2. Detect block orphans (reorgs) for orphan bucketing
/// 3. Trigger keyset state transitions when confirmations are reached
///
/// # Wire Format
/// ```text
/// +-------------------+--------+------------------------------------------+
/// | Field             | Bytes  | Description                              |
/// +-------------------+--------+------------------------------------------+
/// | prev_hash         | 32     | Previous block hash (new chain tip)      |
/// | height            | 8      | Current block height (little-endian u64) |
/// +-------------------+--------+------------------------------------------+
/// | Total             | 40     |                                          |
/// +-------------------+--------+------------------------------------------+
/// ```
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ChainTipUpdate<'decoder> {
    /// Previous block hash (32 bytes).
    /// This is the hash of the block that is now the chain tip.
    pub prev_hash: U256<'decoder>,
    /// Current block height.
    pub height: u64,
}

impl<'a> ChainTipUpdate<'a> {
    /// Create a new ChainTipUpdate message.
    ///
    /// # Arguments
    /// * `prev_hash` - The previous block hash (new chain tip)
    /// * `height` - The current block height
    pub fn new(prev_hash: U256<'a>, height: u64) -> Self {
        Self { prev_hash, height }
    }

    /// Get the prev_hash bytes as a slice.
    pub fn prev_hash_bytes(&self) -> &[u8] {
        self.prev_hash.inner_as_ref()
    }

    /// Get the prev_hash as a hex string (big-endian for display).
    pub fn prev_hash_hex(&self) -> String {
        self.prev_hash
            .inner_as_ref()
            .iter()
            .rev()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Get the prev_hash as a fixed-size array.
    pub fn prev_hash_array(&self) -> [u8; 32] {
        let bytes = self.prev_hash.inner_as_ref();
        let mut arr = [0u8; 32];
        arr.copy_from_slice(bytes);
        arr
    }
}

impl fmt::Display for ChainTipUpdate<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hash_hex: String = self
            .prev_hash
            .inner_as_ref()
            .iter()
            .rev()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();

        write!(
            f,
            "ChainTipUpdate(height={}, prev_hash={}...)",
            self.height, hash_hex
        )
    }
}

/// Setup message sent from mint to JDC immediately after the Noise handshake.
///
/// Contains the scriptPubKey the JDC should use for coinbase outputs in
/// solo-mining mode. The mint's LDK wallet is the sole authority for this
/// address — no separate config in the JDC.
///
/// # Wire Format
/// ```text
/// +-------------------+--------+------------------------------------------+
/// | Field             | Bytes  | Description                              |
/// +-------------------+--------+------------------------------------------+
/// | coinbase_script   | 1+N    | B0255: length-prefixed scriptPubKey bytes|
/// +-------------------+--------+------------------------------------------+
/// ```
///
/// - P2WPKH = 22 bytes, P2TR = 34 bytes — both fit B0255 comfortably.
/// - Sent Mint → JDC; the only mint-to-JDC message in the protocol.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MintConnectionSetup<'decoder> {
    /// The scriptPubKey bytes the JDC should use for coinbase outputs.
    pub coinbase_script: B0255<'decoder>,
}

impl<'a> MintConnectionSetup<'a> {
    /// Create a new MintConnectionSetup from raw script bytes.
    pub fn new(script_bytes: B0255<'a>) -> Self {
        Self {
            coinbase_script: script_bytes,
        }
    }

    /// Get the coinbase scriptPubKey bytes as a slice.
    pub fn coinbase_script_bytes(&self) -> &[u8] {
        self.coinbase_script.inner_as_ref()
    }
}

impl fmt::Display for MintConnectionSetup<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "MintConnectionSetup(script_len={})",
            self.coinbase_script.inner_as_ref().len()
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

        let ratio = 0.000001; // 1e-6 difficulty ratio
        let report = ShareReport::new(pubkey, share_hash, ratio);

        // Check difficulty ratio round-trip
        let recovered = report.difficulty_ratio();
        assert!(
            (recovered - ratio).abs() < 1e-15,
            "Ratio mismatch: {} vs {}",
            recovered,
            ratio
        );
    }

    #[test]
    fn test_block_found_report_creation() {
        let pubkey: CompressedPubKey = vec![0x03u8; 33].try_into().unwrap();
        let share_hash: U256 = [0xcd; 32].into();

        let ratio = 1.0; // Block found, ratio is 1.0 (share_diff == network_diff)
        let report = BlockFoundReport::new(pubkey, share_hash, ratio);

        assert!((report.difficulty_ratio() - 1.0).abs() < 1e-15);
    }

    #[test]
    fn test_difficulty_ratio_precision() {
        // Test various difficulty ratios
        let test_ratios: [f64; 7] = [
            1e-15, // Very small share
            1e-10, 1e-6, 0.001, 0.5, 1.0, // Exactly network difficulty
            2.0, // Twice network difficulty (block found scenario)
        ];

        for &ratio in &test_ratios {
            let bits = ratio.to_bits();
            let recovered = f64::from_bits(bits);
            assert_eq!(ratio, recovered, "f64 bits round-trip failed for {}", ratio);
        }
    }

    #[test]
    fn test_share_report_size() {
        // Verify the expected wire size
        // pubkey: 33 bytes
        // share_hash: 32 bytes
        // difficulty_ratio: 8 bytes (u64 storing f64 bits)
        // Total: 73 bytes
        assert_eq!(SHARE_REPORT_SIZE, 73);
    }

    #[test]
    fn test_display_formatting() {
        let pubkey: CompressedPubKey = vec![0x02u8; 33].try_into().unwrap();
        let share_hash: U256 = [0xab; 32].into();

        let report = ShareReport::new(pubkey, share_hash, 1e-6);
        let display = format!("{}", report);

        assert!(display.contains("ShareReport"));
        assert!(display.contains("0202020202020202")); // First 8 bytes of pubkey
    }

    #[test]
    fn test_block_found_display() {
        let pubkey: CompressedPubKey = vec![0x03u8; 33].try_into().unwrap();
        let share_hash: U256 = [0xef; 32].into();

        let report = BlockFoundReport::new(pubkey, share_hash, 1.0);
        let display = format!("{}", report);

        assert!(display.contains("BlockFoundReport"));
        assert!(display.contains("💰"));
    }

    #[test]
    fn test_mint_connection_setup_p2wpkh() {
        // 22-byte P2WPKH scriptPubKey: OP_0 OP_PUSH20 <20 bytes>
        let script_bytes: Vec<u8> = {
            let mut v = vec![0x00, 0x14];
            v.extend_from_slice(&[0xabu8; 20]);
            v
        };
        let b0255: B0255 = script_bytes.clone().try_into().unwrap();
        let msg = MintConnectionSetup::new(b0255);

        assert_eq!(msg.coinbase_script_bytes(), script_bytes.as_slice());
        let display = format!("{}", msg);
        assert!(display.contains("22"));
    }

    #[test]
    fn test_mint_connection_setup_p2tr() {
        // 34-byte P2TR scriptPubKey: OP_1 OP_PUSH32 <32 bytes>
        let script_bytes: Vec<u8> = {
            let mut v = vec![0x51, 0x20];
            v.extend_from_slice(&[0xcdu8; 32]);
            v
        };
        let b0255: B0255 = script_bytes.clone().try_into().unwrap();
        let msg = MintConnectionSetup::new(b0255);

        assert_eq!(msg.coinbase_script_bytes().len(), 34);
        assert_eq!(msg.coinbase_script_bytes(), script_bytes.as_slice());
    }
}
