use serde::{Deserialize, Serialize};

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

    /// Returns the real systemd user unit name for this service.
    pub fn default_unit_name(&self) -> &'static str {
        match self {
            ServiceId::Bitcoind => "bitcoind.service",
            ServiceId::Pool => "pool-sv2.service",
            ServiceId::Lnd => "lnd.service",
            ServiceId::Cln => "cln.service",
            ServiceId::Jds => "jd-server.service",
            ServiceId::Jdc => "ehash-jdc.service",
            ServiceId::IrohTunnel => "iroh-tunnel.service",
            ServiceId::Translator => "ehash-translator.service",
            ServiceId::EhashMint => "ehash-mint.service",
            ServiceId::Mujina => "mujina-minerd.service",
        }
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

    pub fn can_start(&self) -> bool {
        matches!(self, ServiceState::Stopped | ServiceState::Failed(_))
    }

    pub fn can_stop(&self) -> bool {
        matches!(self, ServiceState::Running)
    }
}
