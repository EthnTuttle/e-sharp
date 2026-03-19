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
        let auth = Auth::UserPass(config.user.clone(), config.password.clone());

        let client =
            Client::new(&url, auth).map_err(|e| BitcoinRpcError::Connection(e.to_string()))?;

        info!(url = %url, "Connected to Bitcoin RPC");

        Ok(Self { client })
    }

    /// Get the current block count (chain height).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn get_block_count(&self) -> Result<u64, BitcoinRpcError> {
        let count = self.client.get_block_count()?;
        debug!(block_count = count, "Got block count");
        Ok(count)
    }

    /// Get the block hash at a specific height.
    pub fn get_block_hash(&self, height: u64) -> Result<[u8; 32], BitcoinRpcError> {
        let hash = self.client.get_block_hash(height)?;
        let bytes: [u8; 32] = *hash.as_raw_hash().as_byte_array();
        debug!(height = height, hash = %hash, "Got block hash");
        Ok(bytes)
    }

    /// Get the best (tip) block hash.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn get_best_block_hash(&self) -> Result<[u8; 32], BitcoinRpcError> {
        let hash = self.client.get_best_block_hash()?;
        let bytes: [u8; 32] = *hash.as_raw_hash().as_byte_array();
        debug!(hash = %hash, "Got best block hash");
        Ok(bytes)
    }

    /// Check if a block hash is the canonical block at its height.
    ///
    /// Returns `true` if the block is in the main chain, `false` if orphaned.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn is_block_in_chain(
        &self,
        block_hash: &[u8; 32],
        expected_height: u64,
    ) -> Result<bool, BitcoinRpcError> {
        let canonical_hash = self.get_block_hash(expected_height)?;
        Ok(canonical_hash == *block_hash)
    }

    /// Get the number of confirmations for a block.
    ///
    /// Returns `None` if the block is not in the main chain (orphaned).
    #[cfg(any(test, feature = "test-utils"))]
    pub fn get_block_confirmations(
        &self,
        block_hash: &[u8; 32],
    ) -> Result<Option<u64>, BitcoinRpcError> {
        let hash = bitcoin::BlockHash::from_raw_hash(
            bitcoin::hashes::sha256d::Hash::from_byte_array(*block_hash),
        );

        match self.client.get_block_header_info(&hash) {
            Ok(info) => {
                if info.confirmations < 0 {
                    // Negative confirmations means orphaned
                    Ok(None)
                } else {
                    Ok(Some(info.confirmations as u64))
                }
            }
            Err(e) => {
                // Check if this is a "block not found" error
                let err_str = e.to_string();
                if err_str.contains("Block not found") || err_str.contains("-5") {
                    Ok(None)
                } else {
                    Err(e.into())
                }
            }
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

impl std::fmt::Debug for BitcoinRpcClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BitcoinRpcClient").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // These tests require a running bitcoind, so they're ignored by default.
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
