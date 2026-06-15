use eframe::egui;

use refiner_fire::{
    CompactView, ForgeEvent, ForgeView, KeysetPhase, KeysetState, Tier, TrancheInfo,
    WalletSnapshot,
};

use crate::channels::{KeysetLifecycle, TrancheDisplay, WalletState};

#[derive(Debug, Clone, PartialEq)]
enum ForgeTab {
    Forge,
    Compact,
}

pub struct ForgeState {
    view: ForgeView,
    tab: ForgeTab,
    previous_balance: Option<u64>,
    pending_events: Vec<ForgeEvent>,
}

impl ForgeState {
    pub fn new() -> Self {
        Self {
            view: ForgeView::new(),
            tab: ForgeTab::Forge,
            previous_balance: None,
            pending_events: Vec::new(),
        }
    }

    pub fn render(&mut self, ui: &mut egui::Ui, wallet_state: &WalletState) {
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.tab == ForgeTab::Forge, "Forge")
                .clicked()
            {
                self.tab = ForgeTab::Forge;
            }
            if ui
                .selectable_label(self.tab == ForgeTab::Compact, "Compact")
                .clicked()
            {
                self.tab = ForgeTab::Compact;
            }
        });
        ui.separator();

        let snapshot = self.build_snapshot(wallet_state);

        match self.tab {
            ForgeTab::Forge => {
                self.pending_events = self.view.show(ui, &snapshot);
            }
            ForgeTab::Compact => {
                CompactView::show(ui, &snapshot);
            }
        }

        self.previous_balance = Some(wallet_state.total_balance);
    }

    pub fn take_events(&mut self) -> Vec<ForgeEvent> {
        std::mem::take(&mut self.pending_events)
    }

    fn build_snapshot(&self, wallet_state: &WalletState) -> WalletSnapshot {
        let tranche_config = wallet_state.tranche_config.as_ref();

        let keysets = wallet_state
            .keysets
            .iter()
            .map(|kb| {
                let phase = match kb.state {
                    KeysetLifecycle::Active | KeysetLifecycle::Calculating => KeysetPhase::Active,
                    KeysetLifecycle::Melting => KeysetPhase::Melting,
                    KeysetLifecycle::Expired => KeysetPhase::Expired,
                };

                let tranche = match tranche_config.and_then(|tc| tc.tranches.get(kb.tranche_index))
                {
                    Some(td) => build_tranche_info(td, kb.tranche_index),
                    None => fallback_tranche_info(kb.tranche_index),
                };

                let melting_expiry_blocks =
                    tranche_config.map(|tc| tc.melting_expiry_blocks).unwrap_or(2016);
                let max_lifetime_secs = melting_expiry_blocks * 600;
                let secs_until_expiry = match phase {
                    KeysetPhase::Melting => max_lifetime_secs,
                    KeysetPhase::Active => max_lifetime_secs,
                    KeysetPhase::Expired => 0,
                };

                KeysetState {
                    keyset_id: kb.keyset_id.clone(),
                    phase,
                    balance: kb.balance,
                    tranche,
                    phase_age_secs: 0,
                    secs_until_expiry,
                    max_lifetime_secs,
                }
            })
            .collect();

        WalletSnapshot {
            total_balance: wallet_state.total_balance,
            keysets,
            previous_balance: self.previous_balance,
            loading: false,
        }
    }
}

fn build_tranche_info(td: &TrancheDisplay, index: usize) -> TrancheInfo {
    TrancheInfo {
        tier: tier_from_index(index),
        difficulty_min: td.difficulty_min,
        difficulty_max: td.difficulty_max,
        payout_multiplier: td.payout_multiplier,
    }
}

fn fallback_tranche_info(index: usize) -> TrancheInfo {
    let tier = tier_from_index(index);
    TrancheInfo {
        tier,
        difficulty_min: 0,
        difficulty_max: 0,
        payout_multiplier: 1.0,
    }
}

fn tier_from_index(index: usize) -> Tier {
    match index {
        0 => Tier::Iron,
        1 => Tier::Bronze,
        2 => Tier::Silver,
        3 => Tier::Gold,
        _ => Tier::Firstfruit,
    }
}
