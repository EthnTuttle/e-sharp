//! Bitcoin RPC client wrapper.

use bitcoin::hashes::Hash;
use bitcoincore_rpc::{Auth, Client, RpcApi};
use tracing::{debug, info};

use super::BitcoinRpcConfig;

/// Error type for Bitcoin RPC operations.
#[derive(Debug, thiserror::Error)]
pub enum BitcoinRpcError {
    #[error("RPC connection failed: {0}")]
    Connection(String),

    #[error("RPC call failed: {0}")]
    Rpc(#[from] bitcoincore_rpc::Error),

    #[error("Block not found at height {0}")]
    BlockNotFound(u64),

    #[error("Failed to decode RPC response: {0}")]
    Decode(String),
}

/// The chain tip as seen by our Bitcoin node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChainTipInfo {
    /// Absolute block height of the tip.
    pub height: u64,
    /// Block hash of the tip, in internal (little-endian) byte order.
    pub block_hash: [u8; 32],
    /// Compact target (nBits) of the tip.
    pub n_bits: u32,
    /// Difficulty of the tip, relative to difficulty-1.
    pub difficulty: f64,
}

/// Bitcoin RPC client for querying blockchain state.
///
/// Used for:
/// - Tracking block confirmations
/// - Detecting orphaned blocks
/// - Querying coinbase values
pub struct BitcoinRpcClient {
    client: Client,
}

impl BitcoinRpcClient {
    /// Create a new Bitcoin RPC client.
    pub fn new(config: &BitcoinRpcConfig) -> Result<Self, BitcoinRpcError> {
        let url = config.url();
        let (user, password) = config.auth_credentials();
        let auth = Auth::UserPass(user, password);

        let client =
            Client::new(&url, auth).map_err(|e| BitcoinRpcError::Connection(e.to_string()))?;

        info!(url = %url, "Connected to Bitcoin RPC");

        Ok(Self { client })
    }

    /// Get the current block count (chain height).
    pub fn get_block_count(&self) -> Result<u64, BitcoinRpcError> {
        let count = self.client.get_block_count()?;
        debug!(block_count = count, "Got block count");
        Ok(count)
    }

    /// Get the chain tip's height, hash, nBits, and difficulty.
    ///
    /// This is the mint's own view of the chain, independent of the Sv2
    /// `ChainTipUpdate` stream from JDC. It lets the mint detect a difficulty
    /// retarget even when JDC is disconnected or running a build that predates
    /// nBits on the wire.
    ///
    /// Two calls: `getblockchaininfo` for height and best-block hash, then
    /// `getblockheader` for that block's nBits (which `getblockchaininfo` does not
    /// report). The header is authoritative for the epoch.
    pub fn get_chain_tip_info(&self) -> Result<ChainTipInfo, BitcoinRpcError> {
        let info = self.client.get_blockchain_info()?;
        let header = self.client.get_block_header_info(&info.best_block_hash)?;

        let n_bits = parse_n_bits_hex(&header.bits)?;

        let tip = ChainTipInfo {
            height: info.blocks,
            block_hash: *info.best_block_hash.as_raw_hash().as_byte_array(),
            n_bits,
            difficulty: header.difficulty,
        };

        debug!(
            height = tip.height,
            n_bits = format_args!("0x{:08x}", tip.n_bits),
            difficulty = tip.difficulty,
            "Got chain tip info"
        );

        Ok(tip)
    }

    /// Get the block hash at a specific height.
    pub fn get_block_hash(&self, height: u64) -> Result<[u8; 32], BitcoinRpcError> {
        let hash = self.client.get_block_hash(height)?;
        let bytes: [u8; 32] = *hash.as_raw_hash().as_byte_array();
        debug!(height = height, hash = %hash, "Got block hash");
        Ok(bytes)
    }

    /// Check whether a block hash exists in the canonical (main) chain.
    ///
    /// Uses `getblockheader` to look up the block by hash. Returns `true` if the block
    /// is confirmed in the main chain (confirmations ≥ 1), `false` if orphaned
    /// (confirmations = -1 in Bitcoin Core's encoding), and an error only for unexpected
    /// RPC failures.
    ///
    /// This is used for orphan detection instead of `get_block_hash(height)` because
    /// the height reported by JDC is a relative counter starting at 0, not the absolute
    /// Bitcoin block height.
    pub fn is_block_in_chain(&self, block_hash: &[u8; 32]) -> Result<bool, BitcoinRpcError> {
        let hash = bitcoin::BlockHash::from_raw_hash(
            bitcoin::hashes::sha256d::Hash::from_byte_array(*block_hash),
        );

        match self.client.get_block_header_info(&hash) {
            Ok(info) => {
                // confirmations == -1 means the block is not in the main chain (orphan).
                // confirmations >= 1 means the block is confirmed in the main chain.
                Ok(info.confirmations >= 1)
            }
            Err(bitcoincore_rpc::Error::JsonRpc(bitcoincore_rpc::jsonrpc::Error::Rpc(ref e)))
                if e.code == -5 =>
            {
                // Error -5 = "Block not found" — block is neither in chain nor in orphan pool.
                // Treat as orphaned.
                debug!(
                    block_hash = %hash,
                    "Block not found in Bitcoin node — treating as orphaned"
                );
                Ok(false)
            }
            Err(e) => Err(BitcoinRpcError::Rpc(e)),
        }
    }

    /// Get the coinbase value from a block.
    ///
    /// Returns the total value of all outputs in the coinbase transaction
    /// (block reward + transaction fees).
    pub fn get_coinbase_value(&self, block_hash: &[u8; 32]) -> Result<u64, BitcoinRpcError> {
        let hash = bitcoin::BlockHash::from_raw_hash(
            bitcoin::hashes::sha256d::Hash::from_byte_array(*block_hash),
        );

        let block = self.client.get_block(&hash)?;

        // Coinbase tx is always the first transaction
        let coinbase_tx =
            block
                .txdata
                .first()
                .ok_or(BitcoinRpcError::Rpc(bitcoincore_rpc::Error::JsonRpc(
                    bitcoincore_rpc::jsonrpc::Error::Rpc(
                        bitcoincore_rpc::jsonrpc::error::RpcError {
                            code: -1,
                            message: "Block has no transactions".to_string(),
                            data: None,
                        },
                    ),
                )))?;

        // Sum all outputs (block reward + fees)
        let total_sats: u64 = coinbase_tx
            .output
            .iter()
            .map(|output| output.value.to_sat())
            .sum();

        debug!(
            block_hash = %hash,
            coinbase_sats = total_sats,
            "Queried coinbase value"
        );

        Ok(total_sats)
    }
}

/// Parse the `bits` field of a block header into a compact target.
///
/// Core reports it as unprefixed big-endian hex (e.g. `"17031abc"`). We parse the
/// consensus value verbatim rather than recomputing it from `difficulty`, which is
/// a lossy float. Split out from [`BitcoinRpcClient::get_chain_tip_info`] so it is
/// testable without a live bitcoind.
fn parse_n_bits_hex(bits: &str) -> Result<u32, BitcoinRpcError> {
    u32::from_str_radix(bits, 16).map_err(|e| {
        BitcoinRpcError::Decode(format!("invalid nBits hex {bits:?} in block header: {e}"))
    })
}

impl std::fmt::Debug for BitcoinRpcClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BitcoinRpcClient").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_n_bits_hex_mainnet_values() {
        // Real mainnet header `bits` strings, as Core renders them.
        assert_eq!(parse_n_bits_hex("17031abc").unwrap(), 0x1703_1abc);
        assert_eq!(parse_n_bits_hex("1702f0d1").unwrap(), 0x1702_f0d1);
        // Genesis / regtest limit.
        assert_eq!(parse_n_bits_hex("1d00ffff").unwrap(), 0x1d00_ffff);
        assert_eq!(parse_n_bits_hex("207fffff").unwrap(), 0x207f_ffff);
    }

    #[test]
    fn test_parse_n_bits_hex_is_not_difficulty_derived() {
        // Two distinct compact targets must stay distinct after parsing — the
        // reason we read `bits` verbatim instead of recomputing from the lossy
        // `difficulty` float.
        assert_ne!(
            parse_n_bits_hex("17031abc").unwrap(),
            parse_n_bits_hex("1702f0d1").unwrap()
        );
    }

    #[test]
    fn test_parse_n_bits_hex_rejects_malformed() {
        // A 0x prefix is not what Core sends; accepting it would mask a format change.
        assert!(parse_n_bits_hex("0x17031abc").is_err());
        assert!(parse_n_bits_hex("").is_err());
        assert!(parse_n_bits_hex("nothex").is_err());
        // Wider than u32 must fail loudly rather than silently truncate.
        assert!(parse_n_bits_hex("17031abcde").is_err());
    }

    #[test]
    fn test_parse_n_bits_hex_never_yields_zero_for_valid_targets() {
        // 0 is the "unknown nBits" sentinel on the wire and in the DB, so a
        // successfully parsed real target must never collide with it.
        for bits in ["17031abc", "1702f0d1", "1d00ffff", "207fffff"] {
            assert_ne!(
                parse_n_bits_hex(bits).unwrap(),
                0,
                "bits {bits} parsed to 0"
            );
        }
    }

    // The remaining tests require a running bitcoind, so they're ignored by default.
    // Run with: cargo test -p ehash-mint -- --ignored

    #[test]
    #[ignore]
    fn test_connect_to_regtest() {
        let config = BitcoinRpcConfig::default();
        let client = BitcoinRpcClient::new(&config).expect("Failed to connect");
        let count = client.get_block_count().expect("Failed to get block count");
        println!("Block count: {}", count);
    }

    #[test]
    #[ignore]
    fn test_get_block_hash() {
        let config = BitcoinRpcConfig::default();
        let client = BitcoinRpcClient::new(&config).expect("Failed to connect");
        let hash = client
            .get_block_hash(0)
            .expect("Failed to get genesis hash");
        println!("Genesis hash: {}", hex::encode(hash));
    }

    #[test]
    #[ignore]
    fn test_get_coinbase_value() {
        let config = BitcoinRpcConfig::default();
        let client = BitcoinRpcClient::new(&config).expect("Failed to connect");
        // Get genesis block hash and query its coinbase value
        let hash = client
            .get_block_hash(0)
            .expect("Failed to get genesis hash");
        let value = client
            .get_coinbase_value(&hash)
            .expect("Failed to get coinbase value");
        println!("Genesis coinbase value: {} sats", value);
        // Regtest genesis block has 50 BTC coinbase
        assert_eq!(value, 50_0000_0000);
    }
}
