//! Ehash pubkey store for mapping channel IDs to pubkeys.

use ehash_core::EhashPubkey;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;

/// A thread-safe store for mapping channel IDs to ehash pubkeys.
///
/// This store tracks which channels have associated ehash pubkeys,
/// enabling downstream attribution of shares to specific identities.
#[derive(Debug, Clone, Default)]
pub struct EhashPubkeyStore {
    inner: Arc<RwLock<HashMap<u32, Option<EhashPubkey>>>>,
}

impl EhashPubkeyStore {
    /// Creates a new empty pubkey store.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Inserts an ehash pubkey for a channel.
    ///
    /// Returns the previous pubkey if one was set.
    pub fn insert(
        &self,
        channel_id: u32,
        pubkey: Option<EhashPubkey>,
    ) -> Option<Option<EhashPubkey>> {
        self.inner.write().insert(channel_id, pubkey)
    }

    /// Gets the ehash pubkey for a channel.
    ///
    /// Returns `None` if the channel is not tracked.
    /// Returns `Some(None)` if the channel is tracked but has no ehash pubkey.
    /// Returns `Some(Some(pubkey))` if the channel has an ehash pubkey.
    pub fn get(&self, channel_id: u32) -> Option<Option<EhashPubkey>> {
        self.inner.read().get(&channel_id).cloned()
    }

    /// Removes a channel from the store.
    ///
    /// Returns the pubkey if the channel was tracked.
    pub fn remove(&self, channel_id: u32) -> Option<Option<EhashPubkey>> {
        self.inner.write().remove(&channel_id)
    }

    /// Returns the number of tracked channels.
    pub fn len(&self) -> usize {
        self.inner.read().len()
    }

    /// Returns true if no channels are tracked.
    pub fn is_empty(&self) -> bool {
        self.inner.read().is_empty()
    }

    /// Returns all channel IDs that have an ehash pubkey.
    pub fn channels_with_ehash(&self) -> Vec<u32> {
        self.inner
            .read()
            .iter()
            .filter_map(|(id, pk)| pk.as_ref().map(|_| *id))
            .collect()
    }

    /// Returns all channel IDs that don't have an ehash pubkey.
    pub fn channels_without_ehash(&self) -> Vec<u32> {
        self.inner
            .read()
            .iter()
            .filter_map(|(id, pk)| if pk.is_none() { Some(*id) } else { None })
            .collect()
    }

    /// Clears all entries from the store.
    pub fn clear(&self) {
        self.inner.write().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test pubkey with 0x02 prefix
    const VALID_PUBKEY_02: [u8; 33] = [
        0x02, 0x79, 0xBE, 0x66, 0x7E, 0xF9, 0xDC, 0xBB, 0xAC, 0x55, 0xA0, 0x62, 0x95, 0xCE, 0x87,
        0x0B, 0x07, 0x02, 0x9B, 0xFC, 0xDB, 0x2D, 0xCE, 0x28, 0xD9, 0x59, 0xF2, 0x81, 0x5B, 0x16,
        0xF8, 0x17, 0x98,
    ];

    fn get_test_pubkey() -> EhashPubkey {
        EhashPubkey::new(VALID_PUBKEY_02).unwrap()
    }

    #[test]
    fn test_store_insert_and_get() {
        let store = EhashPubkeyStore::new();
        let pubkey = get_test_pubkey();

        // Insert a channel with pubkey
        store.insert(1, Some(pubkey.clone()));

        // Get it back
        let result = store.get(1);
        assert!(result.is_some());
        assert_eq!(result.unwrap(), Some(pubkey));
    }

    #[test]
    fn test_store_insert_none() {
        let store = EhashPubkeyStore::new();

        // Insert a channel without pubkey
        store.insert(1, None);

        // Should return Some(None), not None
        let result = store.get(1);
        assert!(result.is_some());
        assert!(result.unwrap().is_none());
    }

    #[test]
    fn test_store_get_nonexistent() {
        let store = EhashPubkeyStore::new();

        // Get nonexistent channel
        let result = store.get(999);
        assert!(result.is_none());
    }

    #[test]
    fn test_store_remove() {
        let store = EhashPubkeyStore::new();
        let pubkey = get_test_pubkey();

        store.insert(1, Some(pubkey));
        assert_eq!(store.len(), 1);

        let removed = store.remove(1);
        assert!(removed.is_some());
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn test_channels_with_ehash() {
        let store = EhashPubkeyStore::new();
        let pubkey = get_test_pubkey();

        store.insert(1, Some(pubkey.clone()));
        store.insert(2, None);
        store.insert(3, Some(pubkey));

        let with_ehash = store.channels_with_ehash();
        assert_eq!(with_ehash.len(), 2);
        assert!(with_ehash.contains(&1));
        assert!(with_ehash.contains(&3));
    }

    #[test]
    fn test_channels_without_ehash() {
        let store = EhashPubkeyStore::new();
        let pubkey = get_test_pubkey();

        store.insert(1, Some(pubkey));
        store.insert(2, None);
        store.insert(3, None);

        let without_ehash = store.channels_without_ehash();
        assert_eq!(without_ehash.len(), 2);
        assert!(without_ehash.contains(&2));
        assert!(without_ehash.contains(&3));
    }

    #[test]
    fn test_store_clear() {
        let store = EhashPubkeyStore::new();
        let pubkey = get_test_pubkey();

        store.insert(1, Some(pubkey));
        store.insert(2, None);
        assert_eq!(store.len(), 2);

        store.clear();
        assert!(store.is_empty());
    }
}
