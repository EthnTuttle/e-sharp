use eframe::egui;

use crate::app::{ActiveView, EhashGui, ForgeSubTab};
use crate::channels::SlotCommand;
use crate::ui::log_viewer::render_log_viewer;

impl EhashGui {
    pub fn render_central_panel(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            match self.active_view {
                ActiveView::Forge => self.render_forge_view(ui),
                ActiveView::Stack => self.render_stack_view(ui),
            }
        });
    }

    fn render_forge_view(&mut self, ui: &mut egui::Ui) {
        // Balance header (always visible across sub-tabs)
        ui.horizontal(|ui| {
            ui.heading(format!("{} ehash", self.wallet_state.total_balance));
            if ui.button("Refresh").clicked() {
                self.send_wallet_command(
                    crate::wallet::task::WalletCommand::RefreshBalance,
                );
            }
        });
        ui.separator();

        // Sub-tab bar
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.forge_sub_tab == ForgeSubTab::Ingots, "Ingots")
                .clicked()
            {
                self.forge_sub_tab = ForgeSubTab::Ingots;
            }
            if ui
                .selectable_label(self.forge_sub_tab == ForgeSubTab::Compact, "Compact")
                .clicked()
            {
                self.forge_sub_tab = ForgeSubTab::Compact;
            }
            if ui
                .selectable_label(self.forge_sub_tab == ForgeSubTab::Cashout, "Cashout")
                .clicked()
            {
                self.forge_sub_tab = ForgeSubTab::Cashout;
            }
            if ui
                .selectable_label(self.forge_sub_tab == ForgeSubTab::Tranches, "Tranches")
                .clicked()
            {
                self.forge_sub_tab = ForgeSubTab::Tranches;
            }
        });
        ui.separator();

        // Sub-tab content
        match self.forge_sub_tab {
            ForgeSubTab::Ingots => {
                self.render_ingots_view(ui);
            }
            ForgeSubTab::Compact => {
                self.render_compact_view(ui);
            }
            ForgeSubTab::Cashout => {
                self.render_cashout_view(ui);
            }
            ForgeSubTab::Tranches => {
                self.render_tranches_view(ui);
            }
        }
    }

    fn render_ingots_view(&mut self, ui: &mut egui::Ui) {
        if self.wallet_state.keysets.is_empty() && self.wallet_state.total_balance == 0 {
            // Empty state guidance
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.heading("No mining activity yet");
                ui.add_space(12.0);
                ui.label("To start earning ehash:");
                ui.add_space(8.0);
                ui.label("1. Start the service stack (Stack tab)");
                ui.label("2. Configure your tranches");
                ui.label("3. Mining shares will appear here automatically");
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if ui.button("Start Stack").clicked() {
                        self.active_view = ActiveView::Stack;
                    }
                    if ui.button("Configure Tranches").clicked() {
                        self.forge_sub_tab = ForgeSubTab::Tranches;
                    }
                });
            });
        } else {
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
    }

    fn render_compact_view(&mut self, ui: &mut egui::Ui) {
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
                        let state_text = format!("{:?}", keyset.state);
                        let response = ui.label(&state_text);
                        match keyset.state {
                            crate::channels::KeysetLifecycle::Active => {
                                response.on_hover_text("Accumulating mining shares. Cannot melt yet \u{2014} waiting for a payout trigger.");
                            }
                            crate::channels::KeysetLifecycle::Calculating => {
                                response.on_hover_text("Computing ehash:sat ratio. Waiting for confirmations.");
                            }
                            crate::channels::KeysetLifecycle::Melting => {
                                response.on_hover_text("Ready to cash out! Redeem before the window expires.");
                            }
                            crate::channels::KeysetLifecycle::Expired => {
                                response.on_hover_text("Redemption window closed. Tokens can no longer be redeemed.");
                            }
                        }
                        ui.end_row();
                    }
                });
        }
    }

    fn render_cashout_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Melt");
        ui.label("Convert ehash tokens to Bitcoin via Lightning");
        ui.add_space(8.0);
        self.render_melt_form(ui);
    }

    fn render_tranches_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Tranches");
        ui.add_space(4.0);
        ui.label(
            "Tranches define difficulty bands for mining shares. \
             Higher-difficulty shares earn more ehash per unit of work. \
             If unsure, 'Standard 4-tier' works for most setups."
        );
        ui.add_space(8.0);
        self.render_tranche_panel(ui);
    }

    fn render_stack_view(&mut self, ui: &mut egui::Ui) {
        // Show restart-required banner for wallet-bearing services
        let mut clear_restart = false;
        let mut restart_service = None;
        if let Some((slot, service, ref reason)) = self.restart_required {
            if slot == self.active_slot {
                ui.add_space(8.0);
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(50, 30, 30))
                    .inner_margin(12.0)
                    .corner_radius(4.0)
                    .show(ui, |ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 100, 100),
                            format!("{} crashed", service.display_name()),
                        );
                        ui.label(reason);
                        ui.add_space(4.0);
                        ui.label(
                            "Review logs before restarting. LDK channel state may need verification.",
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("Restart").clicked() {
                                restart_service = Some(service);
                                clear_restart = true;
                            }
                            if ui.button("Dismiss").clicked() {
                                clear_restart = true;
                            }
                        });
                    });
                ui.add_space(8.0);
            }
        }
        if let Some(service) = restart_service {
            self.send_command(SlotCommand::StartService {
                slot: self.active_slot,
                service,
            });
        }
        if clear_restart {
            self.restart_required = None;
        }

        if let Some(service) = self.selected_service {
            ui.heading(format!("{} Logs", service.display_name()));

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
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.heading("Select a service to view its logs");
                ui.add_space(12.0);
                ui.label("Use the left panel to start, stop, and monitor services.");
                ui.add_space(8.0);
                if ui.button("Start All").clicked() {
                    self.send_command(SlotCommand::StartAll { slot: self.active_slot });
                }
            });
        }
    }
}
