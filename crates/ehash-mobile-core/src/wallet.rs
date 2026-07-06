//! Ehash wallet — local token storage and melt operations.

use crate::types::{KeysetStateInfo, TokenBalance, TrancheBalance};
use std::collections::HashMap;

/// Token holding for a specific keyset.
#[derive(Debug, Clone)]
struct KeysetHolding {
    keyset_id: String,
    tranche_index: usize,
    ehash_amount: u64,
}

/// Ehash wallet managing local token state.
pub struct EhashWallet {
    /// Tokens grouped by keyset_id
    holdings: HashMap<String, KeysetHolding>,
}

impl EhashWallet {
    pub fn new() -> Self {
        Self {
            holdings: HashMap::new(),
        }
    }

    /// Get the current token balance summary.
    pub fn balance(&self) -> TokenBalance {
        let total_ehash: u64 = self.holdings.values().map(|h| h.ehash_amount).sum();

        // Group by tranche
        let mut tranche_map: HashMap<usize, u64> = HashMap::new();
        for holding in self.holdings.values() {
            *tranche_map.entry(holding.tranche_index).or_default() += holding.ehash_amount;
        }

        let tranches: Vec<TrancheBalance> = tranche_map
            .into_iter()
            .map(|(tranche_index, ehash)| TrancheBalance {
                tranche_index: tranche_index as u32,
                ehash,
                keyset_state: KeysetStateInfo::Active, // Updated externally
                estimated_sats: 0, // Computed when keyset ratio is known
            })
            .collect();

        TokenBalance {
            total_ehash,
            tranches,
            estimated_sats: 0,
        }
    }

    /// Record received tokens for a specific keyset.
    pub fn receive_tokens(&mut self, keyset_id: &str, ehash_amount: u64, tranche_index: usize) {
        let holding = self.holdings.entry(keyset_id.to_string()).or_insert_with(|| {
            KeysetHolding {
                keyset_id: keyset_id.to_string(),
                tranche_index,
                ehash_amount: 0,
            }
        });
        holding.ehash_amount += ehash_amount;
    }

    /// Get tokens held for a specific keyset.
    pub fn keyset_balance(&self, keyset_id: &str) -> u64 {
        self.holdings.get(keyset_id).map(|h| h.ehash_amount).unwrap_or(0)
    }

    /// Deduct tokens after a successful melt.
    pub fn record_melt(&mut self, keyset_id: &str, ehash_amount: u64) -> Result<(), String> {
        let holding = self.holdings.get_mut(keyset_id)
            .ok_or_else(|| format!("No tokens for keyset {}", keyset_id))?;

        if holding.ehash_amount < ehash_amount {
            return Err(format!(
                "Insufficient balance: have {}, need {}",
                holding.ehash_amount, ehash_amount
            ));
        }

        holding.ehash_amount -= ehash_amount;
        if holding.ehash_amount == 0 {
            self.holdings.remove(keyset_id);
        }
        Ok(())
    }

    /// Get all keyset IDs with non-zero balances.
    pub fn active_keysets(&self) -> Vec<&str> {
        self.holdings.keys().map(|k| k.as_str()).collect()
    }

    /// Total ehash across all keysets.
    pub fn total_ehash(&self) -> u64 {
        self.holdings.values().map(|h| h.ehash_amount).sum()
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
        assert_eq!(wallet.total_ehash(), 0);
        assert!(wallet.active_keysets().is_empty());
    }

    #[test]
    fn test_receive_and_balance() {
        let mut wallet = EhashWallet::new();
        wallet.receive_tokens("ks1", 1000, 0);
        wallet.receive_tokens("ks1", 500, 0);
        wallet.receive_tokens("ks2", 2000, 1);

        assert_eq!(wallet.total_ehash(), 3500);
        assert_eq!(wallet.keyset_balance("ks1"), 1500);
        assert_eq!(wallet.keyset_balance("ks2"), 2000);
    }

    #[test]
    fn test_record_melt() {
        let mut wallet = EhashWallet::new();
        wallet.receive_tokens("ks1", 1000, 0);

        wallet.record_melt("ks1", 400).unwrap();
        assert_eq!(wallet.keyset_balance("ks1"), 600);

        // Melt remaining removes the entry
        wallet.record_melt("ks1", 600).unwrap();
        assert_eq!(wallet.keyset_balance("ks1"), 0);
        assert!(wallet.active_keysets().is_empty());
    }

    #[test]
    fn test_melt_insufficient_balance() {
        let mut wallet = EhashWallet::new();
        wallet.receive_tokens("ks1", 100, 0);
        assert!(wallet.record_melt("ks1", 200).is_err());
    }

    #[test]
    fn test_melt_nonexistent_keyset() {
        let mut wallet = EhashWallet::new();
        assert!(wallet.record_melt("no_such_ks", 100).is_err());
    }

    #[test]
    fn test_balance_groups_by_tranche() {
        let mut wallet = EhashWallet::new();
        wallet.receive_tokens("ks1", 500, 0);
        wallet.receive_tokens("ks2", 300, 0);
        wallet.receive_tokens("ks3", 200, 1);

        let balance = wallet.balance();
        assert_eq!(balance.total_ehash, 1000);
        assert_eq!(balance.tranches.len(), 2);
    }
}
