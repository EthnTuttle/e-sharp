//! Configuration utilities

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Config {
    pub network: Network,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub enum Network {
    #[default]
    Regtest,
    Testnet,
    Mainnet,
}
