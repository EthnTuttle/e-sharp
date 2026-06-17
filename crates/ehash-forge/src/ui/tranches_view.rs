//! Tranches view — read-only display of tranche configuration from the mint.

use eframe::egui;

use crate::wallet_task::WalletState;

/// Render the tranches configuration view.
pub fn render(ui: &mut egui::Ui, wallet_state: &WalletState) {
    ui.heading("Tranche Configuration");
    ui.add_space(8.0);

    if wallet_state.loading {
        ui.spinner();
        ui.label("Loading tranche config...");
        return;
    }

    match &wallet_state.tranche_config {
        Some(config) => {
            ui.label(format!(
                "Melting expiry: {} blocks (~{} days)",
                config.melting_expiry_blocks,
                config.melting_expiry_blocks * 10 / 1440
            ));
            ui.add_space(12.0);

            egui::Grid::new("tranches_grid")
                .num_columns(5)
                .spacing([16.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    // Header row
                    ui.strong("Tier");
                    ui.strong("Index");
                    ui.strong("Difficulty Range");
                    ui.strong("Multiplier");
                    ui.end_row();

                    for tranche in &config.tranches {
                        ui.label(&tranche.tier_label);
                        ui.label(format!("{}", tranche.index));
                        ui.label(format!(
                            "2^{} - 2^{}",
                            tranche.difficulty_min, tranche.difficulty_max
                        ));
                        ui.label(format!("{}x", tranche.payout_multiplier));
                        ui.end_row();
                    }
                });
        }
        None => {
            ui.colored_label(
                egui::Color32::from_rgb(200, 150, 100),
                "Could not fetch tranche configuration from mint.",
            );
            ui.label("Ensure the mint is reachable and try again.");
        }
    }
}
