use crate::channels::{KeysetBalance, KeysetLifecycle, WalletState};

pub fn empty_wallet() -> WalletState {
    WalletState {
        total_balance: 0,
        keysets: Vec::new(),
        pending_melt: None,
        tranche_config: None,
        node_info: None,
    }
}

pub fn mock_wallet() -> WalletState {
    WalletState {
        total_balance: 1500,
        keysets: vec![
            KeysetBalance {
                keyset_id: "00abc123".to_string(),
                balance: 1000,
                state: KeysetLifecycle::Active,
                tranche_index: 0,
            },
            KeysetBalance {
                keyset_id: "00def456".to_string(),
                balance: 500,
                state: KeysetLifecycle::Melting,
                tranche_index: 1,
            },
        ],
        pending_melt: None,
        tranche_config: None,
        node_info: None,
    }
}
