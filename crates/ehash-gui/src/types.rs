use serde::{Deserialize, Serialize};

pub type SlotId = usize;

/// Bitcoin network selection for a slot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Network {
    #[default]
    Regtest,
    Testnet,
    Signet,
    Mainnet,
}

impl Network {
    pub fn display_name(&self) -> &'static str {
        match self {
            Network::Regtest => "Regtest",
            Network::Testnet => "Testnet",
            Network::Signet => "Signet",
            Network::Mainnet => "Mainnet",
        }
    }

    /// Returns the bitcoind CLI flag for this network (empty for mainnet).
    pub fn bitcoind_flag(&self) -> Option<&'static str> {
        match self {
            Network::Regtest => Some("-regtest"),
            Network::Testnet => Some("-testnet"),
            Network::Signet => Some("-signet"),
            Network::Mainnet => None,
        }
    }

    /// Returns the LND `--bitcoin.<network>` flag.
    pub fn lnd_flag(&self) -> &'static str {
        match self {
            Network::Regtest => "--bitcoin.regtest",
            Network::Testnet => "--bitcoin.testnet",
            Network::Signet => "--bitcoin.signet",
            Network::Mainnet => "--bitcoin.mainnet",
        }
    }

    /// Returns the CLN `--network=` value.
    pub fn cln_network(&self) -> &'static str {
        match self {
            Network::Regtest => "regtest",
            Network::Testnet => "testnet",
            Network::Signet => "signet",
            Network::Mainnet => "bitcoin",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ServiceId {
    Bitcoind,
    Pool,
    Lnd,
    Cln,
    Jds,
    Jdc,
    IrohTunnel,
    Translator,
    EhashMint,
    Mujina,
}

impl ServiceId {
    pub const ALL: &[ServiceId] = &[
        ServiceId::Bitcoind,
        ServiceId::Pool,
        ServiceId::Lnd,
        ServiceId::Jds,
        ServiceId::Jdc,
        ServiceId::IrohTunnel,
        ServiceId::Translator,
        ServiceId::EhashMint,
        ServiceId::Mujina,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            ServiceId::Bitcoind => "bitcoind",
            ServiceId::Pool => "pool",
            ServiceId::Lnd => "lnd",
            ServiceId::Cln => "cln",
            ServiceId::Jds => "jds",
            ServiceId::Jdc => "jdc",
            ServiceId::IrohTunnel => "iroh-tunnel",
            ServiceId::Translator => "translator",
            ServiceId::EhashMint => "ehash-mint",
            ServiceId::Mujina => "mujina",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ServiceId::Bitcoind => "Bitcoin Core",
            ServiceId::Pool => "SV2 Pool",
            ServiceId::Lnd => "LND",
            ServiceId::Cln => "Core Lightning",
            ServiceId::Jds => "Job Declarator Server",
            ServiceId::Jdc => "Job Declarator Client",
            ServiceId::IrohTunnel => "Iroh Tunnel",
            ServiceId::Translator => "SV1→SV2 Translator",
            ServiceId::EhashMint => "ehash Mint",
            ServiceId::Mujina => "Mujina Miner",
        }
    }

    /// Returns the cargo package name if this service can be built from the workspace.
    pub fn crate_name(&self) -> Option<&'static str> {
        match self {
            ServiceId::EhashMint => Some("ehash-mint"),
            ServiceId::IrohTunnel => Some("ehash-iroh"),
            _ => None,
        }
    }

    /// Services needed for a remote miner setup (no local node infrastructure).
    pub fn miner_services() -> Vec<ServiceId> {
        vec![ServiceId::IrohTunnel, ServiceId::Translator, ServiceId::Mujina]
    }

    pub fn startup_order() -> Vec<Vec<ServiceId>> {
        vec![
            vec![ServiceId::Bitcoind],
            vec![ServiceId::Pool, ServiceId::Lnd],
            vec![ServiceId::Jds],
            vec![ServiceId::Jdc, ServiceId::IrohTunnel],
            vec![ServiceId::Translator, ServiceId::EhashMint],
            vec![ServiceId::Mujina],
        ]
    }

    /// Returns the default restart policy for this service based on network.
    /// Wallet-bearing services on mainnet/testnet/signet require operator confirmation.
    pub fn default_restart_policy(
        &self,
        network: Network,
    ) -> crate::supervisor::restart_policy::RestartPolicy {
        use crate::supervisor::restart_policy::RestartPolicy;
        match (self, network) {
            (ServiceId::EhashMint, Network::Mainnet | Network::Testnet | Network::Signet) => {
                RestartPolicy::RequireConfirmation
            }
            (_, Network::Mainnet | Network::Testnet | Network::Signet) => {
                RestartPolicy::OnFailure {
                    delay_ms: 5000,
                    max_retries: 3,
                }
            }
            _ => RestartPolicy::OnFailure {
                delay_ms: 2000,
                max_retries: 5,
            },
        }
    }

    /// Grace period for SIGTERM before SIGKILL.
    /// Wallet-bearing services on mainnet/testnet/signet get extended time
    /// for LDK channel state flush.
    pub fn stop_grace_period(&self, network: Network) -> std::time::Duration {
        match (self, network) {
            (ServiceId::EhashMint, Network::Mainnet | Network::Testnet | Network::Signet) => {
                std::time::Duration::from_secs(30)
            }
            _ => std::time::Duration::from_secs(5),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceState {
    Stopped,
    Building,
    Starting,
    Running,
    Stopping,
    Failed(String),
}

impl ServiceState {
    pub fn is_running(&self) -> bool {
        matches!(self, ServiceState::Running)
    }

    pub fn is_transitioning(&self) -> bool {
        matches!(
            self,
            ServiceState::Building | ServiceState::Starting | ServiceState::Stopping
        )
    }
}
