//! Persistence layer for keyset lifecycle state.
//!
//! This module provides storage for keyset lifecycle information using
//! an in-memory store with JSON file persistence for simplicity.
//! A more robust implementation would use a database like redb or SQLite.

use super::state::{KeysetId, KeysetLifecycle, KeysetState};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::{debug, info};

/// Store for keyset lifecycle state.
#[derive(Debug)]
pub struct KeysetStore {
    /// In-memory state
    state: Arc<RwLock<StoreState>>,
    /// Path to persist state (optional)
    persist_path: Option<PathBuf>,
}

/// Internal store state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoreState {
    /// Keyset lifecycles by ID
    keysets: HashMap<KeysetId, KeysetLifecycle>,
    /// IDs of keysets in the orphan bucket (waiting to be bucketed with next block)
    orphan_bucket: Vec<KeysetId>,
    /// Chain tip history: height -> prev_hash
    chain_tips: HashMap<u64, [u8; 32]>,
    /// Current chain height
    current_height: u64,
}

impl KeysetStore {
    /// Create a new keyset store.
    pub fn new(persist_path: Option<PathBuf>) -> Self {
        Self {
            state: Arc::new(RwLock::new(StoreState::default())),
            persist_path,
        }
    }

    /// Load state from disk if persist path is set.
    pub async fn load(&self) -> Result<(), StoreError> {
        let Some(path) = &self.persist_path else {
            return Ok(());
        };

        if !path.exists() {
            info!("No existing keyset state file at {:?}, starting fresh", path);
            return Ok(());
        }

        let data = tokio::fs::read_to_string(path)
            .await
            .map_err(|e| StoreError::Io(e.to_string()))?;

        let loaded: StoreState =
            serde_json::from_str(&data).map_err(|e| StoreError::Serialization(e.to_string()))?;

        let mut state = self.state.write().await;
        *state = loaded;

        info!(
            "Loaded keyset state: {} keysets, {} in orphan bucket",
            state.keysets.len(),
            state.orphan_bucket.len()
        );

        Ok(())
    }

    /// Save state to disk if persist path is set.
    pub async fn save(&self) -> Result<(), StoreError> {
        let Some(path) = &self.persist_path else {
            return Ok(());
        };

        let state = self.state.read().await;
        let data = serde_json::to_string_pretty(&*state)
            .map_err(|e| StoreError::Serialization(e.to_string()))?;

        // Write to temp file first, then rename for atomicity
        let temp_path = path.with_extension("tmp");
        tokio::fs::write(&temp_path, &data)
            .await
            .map_err(|e| StoreError::Io(e.to_string()))?;

        tokio::fs::rename(&temp_path, path)
            .await
            .map_err(|e| StoreError::Io(e.to_string()))?;

        debug!("Saved keyset state to {:?}", path);

        Ok(())
    }

    /// Get a keyset lifecycle by ID.
    pub async fn get(&self, keyset_id: &KeysetId) -> Option<KeysetLifecycle> {
        let state = self.state.read().await;
        state.keysets.get(keyset_id).cloned()
    }

    /// Get all keyset lifecycles.
    pub async fn get_all(&self) -> Vec<KeysetLifecycle> {
        let state = self.state.read().await;
        state.keysets.values().cloned().collect()
    }

    /// Get keysets in a specific state.
    pub async fn get_by_state(&self, filter: impl Fn(&KeysetState) -> bool) -> Vec<KeysetLifecycle> {
        let state = self.state.read().await;
        state
            .keysets
            .values()
            .filter(|k| filter(&k.state))
            .cloned()
            .collect()
    }

    /// Get the currently active keyset (there should be only one).
    pub async fn get_active(&self) -> Option<KeysetLifecycle> {
        let state = self.state.read().await;
        state
            .keysets
            .values()
            .find(|k| k.state.is_active())
            .cloned()
    }

    /// Get all keysets in calculating state.
    pub async fn get_calculating(&self) -> Vec<KeysetLifecycle> {
        self.get_by_state(|s| s.is_calculating()).await
    }

    /// Get all keysets in melting state.
    pub async fn get_melting(&self) -> Vec<KeysetLifecycle> {
        self.get_by_state(|s| s.is_melting()).await
    }

    /// Get all keysets in orphaned state.
    pub async fn get_orphaned(&self) -> Vec<KeysetLifecycle> {
        self.get_by_state(|s| s.is_orphaned()).await
    }

    /// Insert or update a keyset lifecycle.
    pub async fn upsert(&self, lifecycle: KeysetLifecycle) -> Result<(), StoreError> {
        let mut state = self.state.write().await;
        state.keysets.insert(lifecycle.keyset_id.clone(), lifecycle);
        drop(state);

        self.save().await
    }

    /// Update a keyset lifecycle if it exists.
    pub async fn update(&self, lifecycle: KeysetLifecycle) -> Result<(), StoreError> {
        let mut state = self.state.write().await;
        if !state.keysets.contains_key(&lifecycle.keyset_id) {
            return Err(StoreError::NotFound(lifecycle.keyset_id));
        }
        state.keysets.insert(lifecycle.keyset_id.clone(), lifecycle);
        drop(state);

        self.save().await
    }

    /// Record ehash issued for a keyset.
    pub async fn record_issued(
        &self,
        keyset_id: &KeysetId,
        amount: u64,
    ) -> Result<u64, StoreError> {
        let mut state = self.state.write().await;
        let lifecycle = state
            .keysets
            .get_mut(keyset_id)
            .ok_or_else(|| StoreError::NotFound(keyset_id.clone()))?;

        lifecycle.record_issued(amount);
        let total = lifecycle.total_issued_ehash;
        drop(state);

        self.save().await?;
        Ok(total)
    }

    /// Add a keyset to the orphan bucket.
    pub async fn add_to_orphan_bucket(&self, keyset_id: KeysetId) -> Result<(), StoreError> {
        let mut state = self.state.write().await;
        if !state.orphan_bucket.contains(&keyset_id) {
            state.orphan_bucket.push(keyset_id);
        }
        drop(state);

        self.save().await
    }

    /// Get all keyset IDs in the orphan bucket.
    pub async fn get_orphan_bucket(&self) -> Vec<KeysetId> {
        let state = self.state.read().await;
        state.orphan_bucket.clone()
    }

    /// Clear the orphan bucket (after keysets have been bucketed with a confirmed block).
    pub async fn clear_orphan_bucket(&self) -> Result<Vec<KeysetId>, StoreError> {
        let mut state = self.state.write().await;
        let bucket = std::mem::take(&mut state.orphan_bucket);
        drop(state);

        self.save().await?;
        Ok(bucket)
    }

    /// Record a new chain tip.
    pub async fn record_chain_tip(&self, height: u64, prev_hash: [u8; 32]) -> Result<(), StoreError> {
        let mut state = self.state.write().await;
        state.chain_tips.insert(height, prev_hash);
        if height > state.current_height {
            state.current_height = height;
        }
        drop(state);

        self.save().await
    }

    /// Get the current chain height.
    pub async fn current_height(&self) -> u64 {
        let state = self.state.read().await;
        state.current_height
    }

    /// Get a chain tip by height.
    pub async fn get_chain_tip(&self, height: u64) -> Option<[u8; 32]> {
        let state = self.state.read().await;
        state.chain_tips.get(&height).copied()
    }

    /// Check if a block hash exists in our chain tip history.
    /// Returns the height if found.
    pub async fn find_block_in_chain(&self, block_hash: &[u8; 32]) -> Option<u64> {
        let state = self.state.read().await;
        for (height, hash) in &state.chain_tips {
            if hash == block_hash {
                return Some(*height);
            }
        }
        None
    }

    /// Prune old chain tips to save memory.
    /// Keeps tips within `keep_blocks` of the current height.
    pub async fn prune_chain_tips(&self, keep_blocks: u64) -> Result<usize, StoreError> {
        let mut state = self.state.write().await;
        let current = state.current_height;
        let cutoff = current.saturating_sub(keep_blocks);

        let before = state.chain_tips.len();
        state.chain_tips.retain(|height, _| *height >= cutoff);
        let pruned = before - state.chain_tips.len();
        drop(state);

        if pruned > 0 {
            self.save().await?;
            debug!("Pruned {} old chain tips", pruned);
        }

        Ok(pruned)
    }

    /// Get store statistics.
    pub async fn stats(&self) -> StoreStats {
        let state = self.state.read().await;
        let mut stats = StoreStats::default();

        for lifecycle in state.keysets.values() {
            match &lifecycle.state {
                KeysetState::Active => stats.active += 1,
                KeysetState::Calculating { .. } => stats.calculating += 1,
                KeysetState::Orphaned { .. } => stats.orphaned += 1,
                KeysetState::Melting { .. } => stats.melting += 1,
                KeysetState::Expired { .. } => stats.expired += 1,
            }
            stats.total_issued_ehash += lifecycle.total_issued_ehash;
        }

        stats.orphan_bucket_size = state.orphan_bucket.len();
        stats.chain_tips_stored = state.chain_tips.len();
        stats.current_height = state.current_height;

        stats
    }
}

/// Store statistics.
#[derive(Debug, Clone, Default)]
pub struct StoreStats {
    pub active: usize,
    pub calculating: usize,
    pub orphaned: usize,
    pub melting: usize,
    pub expired: usize,
    pub total_issued_ehash: u64,
    pub orphan_bucket_size: usize,
    pub chain_tips_stored: usize,
    pub current_height: u64,
}

impl std::fmt::Display for StoreStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "keysets(active={}, calculating={}, orphaned={}, melting={}, expired={}), \
             issued_ehash={}, orphan_bucket={}, chain_tips={}, height={}",
            self.active,
            self.calculating,
            self.orphaned,
            self.melting,
            self.expired,
            self.total_issued_ehash,
            self.orphan_bucket_size,
            self.chain_tips_stored,
            self.current_height
        )
    }
}

/// Errors from the keyset store.
#[derive(Debug, Clone, thiserror::Error)]
pub enum StoreError {
    #[error("Keyset not found: {0}")]
    NotFound(KeysetId),

    #[error("IO error: {0}")]
    Io(String),

    #[error("Serialization error: {0}")]
    Serialization(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_create_and_get() {
        let store = KeysetStore::new(None);
        let lifecycle = KeysetLifecycle::new_active("test_keyset".to_string());

        store.upsert(lifecycle.clone()).await.unwrap();

        let retrieved = store.get(&"test_keyset".to_string()).await;
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().keyset_id, "test_keyset");
    }

    #[tokio::test]
    async fn test_get_active() {
        let store = KeysetStore::new(None);

        // No active keyset yet
        assert!(store.get_active().await.is_none());

        // Add an active keyset
        let lifecycle = KeysetLifecycle::new_active("test_keyset".to_string());
        store.upsert(lifecycle).await.unwrap();

        // Now we have one
        let active = store.get_active().await;
        assert!(active.is_some());
        assert!(active.unwrap().state.is_active());
    }

    #[tokio::test]
    async fn test_record_issued() {
        let store = KeysetStore::new(None);
        let lifecycle = KeysetLifecycle::new_active("test_keyset".to_string());
        store.upsert(lifecycle).await.unwrap();

        let total = store
            .record_issued(&"test_keyset".to_string(), 1000)
            .await
            .unwrap();
        assert_eq!(total, 1000);

        let total = store
            .record_issued(&"test_keyset".to_string(), 500)
            .await
            .unwrap();
        assert_eq!(total, 1500);
    }

    #[tokio::test]
    async fn test_orphan_bucket() {
        let store = KeysetStore::new(None);

        store
            .add_to_orphan_bucket("keyset1".to_string())
            .await
            .unwrap();
        store
            .add_to_orphan_bucket("keyset2".to_string())
            .await
            .unwrap();

        let bucket = store.get_orphan_bucket().await;
        assert_eq!(bucket.len(), 2);

        let cleared = store.clear_orphan_bucket().await.unwrap();
        assert_eq!(cleared.len(), 2);

        let bucket = store.get_orphan_bucket().await;
        assert!(bucket.is_empty());
    }

    #[tokio::test]
    async fn test_chain_tips() {
        let store = KeysetStore::new(None);
        let hash1 = [0x41; 32];
        let hash2 = [0x42; 32];

        store.record_chain_tip(100, hash1).await.unwrap();
        store.record_chain_tip(101, hash2).await.unwrap();

        assert_eq!(store.current_height().await, 101);
        assert_eq!(store.get_chain_tip(100).await, Some(hash1));
        assert_eq!(store.get_chain_tip(101).await, Some(hash2));
        assert_eq!(store.get_chain_tip(102).await, None);
    }

    #[tokio::test]
    async fn test_find_block_in_chain() {
        let store = KeysetStore::new(None);
        let hash = [0x42; 32];

        store.record_chain_tip(100, hash).await.unwrap();

        assert_eq!(store.find_block_in_chain(&hash).await, Some(100));
        assert_eq!(store.find_block_in_chain(&[0x00; 32]).await, None);
    }

    #[tokio::test]
    async fn test_prune_chain_tips() {
        let store = KeysetStore::new(None);

        // Add tips at heights 100-110 (11 tips total)
        for i in 100..=110 {
            store.record_chain_tip(i, [i as u8; 32]).await.unwrap();
        }

        // Prune, keeping only last 5 blocks
        // Current height = 110, cutoff = 110 - 5 = 105
        // Keep heights >= 105 (105, 106, 107, 108, 109, 110) = 6 tips
        // Prune heights < 105 (100, 101, 102, 103, 104) = 5 tips
        let pruned = store.prune_chain_tips(5).await.unwrap();
        assert_eq!(pruned, 5); // Heights 100-104 pruned

        // Check remaining
        assert!(store.get_chain_tip(104).await.is_none());
        assert!(store.get_chain_tip(105).await.is_some());
    }

    #[tokio::test]
    async fn test_stats() {
        let store = KeysetStore::new(None);

        let mut lifecycle = KeysetLifecycle::new_active("keyset1".to_string());
        lifecycle.record_issued(1000);
        store.upsert(lifecycle).await.unwrap();

        store
            .add_to_orphan_bucket("orphan1".to_string())
            .await
            .unwrap();
        store.record_chain_tip(100, [0x42; 32]).await.unwrap();

        let stats = store.stats().await;
        assert_eq!(stats.active, 1);
        assert_eq!(stats.total_issued_ehash, 1000);
        assert_eq!(stats.orphan_bucket_size, 1);
        assert_eq!(stats.chain_tips_stored, 1);
        assert_eq!(stats.current_height, 100);
    }
}
