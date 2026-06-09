use serde::{Deserialize, Serialize};

pub type SlotId = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ServiceId {
    Bitcoind,
    Pool,
    Lnd,
    Cln,
    Jds,
    Jdc,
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
            ServiceId::Translator => "SV1→SV2 Translator",
            ServiceId::EhashMint => "ehash Mint",
            ServiceId::Mujina => "Mujina Miner",
        }
    }

    pub fn startup_order() -> Vec<Vec<ServiceId>> {
        vec![
            vec![ServiceId::Bitcoind],
            vec![ServiceId::Pool, ServiceId::Lnd],
            vec![ServiceId::Jds],
            vec![ServiceId::Jdc],
            vec![ServiceId::Translator, ServiceId::EhashMint],
            vec![ServiceId::Mujina],
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceState {
    Stopped,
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
        matches!(self, ServiceState::Starting | ServiceState::Stopping)
    }
}
