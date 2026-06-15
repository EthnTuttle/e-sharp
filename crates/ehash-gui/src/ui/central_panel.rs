use eframe::egui;

use crate::app::{ActiveView, EhashGui};
use crate::ui::log_viewer::render_log_viewer;

impl EhashGui {
    pub fn render_central_panel(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            match self.active_view {
                ActiveView::Forge => self.render_forge_view(ui),
                ActiveView::Daemons => self.render_daemon_view(ui),
                ActiveView::Wallet => self.render_wallet_view(ui),
            }
        });
    }

    fn render_forge_view(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.forge_state.render(ui, &self.wallet_state);
        });
        let events = self.forge_state.take_events();
        for event in events {
            match event {
                refiner_fire::ForgeEvent::MeltRequested { keyset_id, amount, invoice } => {
                    self.send_wallet_command(
                        crate::wallet::task::WalletCommand::ExecuteMelt { keyset_id, amount, invoice },
                    );
                }
                refiner_fire::ForgeEvent::RefreshRequested => {
                    self.send_wallet_command(
                        crate::wallet::task::WalletCommand::RefreshBalance,
                    );
                }
            }
        }
    }

    fn render_daemon_view(&mut self, ui: &mut egui::Ui) {
        if let Some(service) = self.selected_service {
            ui.heading(format!("{} Logs", service.display_name()));

            // Show resource stats if available
            if let Some(stats) = self.resource_stats.get(&(self.active_slot, service)) {
                ui.horizontal(|ui| {
                    ui.label(format!("CPU: {:.1}%", stats.cpu_percent));
                    ui.separator();
                    ui.label(format!("RSS: {:.1} MB", stats.rss_mb));
                });
            }

            ui.separator();
            render_log_viewer(ui, service, &mut self.log_buffer);
        } else {
            ui.centered_and_justified(|ui| {
                ui.label("Select a service to view its logs");
            });
        }
    }

    fn render_wallet_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Wallet");
        ui.separator();

        ui.horizontal(|ui| {
            ui.label(format!(
                "Total Balance: {} ehash",
                self.wallet_state.total_balance
            ));
            if ui.button("Refresh").clicked() {
                self.send_wallet_command(
                    crate::wallet::task::WalletCommand::RefreshBalance,
                );
            }
        });

        ui.separator();
        ui.heading("Keysets");

        if self.wallet_state.keysets.is_empty() {
            ui.label("No keysets found. Start the mint and mine some shares.");
        } else {
            egui::Grid::new("keyset_grid")
                .striped(true)
                .num_columns(3)
                .show(ui, |ui| {
                    ui.strong("Keyset");
                    ui.strong("Balance");
                    ui.strong("State");
                    ui.end_row();

                    for keyset in &self.wallet_state.keysets {
                        ui.label(&keyset.keyset_id);
                        ui.label(format!("{}", keyset.balance));
                        ui.label(format!("{:?}", keyset.state));
                        ui.end_row();
                    }
                });
        }

        ui.separator();
        ui.heading("Melt");
        ui.label("Melt tokens to receive Bitcoin via Lightning");
        ui.add_space(4.0);
        self.render_melt_form(ui);

        ui.separator();
        ui.heading("Tranches");
        ui.label("Configure difficulty tranches for share validation");
        ui.add_space(4.0);
        self.render_tranche_panel(ui);
    }
}
