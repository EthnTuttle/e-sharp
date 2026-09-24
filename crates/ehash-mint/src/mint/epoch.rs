//! Share epoch batching and sub-floor accumulation.
//!
//! Reduces database write pressure by aggregating shares into periodic batches:
//! - ShareEpochAccumulator: batches all above-floor shares per-miner into 30s epochs
//! - SubFloorAccumulator: accumulates tiny shares until they cross the Iron floor threshold

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Batches above-floor shares per-miner into time-bounded epochs.
/// Drains every epoch_duration into a single quote per miner and bound keyset.
///
/// Buffers are keyed by `(miner, keyset)`: every share's issuance is credited
/// to one keyset when it arrives, and the resulting tokens must be signed on
/// exactly that keyset, so a quote never mixes shares credited to different
/// keysets (different tranches, or either side of a rotation).
pub struct ShareEpochAccumulator {
    buffers: HashMap<BufferKey, EpochBuffer>,
    epoch_duration: Duration,
}

/// `(miner pubkey hex, bound keyset id)`.
type BufferKey = (String, Option<String>);

struct EpochBuffer {
    entries: Vec<EpochEntry>,
    epoch_start: Instant,
    total_amount: u64,
    block_found: bool,
    pubkey: Vec<u8>,
}

/// A single above-floor share pushed into the epoch buffer.
pub struct EpochEntry {
    pub amount: u64,
    pub share_hash_hex: String,
    pub block_found: bool,
    pub tranche_index: usize,
    /// Keyset this share's issuance was credited to, if lifecycle tracking is
    /// wired up. The quote's tokens may only be signed on this keyset.
    pub keyset_id: Option<String>,
}

/// Result of draining an epoch buffer for one miner and bound keyset.
pub struct EpochFlush {
    pub pubkey_hex: String,
    pub pubkey: Vec<u8>,
    pub total_amount: u64,
    pub share_hashes: Vec<String>,
    pub block_found: bool,
    /// Per-tranche amount breakdown for keyset lifecycle tracking.
    pub tranche_amounts: Vec<(usize, u64)>,
    /// Keyset every share in this flush was credited to (see [`EpochEntry`]).
    pub keyset_id: Option<String>,
}

impl ShareEpochAccumulator {
    pub fn new(epoch_duration: Duration) -> Self {
        Self {
            buffers: HashMap::new(),
            epoch_duration,
        }
    }

    pub fn push(&mut self, pubkey_hex: String, pubkey: Vec<u8>, entry: EpochEntry) {
        let key = (pubkey_hex, entry.keyset_id.clone());
        let buffer = self.buffers.entry(key).or_insert_with(|| EpochBuffer {
            entries: Vec::new(),
            epoch_start: Instant::now(),
            total_amount: 0,
            block_found: false,
            pubkey,
        });
        buffer.total_amount += entry.amount;
        buffer.block_found |= entry.block_found;
        buffer.entries.push(entry);
    }

    /// Drain all miner buffers whose epoch has elapsed.
    pub fn drain_ready(&mut self, now: Instant) -> Vec<EpochFlush> {
        let epoch_duration = self.epoch_duration;
        let ready_keys: Vec<BufferKey> = self
            .buffers
            .iter()
            .filter(|(_, buf)| now.duration_since(buf.epoch_start) >= epoch_duration)
            .map(|(k, _)| k.clone())
            .collect();

        let mut flushes = Vec::with_capacity(ready_keys.len());
        for key in ready_keys {
            if let Some(buffer) = self.buffers.remove(&key) {
                flushes.push(Self::make_flush(key, buffer));
            }
        }
        flushes
    }

    /// Force-flush every buffer of a specific miner (used on block_found for
    /// immediate commit). Yields one flush per keyset the miner was credited on.
    pub fn flush_miner(&mut self, pubkey_hex: &str) -> Vec<EpochFlush> {
        let keys: Vec<BufferKey> = self
            .buffers
            .keys()
            .filter(|(miner, _)| miner == pubkey_hex)
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|key| {
                let buffer = self.buffers.remove(&key)?;
                Some(Self::make_flush(key, buffer))
            })
            .collect()
    }

    fn make_flush((pubkey_hex, keyset_id): BufferKey, buffer: EpochBuffer) -> EpochFlush {
        let mut tranche_map: HashMap<usize, u64> = HashMap::new();
        let mut share_hashes = Vec::with_capacity(buffer.entries.len());
        for entry in &buffer.entries {
            *tranche_map.entry(entry.tranche_index).or_insert(0) += entry.amount;
            share_hashes.push(entry.share_hash_hex.clone());
        }
        EpochFlush {
            pubkey_hex,
            pubkey: buffer.pubkey,
            total_amount: buffer.total_amount,
            share_hashes,
            block_found: buffer.block_found,
            tranche_amounts: tranche_map.into_iter().collect(),
            keyset_id,
        }
    }

    pub fn buffer_count(&self) -> usize {
        self.buffers.len()
    }
}

/// Accumulates sub-floor shares per-miner until they cross the Iron threshold.
/// When threshold is crossed, produces a synthesized Iron-tier entry using the
/// normalized-delta formula against the Iron band.
pub struct SubFloorAccumulator {
    buffers: HashMap<String, SubFloorBuffer>,
    iron_floor: f64,
    iron_ceiling: f64,
    iron_base_reward: u64,
}

struct SubFloorBuffer {
    accumulated_ratio: f64,
    share_hashes: Vec<String>,
    pubkey: Vec<u8>,
    last_update: Instant,
}

/// Result of a sub-floor threshold crossing.
pub struct SubFloorFlush {
    pub pubkey_hex: String,
    pub pubkey: Vec<u8>,
    pub total_amount: u64,
    pub share_hashes: Vec<String>,
}

impl SubFloorAccumulator {
    pub fn new(iron_floor: f64, iron_ceiling: f64, iron_base_reward: u64) -> Self {
        Self {
            buffers: HashMap::new(),
            iron_floor,
            iron_ceiling,
            iron_base_reward,
        }
    }

    /// Add a sub-floor share's difficulty_ratio to the miner's accumulator.
    /// Returns Some if the accumulated ratio crosses the iron_floor threshold.
    pub fn push(
        &mut self,
        pubkey_hex: String,
        pubkey: Vec<u8>,
        difficulty_ratio: f64,
        share_hash: String,
    ) -> Option<SubFloorFlush> {
        // Defense in depth: never accumulate non-finite or non-positive ratios.
        // Callers gate these upstream, but a NaN here would permanently wedge the
        // buffer (NaN >= iron_floor is always false, so it never flushes) and a
        // non-finite value would corrupt the running sum.
        if !difficulty_ratio.is_finite() || difficulty_ratio <= 0.0 {
            return None;
        }

        let buffer = self
            .buffers
            .entry(pubkey_hex.clone())
            .or_insert_with(|| SubFloorBuffer {
                accumulated_ratio: 0.0,
                share_hashes: Vec::new(),
                pubkey,
                last_update: Instant::now(),
            });

        buffer.accumulated_ratio += difficulty_ratio;
        buffer.share_hashes.push(share_hash);
        buffer.last_update = Instant::now();

        if buffer.accumulated_ratio >= self.iron_floor {
            let buffer = self.buffers.remove(&pubkey_hex).unwrap();
            let band_width = self.iron_ceiling - self.iron_floor;
            // Clamp to [0.0, 1.0] so a single overshoot can never mint more than
            // iron_base_reward. The `as u64` cast saturates, but clamping first
            // keeps the result bounded by the Iron band's base_reward.
            let normalized =
                ((buffer.accumulated_ratio - self.iron_floor) / band_width).clamp(0.0, 1.0);
            let amount = (normalized * self.iron_base_reward as f64).round().max(1.0) as u64;
            Some(SubFloorFlush {
                pubkey_hex,
                pubkey: buffer.pubkey,
                total_amount: amount,
                share_hashes: buffer.share_hashes,
            })
        } else {
            None
        }
    }

    /// Remove stale buffers for miners that went offline.
    pub fn cleanup_stale(&mut self, ttl: Duration) {
        let now = Instant::now();
        self.buffers
            .retain(|_, buf| now.duration_since(buf.last_update) < ttl);
    }

    pub fn buffer_count(&self) -> usize {
        self.buffers.len()
    }

    pub fn iron_floor(&self) -> f64 {
        self.iron_floor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_epoch_accumulator_push_and_drain() {
        let mut acc = ShareEpochAccumulator::new(Duration::from_secs(30));
        let pubkey = vec![0x02; 33];

        for i in 0..5 {
            acc.push(
                "miner_a".to_string(),
                pubkey.clone(),
                EpochEntry {
                    amount: 100,
                    share_hash_hex: format!("hash_{}", i),
                    block_found: false,
                    tranche_index: 0,
                    keyset_id: None,
                },
            );
        }

        // Not ready yet (epoch hasn't elapsed)
        let flushes = acc.drain_ready(Instant::now());
        assert!(flushes.is_empty());

        // Simulate time passing
        let future = Instant::now() + Duration::from_secs(31);
        let flushes = acc.drain_ready(future);
        assert_eq!(flushes.len(), 1);
        assert_eq!(flushes[0].total_amount, 500);
        assert_eq!(flushes[0].share_hashes.len(), 5);
        assert!(!flushes[0].block_found);
    }

    #[test]
    fn test_epoch_accumulator_block_found_flush() {
        let mut acc = ShareEpochAccumulator::new(Duration::from_secs(30));
        let pubkey = vec![0x02; 33];

        acc.push(
            "miner_a".to_string(),
            pubkey.clone(),
            EpochEntry {
                amount: 100,
                share_hash_hex: "hash_1".to_string(),
                block_found: false,
                tranche_index: 0,
                keyset_id: None,
            },
        );
        acc.push(
            "miner_a".to_string(),
            pubkey.clone(),
            EpochEntry {
                amount: 50000,
                share_hash_hex: "hash_2".to_string(),
                block_found: true,
                tranche_index: 1,
                keyset_id: None,
            },
        );

        // Force flush for block_found
        let mut flushes = acc.flush_miner("miner_a");
        assert_eq!(flushes.len(), 1);
        let flush = flushes.pop().unwrap();
        assert_eq!(flush.total_amount, 50100);
        assert!(flush.block_found);
        assert_eq!(flush.share_hashes.len(), 2);
        assert_eq!(flush.tranche_amounts.len(), 2);

        // Buffer is empty now
        assert!(acc.flush_miner("miner_a").is_empty());
    }

    #[test]
    fn test_epoch_flushes_split_by_bound_keyset() {
        let mut acc = ShareEpochAccumulator::new(Duration::from_secs(30));
        let entry = |amount, hash: &str, tranche_index, keyset: &str| EpochEntry {
            amount,
            share_hash_hex: hash.to_string(),
            block_found: false,
            tranche_index,
            keyset_id: Some(keyset.to_string()),
        };
        acc.push("miner_a".into(), vec![0x02; 33], entry(3, "h1", 0, "ks_t0"));
        acc.push("miner_a".into(), vec![0x02; 33], entry(5, "h2", 4, "ks_t4"));
        acc.push("miner_a".into(), vec![0x02; 33], entry(7, "h3", 0, "ks_t0"));
        acc.push("miner_b".into(), vec![0x03; 33], entry(1, "h4", 0, "ks_t0"));

        let mut flushes = acc.flush_miner("miner_a");
        flushes.sort_by(|a, b| a.keyset_id.cmp(&b.keyset_id));
        assert_eq!(flushes.len(), 2, "one quote per bound keyset");
        assert_eq!(flushes[0].keyset_id.as_deref(), Some("ks_t0"));
        assert_eq!(flushes[0].total_amount, 10);
        assert_eq!(flushes[0].tranche_amounts, vec![(0, 10)]);
        assert_eq!(flushes[1].keyset_id.as_deref(), Some("ks_t4"));
        assert_eq!(flushes[1].total_amount, 5);
        assert_eq!(acc.buffer_count(), 1, "miner_b is untouched");
    }

    #[test]
    fn test_epoch_accumulator_multiple_miners() {
        let mut acc = ShareEpochAccumulator::new(Duration::from_secs(30));

        acc.push(
            "miner_a".to_string(),
            vec![0x02; 33],
            EpochEntry {
                amount: 100,
                share_hash_hex: "a1".to_string(),
                block_found: false,
                tranche_index: 0,
                keyset_id: None,
            },
        );
        acc.push(
            "miner_b".to_string(),
            vec![0x03; 33],
            EpochEntry {
                amount: 200,
                share_hash_hex: "b1".to_string(),
                block_found: false,
                tranche_index: 0,
                keyset_id: None,
            },
        );

        assert_eq!(acc.buffer_count(), 2);

        let future = Instant::now() + Duration::from_secs(31);
        let flushes = acc.drain_ready(future);
        assert_eq!(flushes.len(), 2);
    }

    #[test]
    fn test_subfloor_accumulation_threshold() {
        // Iron band: [1e-10, 1e-7), base_reward=100
        let mut acc = SubFloorAccumulator::new(1e-10, 1e-7, 100);

        // 3 shares each at ratio 3e-11 — sum = 9e-11, below threshold 1e-10
        for i in 0..3 {
            let result = acc.push(
                "miner_a".to_string(),
                vec![0x02; 33],
                3e-11,
                format!("hash_{}", i),
            );
            assert!(result.is_none(), "Should not flush after {} shares", i + 1);
        }

        // 4th share crosses the threshold (3e-11 * 4 = 1.2e-10 > 1e-10)
        let result = acc.push(
            "miner_a".to_string(),
            vec![0x02; 33],
            3e-11,
            "hash_3".to_string(),
        );
        let flush = result.expect("Should flush at accumulated ratio > 1e-10");
        assert_eq!(flush.pubkey_hex, "miner_a");
        // normalized = (1.2e-10 - 1e-10) / (1e-7 - 1e-10) ≈ 2e-4, amount = 0.02, .max(1) = 1
        assert_eq!(flush.total_amount, 1);
        assert_eq!(flush.share_hashes.len(), 4);
    }

    #[test]
    fn test_subfloor_overshoot_clamped_to_base_reward() {
        // Iron band: [1e-10, 1e-7), base_reward=100
        let mut acc = SubFloorAccumulator::new(1e-10, 1e-7, 100);

        // A ratio that far exceeds the Iron *ceiling* (1e-7). Without clamping,
        // normalized = (5e-2 - 1e-10) / (1e-7 - 1e-10) ≈ 5e5, minting ~5e7 ehash
        // from a single share. Clamped to [0.0, 1.0], it can mint at most
        // iron_base_reward (100).
        let result = acc.push(
            "miner_a".to_string(),
            vec![0x02; 33],
            5e-2,
            "hash_big".to_string(),
        );
        let flush = result.expect("Should flush immediately (5e-2 >= iron_floor)");
        // normalized clamped to 1.0 → amount = 1.0 * 100 = 100
        assert_eq!(flush.total_amount, 100);
    }

    #[test]
    fn test_subfloor_within_band_unaffected_by_clamp() {
        // Iron band: [1e-10, 1e-7), base_reward=100
        let mut acc = SubFloorAccumulator::new(1e-10, 1e-7, 100);

        // ratio 5e-8 is *within* the band → normalized ≈ 0.499, amount ≈ 50.
        // Clamping must not alter legitimate in-band accumulation.
        let result = acc.push(
            "miner_a".to_string(),
            vec![0x02; 33],
            5e-8,
            "hash_mid".to_string(),
        );
        let flush = result.expect("Should flush immediately (5e-8 >= iron_floor)");
        assert!(flush.total_amount >= 49 && flush.total_amount <= 51);
    }

    #[test]
    fn test_subfloor_rejects_non_finite() {
        let mut acc = SubFloorAccumulator::new(1e-10, 1e-7, 100);

        // +Infinity and NaN must be rejected without touching the buffer.
        assert!(acc
            .push("miner_a".to_string(), vec![0x02; 33], f64::INFINITY, "inf".to_string())
            .is_none());
        assert!(acc
            .push("miner_a".to_string(), vec![0x02; 33], f64::NAN, "nan".to_string())
            .is_none());
        assert!(acc
            .push("miner_a".to_string(), vec![0x02; 33], 0.0, "zero".to_string())
            .is_none());
        // No buffer should have been created for any of these.
        assert_eq!(acc.buffer_count(), 0);

        // A subsequent legitimate sub-floor share still works — the buffer was
        // not wedged by the rejected NaN.
        let result = acc.push("miner_a".to_string(), vec![0x02; 33], 1e-12, "ok".to_string());
        assert!(result.is_none());
        assert_eq!(acc.buffer_count(), 1);
    }

    #[test]
    fn test_subfloor_cleanup_stale() {
        let mut acc = SubFloorAccumulator::new(1e-10, 1e-7, 100);

        acc.push(
            "miner_a".to_string(),
            vec![0x02; 33],
            1e-12,
            "hash_1".to_string(),
        );
        assert_eq!(acc.buffer_count(), 1);

        // Cleanup with very short TTL removes the buffer
        acc.cleanup_stale(Duration::from_secs(0));
        assert_eq!(acc.buffer_count(), 0);
    }

    #[test]
    fn test_luck_passthrough_above_floor() {
        let mut acc = SubFloorAccumulator::new(1e-10, 1e-7, 100);

        // First share is sub-floor
        let result = acc.push(
            "miner_a".to_string(),
            vec![0x02; 33],
            1e-12,
            "hash_sub".to_string(),
        );
        assert!(result.is_none());
        assert_eq!(acc.buffer_count(), 1);

        // Lucky shares above Iron floor are NOT pushed here —
        // QuoteManager routes them to epoch accumulator directly.
        assert_eq!(acc.buffer_count(), 1);
    }
}
