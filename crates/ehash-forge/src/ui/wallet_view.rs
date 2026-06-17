//! Wallet view — rendered via refiner-fire ForgeView in app.rs directly.
//!
//! This module is reserved for any additional wallet UI that wraps or extends
//! the ForgeView widget (e.g., a wallet address display, export/import).

use eframe::egui;

use crate::wallet_task::WalletState;

/// Render supplementary wallet info below the ForgeView (if needed in future).
#[allow(dead_code)]
pub fn render(ui: &mut egui::Ui, wallet_state: &WalletState) {
    if wallet_state.loading {
        ui.spinner();
        ui.label("Connecting to mint...");
        return;
    }

    ui.heading(format!("{} ehash total", wallet_state.total_balance));
    ui.label(format!("{} keysets tracked", wallet_state.keysets.len()));
}
