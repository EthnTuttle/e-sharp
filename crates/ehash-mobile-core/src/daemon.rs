use crate::error::Error;
use crate::types::{MeltRequest, MeltResult, MiningStatus, PairAck, PairRequest, TokenBalance};

pub struct DaemonConnection {
    node_id: String,
    connected: bool,
}

impl DaemonConnection {
    pub fn new(node_id: String) -> Self {
        Self { node_id, connected: false }
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    pub async fn connect(&mut self) -> Result<(), Error> {
        tracing::info!(node_id = %self.node_id, "Connecting to daemon (stub)");
        self.connected = true;
        Ok(())
    }

    pub async fn pair(&self, request: PairRequest) -> Result<PairAck, Error> {
        if !self.connected {
            return Err(Error::Connection("Not connected".to_string()));
        }
        tracing::info!(hpub = %request.hpub, "Pairing with daemon (stub)");
        Ok(PairAck {
            daemon_name: "ehash-daemon".to_string(),
            status: MiningStatus {
                is_mining: false,
                hashrate: 0.0,
                shares_submitted: 0,
                uptime_secs: 0,
                upstream: None,
                mode: "pool".to_string(),
            },
        })
    }

    pub async fn get_mining_status(&self) -> Result<MiningStatus, Error> {
        if !self.connected {
            return Err(Error::Connection("Not connected".to_string()));
        }
        Ok(MiningStatus {
            is_mining: false,
            hashrate: 0.0,
            shares_submitted: 0,
            uptime_secs: 0,
            upstream: None,
            mode: "pool".to_string(),
        })
    }

    pub async fn get_tokens(&self) -> Result<TokenBalance, Error> {
        if !self.connected {
            return Err(Error::Connection("Not connected".to_string()));
        }
        Ok(TokenBalance { total_ehash: 0, tranches: vec![], estimated_sats: 0 })
    }

    pub async fn melt(&self, _request: MeltRequest) -> Result<MeltResult, Error> {
        if !self.connected {
            return Err(Error::Connection("Not connected".to_string()));
        }
        Err(Error::Wallet("Melt not yet implemented".to_string()))
    }

    pub fn disconnect(&mut self) {
        self.connected = false;
    }
}
