//! Keyset lifecycle tracker for mining-specific wallet intelligence.
//!
//! Tracks keyset states, computes estimated melt values, and triggers
//! auto-melt when keysets enter the Melting state.

use crate::types::{KeysetStateInfo, TokenEvent};
use std::collections::HashMap;

/// Tracks keyset lifecycle states and provides mining-specific intelligence.
pub struct LifecycleTracker {
    /// Current state of each keyset by ID
    states: HashMap<String, KeysetStateInfo>,
    /// Whether auto-melt is enabled
    auto_melt_enabled: bool,
    /// Pending auto-melt actions (keyset_id -> ehash_amount)
    pending_auto_melts: Vec<AutoMeltAction>,
}

/// An auto-melt action to execute.
#[derive(Debug, Clone)]
pub struct AutoMeltAction {
    pub keyset_id: String,
    pub ehash_amount: u64,
    pub estimated_sats: u64,
}

impl LifecycleTracker {
    pub fn new() -> Self {
        Self {
            states: HashMap::new(),
            auto_melt_enabled: false,
            pending_auto_melts: Vec::new(),
        }
    }

    /// Enable or disable auto-melt.
    pub fn set_auto_melt(&mut self, enabled: bool) {
        self.auto_melt_enabled = enabled;
    }

    /// Check if auto-melt is enabled.
    pub fn auto_melt_enabled(&self) -> bool {
        self.auto_melt_enabled
    }

    /// Update a keyset's state. Returns auto-melt actions if triggered.
    pub fn update_keyset(&mut self, keyset_id: String, state: KeysetStateInfo) -> Vec<AutoMeltAction> {
        let was_melting = matches!(self.states.get(&keyset_id), Some(KeysetStateInfo::Melting { .. }));
        let now_melting = matches!(&state, KeysetStateInfo::Melting { .. });

        self.states.insert(keyset_id.clone(), state.clone());

        // Trigger auto-melt when a keyset transitions TO Melting
        if self.auto_melt_enabled && !was_melting && now_melting {
            if let KeysetStateInfo::Melting { ehash_to_sat_ratio: _, .. } = &state {
                // Auto-melt will be for all tokens in this keyset
                // The actual amount comes from the wallet -- for now signal intent
                let action = AutoMeltAction {
                    keyset_id,
                    ehash_amount: 0, // Filled by caller from wallet balance
                    estimated_sats: 0,
                };
                self.pending_auto_melts.push(action.clone());
                return vec![action];
            }
        }

        vec![]
    }

    /// Process a token event from the daemon.
    pub fn handle_event(&mut self, event: &TokenEvent) -> Vec<AutoMeltAction> {
        match event {
            TokenEvent::KeysetStateChanged { keyset_id, new_state } => {
                self.update_keyset(keyset_id.clone(), new_state.clone())
            }
            _ => vec![],
        }
    }

    /// Get the current state of a keyset.
    pub fn get_state(&self, keyset_id: &str) -> Option<&KeysetStateInfo> {
        self.states.get(keyset_id)
    }

    /// Get all tracked keysets.
    pub fn all_states(&self) -> &HashMap<String, KeysetStateInfo> {
        &self.states
    }

    /// Drain pending auto-melt actions.
    pub fn take_pending_melts(&mut self) -> Vec<AutoMeltAction> {
        std::mem::take(&mut self.pending_auto_melts)
    }

    /// Count keysets in each state.
    pub fn state_counts(&self) -> StateCount {
        let mut counts = StateCount::default();
        for state in self.states.values() {
            match state {
                KeysetStateInfo::Active => counts.active += 1,
                KeysetStateInfo::Calculating { .. } => counts.calculating += 1,
                KeysetStateInfo::Melting { .. } => counts.melting += 1,
                KeysetStateInfo::Expired => counts.expired += 1,
            }
        }
        counts
    }
}

impl Default for LifecycleTracker {
    fn default() -> Self {
        Self::new()
    }
}

/// Summary of keyset states.
#[derive(Debug, Default, Clone)]
pub struct StateCount {
    pub active: usize,
    pub calculating: usize,
    pub melting: usize,
    pub expired: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auto_melt_triggers_on_transition_to_melting() {
        let mut tracker = LifecycleTracker::new();
        tracker.set_auto_melt(true);

        // Set initial state as Active
        tracker.update_keyset("ks1".to_string(), KeysetStateInfo::Active);

        // Transition to Calculating (no auto-melt)
        let actions = tracker.update_keyset(
            "ks1".to_string(),
            KeysetStateInfo::Calculating { started_at_height: 100 },
        );
        assert!(actions.is_empty());

        // Transition to Melting (auto-melt triggered)
        let actions = tracker.update_keyset(
            "ks1".to_string(),
            KeysetStateInfo::Melting { ehash_to_sat_ratio: 0.98, expires_at_height: 2116 },
        );
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].keyset_id, "ks1");
    }

    #[test]
    fn test_no_auto_melt_when_disabled() {
        let mut tracker = LifecycleTracker::new();
        // auto_melt NOT enabled

        tracker.update_keyset("ks1".to_string(), KeysetStateInfo::Active);
        let actions = tracker.update_keyset(
            "ks1".to_string(),
            KeysetStateInfo::Melting { ehash_to_sat_ratio: 0.5, expires_at_height: 200 },
        );
        assert!(actions.is_empty());
    }

    #[test]
    fn test_no_double_trigger() {
        let mut tracker = LifecycleTracker::new();
        tracker.set_auto_melt(true);

        tracker.update_keyset("ks1".to_string(), KeysetStateInfo::Active);
        tracker.update_keyset(
            "ks1".to_string(),
            KeysetStateInfo::Melting { ehash_to_sat_ratio: 0.98, expires_at_height: 2116 },
        );

        // Update again with same Melting state -- should NOT re-trigger
        let actions = tracker.update_keyset(
            "ks1".to_string(),
            KeysetStateInfo::Melting { ehash_to_sat_ratio: 0.98, expires_at_height: 2116 },
        );
        assert!(actions.is_empty());
    }

    #[test]
    fn test_state_counts() {
        let mut tracker = LifecycleTracker::new();
        tracker.update_keyset("ks1".to_string(), KeysetStateInfo::Active);
        tracker.update_keyset("ks2".to_string(), KeysetStateInfo::Melting { ehash_to_sat_ratio: 1.0, expires_at_height: 100 });
        tracker.update_keyset("ks3".to_string(), KeysetStateInfo::Expired);

        let counts = tracker.state_counts();
        assert_eq!(counts.active, 1);
        assert_eq!(counts.melting, 1);
        assert_eq!(counts.expired, 1);
    }

    #[test]
    fn test_handle_event() {
        let mut tracker = LifecycleTracker::new();
        tracker.set_auto_melt(true);
        tracker.update_keyset("ks1".to_string(), KeysetStateInfo::Active);

        let event = TokenEvent::KeysetStateChanged {
            keyset_id: "ks1".to_string(),
            new_state: KeysetStateInfo::Melting { ehash_to_sat_ratio: 0.5, expires_at_height: 300 },
        };
        let actions = tracker.handle_event(&event);
        assert_eq!(actions.len(), 1);
    }
}
