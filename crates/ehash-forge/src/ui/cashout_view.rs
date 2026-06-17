//! Cashout view — melt form for converting ehash to sats via BOLT11 invoice.

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use crate::wallet_task::{WalletCommand, WalletState};

/// Render the cashout (melt) view.
pub fn render(
    ui: &mut egui::Ui,
    wallet_state: &WalletState,
    _cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    ui.heading("Cashout");
    ui.add_space(8.0);

    if wallet_state.loading {
        ui.spinner();
        ui.label("Loading wallet state...");
        return;
    }

    ui.label(format!("Available balance: {} ehash", wallet_state.total_balance));
    ui.add_space(16.0);

    ui.separator();
    ui.add_space(8.0);

    // Placeholder for the melt form
    ui.colored_label(
        egui::Color32::from_rgb(180, 180, 100),
        "Melt form coming soon — use the Wallet tab's Forge button for now.",
    );
    ui.add_space(8.0);
    ui.label("The Wallet tab provides melt functionality via the Forge button on melting keysets.");
}
