use crate::channels::WalletState;

pub fn empty_wallet() -> WalletState {
    WalletState {
        total_balance: 0,
        keysets: Vec::new(),
        tranches: Vec::new(),
        pending_melt: None,
        tranche_config: None,
        node_info: None,
        ldk_action_result: None,
    }
}
