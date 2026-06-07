use crate::types::TokenBalance;

pub struct EhashWallet {
    total_ehash: u64,
}

impl EhashWallet {
    pub fn new() -> Self {
        Self { total_ehash: 0 }
    }

    pub fn balance(&self) -> TokenBalance {
        TokenBalance {
            total_ehash: self.total_ehash,
            tranches: vec![],
            estimated_sats: 0,
        }
    }

    pub fn receive_tokens(&mut self, ehash_amount: u64, _tranche_index: usize) {
        self.total_ehash += ehash_amount;
    }
}

impl Default for EhashWallet {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_wallet_empty() {
        let wallet = EhashWallet::new();
        assert_eq!(wallet.balance().total_ehash, 0);
    }

    #[test]
    fn test_receive_tokens() {
        let mut wallet = EhashWallet::new();
        wallet.receive_tokens(1000, 0);
        assert_eq!(wallet.balance().total_ehash, 1000);
        wallet.receive_tokens(500, 1);
        assert_eq!(wallet.balance().total_ehash, 1500);
    }
}
