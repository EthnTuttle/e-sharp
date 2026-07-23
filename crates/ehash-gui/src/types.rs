use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ServiceId {
    Bitcoind,
    EhashMint,
    Jdc,
    Translator,
    IrohTunnel,
}

impl ServiceId {
    pub const ALL: &[ServiceId] = &[
        ServiceId::Bitcoind,
        ServiceId::EhashMint,
        ServiceId::Jdc,
        ServiceId::Translator,
        ServiceId::IrohTunnel,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            ServiceId::Bitcoind => "bitcoind",
            ServiceId::EhashMint => "ehash-mint",
            ServiceId::Jdc => "jdc",
            ServiceId::Translator => "translator",
            ServiceId::IrohTunnel => "iroh-tunnel",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ServiceId::Bitcoind => "Bitcoin Core",
            ServiceId::EhashMint => "ehash Mint",
            ServiceId::Jdc => "JDC (Job Declarator)",
            ServiceId::Translator => "SV1→SV2 Translator",
            ServiceId::IrohTunnel => "Iroh Tunnel",
        }
    }

    pub fn default_unit_name(&self) -> &'static str {
        match self {
            ServiceId::Bitcoind => "bitcoind.service",
            ServiceId::EhashMint => "ehash-mint.service",
            ServiceId::Jdc => "ehash-jdc.service",
            ServiceId::Translator => "ehash-translator.service",
            ServiceId::IrohTunnel => "iroh-tunnel.service",
        }
    }

    pub fn startup_order() -> Vec<Vec<ServiceId>> {
        vec![
            vec![ServiceId::Bitcoind],
            vec![ServiceId::EhashMint, ServiceId::IrohTunnel],
            vec![ServiceId::Jdc],
            vec![ServiceId::Translator],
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
    /// Remote host is offline or the SSH transport errored — we cannot
    /// determine or control this (remote) service. Distinct from Stopped.
    Unreachable,
}

impl ServiceState {
    pub fn is_running(&self) -> bool {
        matches!(self, ServiceState::Running)
    }

    pub fn can_start(&self) -> bool {
        matches!(self, ServiceState::Stopped | ServiceState::Failed(_))
    }

    pub fn can_stop(&self) -> bool {
        matches!(self, ServiceState::Running)
    }
}
