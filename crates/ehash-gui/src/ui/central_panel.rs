use eframe::egui;

use crate::app::{ActiveView, EhashGui};
use crate::channels::{Command, KeysetLifecycle};
use crate::types::{ServiceId, ServiceState};
use crate::ui::log_viewer::render_log_viewer;

impl EhashGui {
    pub fn render_central_panel(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| match self.active_view {
            ActiveView::Stack => self.render_stack_view(ui),
            ActiveView::Lightning => self.render_lightning_view(ui),
            ActiveView::Connections => self.render_connections_view(ui),
        });
    }

    fn render_stack_view(&mut self, ui: &mut egui::Ui) {
        // Show restart-required banner for wallet-bearing services
        let mut clear_restart = false;
        let mut restart_service = None;
        if let Some((service, ref reason)) = self.restart_required {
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
        if let Some(service) = restart_service {
            self.send_command(Command::StartService(service));
        }
        if clear_restart {
            self.restart_required = None;
        }

        if let Some(service) = self.selected_service {
            // HUD card at the top
            self.render_daemon_hud(ui, service);

            ui.add_space(8.0);

            // Config section for mint
            if service == crate::types::ServiceId::EhashMint {
                let data_dir = std::env::var("XDG_DATA_HOME")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|_| {
                        let home = std::env::var("HOME").unwrap_or_else(|_| "/root".to_string());
                        std::path::PathBuf::from(home).join(".local").join("share")
                    });
                let config_path = data_dir
                    .join("ehash-mint")
                    .join("mainnet")
                    .join("config.toml");
                if config_path.exists() {
                    egui::CollapsingHeader::new("Config")
                        .default_open(false)
                        .show(ui, |ui| {
                            if let Ok(content) = std::fs::read_to_string(&config_path) {
                                egui::ScrollArea::vertical()
                                    .max_height(200.0)
                                    .show(ui, |ui| {
                                        ui.code(&content);
                                    });
                            }
                        });
                }
            }

            // Logs in a collapsible section
            egui::CollapsingHeader::new("Logs")
                .default_open(true)
                .show(ui, |ui| {
                    render_log_viewer(ui, service, &mut self.log_buffer);
                });

            // Lightning channel management (only for ehash Mint when running)
            if service == ServiceId::EhashMint {
                let mint_running = self
                    .service_states
                    .get(&ServiceId::EhashMint)
                    .map(|s| matches!(s, ServiceState::Running))
                    .unwrap_or(false);
                if mint_running {
                    self.render_wallet_section(ui);
                    self.render_lightning_section(ui);
                }
            }
        } else {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.heading("Select a service");
                ui.add_space(12.0);
                ui.label("Use the left panel to start, stop, and monitor services.");
                ui.add_space(8.0);
                if ui.button("Start All").clicked() {
                    self.send_command(Command::StartAll);
                }
            });
        }
    }

    fn render_wallet_section(&self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Wallet")
            .default_open(true)
            .show(ui, |ui| {
                let ws = &self.wallet_state;

                // Total Cashu balance
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .inner_margin(10.0)
                    .corner_radius(4.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Cashu Balance").strong());
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(format!("{} ehash", ws.total_balance))
                                    .monospace()
                                    .size(16.0),
                            );
                        });
                    });

                ui.add_space(8.0);

                // Per-unit breakdown: one Cashu unit per tranche
                if !ws.tranches.is_empty() {
                    ui.strong("Tranches");
                    ui.add_space(4.0);
                    egui::Grid::new("wallet_tranche_grid")
                        .striped(true)
                        .num_columns(6)
                        .spacing([16.0, 4.0])
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Tier").strong().small());
                            ui.label(egui::RichText::new("Unit").strong().small());
                            ui.label(egui::RichText::new("Balance").strong().small());
                            ui.label(egui::RichText::new("Active").strong().small())
                                .on_hover_text(
                                    "On the unit's active keyset; other proofs send exact only",
                                );
                            ui.label(egui::RichText::new("State").strong().small());
                            ui.label(egui::RichText::new("Est. sats").strong().small());
                            ui.end_row();

                            for t in &ws.tranches {
                                ui.label(&t.tier_label);
                                ui.label(egui::RichText::new(&t.unit).monospace());
                                ui.label(egui::RichText::new(format!("{}", t.total)).monospace());
                                ui.label(egui::RichText::new(format!("{}", t.active)).monospace());
                                let (state_label, state_color) = lifecycle_label(&t.state());
                                ui.colored_label(state_color, state_label);
                                if t.melting > 0 {
                                    ui.label(
                                        egui::RichText::new(format!("{}", t.estimated_sats))
                                            .monospace(),
                                    );
                                } else {
                                    ui.label(egui::RichText::new("-").weak());
                                }
                                ui.end_row();
                            }
                        });

                    ui.add_space(8.0);
                }

                // Per-keyset breakdown
                if !ws.keysets.is_empty() {
                    ui.strong("Keysets");
                    ui.add_space(4.0);
                    egui::Grid::new("wallet_keyset_grid")
                        .striped(true)
                        .num_columns(5)
                        .spacing([16.0, 4.0])
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Keyset ID").strong().small());
                            ui.label(egui::RichText::new("Unit").strong().small());
                            ui.label(egui::RichText::new("Balance").strong().small());
                            ui.label(egui::RichText::new("State").strong().small());
                            ui.label(egui::RichText::new("Tranche").strong().small());
                            ui.end_row();

                            for ks in &ws.keysets {
                                // Truncated keyset ID
                                let short_id = if ks.keyset_id.len() > 12 {
                                    format!("{}...", &ks.keyset_id[..12])
                                } else {
                                    ks.keyset_id.clone()
                                };
                                ui.label(egui::RichText::new(&short_id).monospace())
                                    .on_hover_text(&ks.keyset_id);

                                ui.label(egui::RichText::new(&ks.unit).monospace());

                                ui.label(
                                    egui::RichText::new(format!("{}", ks.balance)).monospace(),
                                );

                                let (state_label, state_color) = lifecycle_label(&ks.state);
                                ui.colored_label(state_color, state_label);

                                ui.label(format!("#{}", ks.tranche_index));
                                ui.end_row();
                            }
                        });

                    ui.add_space(8.0);
                }

                // LDK balances from node_info. When the LDK endpoint is
                // unreachable the balances are unknown, not zero — show a notice
                // instead of a misleading "0 sats".
                if let Some(ref info) = ws.node_info {
                    ui.strong("LDK Balances");
                    ui.add_space(4.0);
                    if !info.ldk_reachable {
                        ui.label(
                            egui::RichText::new("unavailable (LDK endpoint unreachable)")
                                .italics()
                                .weak(),
                        );
                    } else {
                        egui::Grid::new("wallet_ldk_grid")
                            .num_columns(2)
                            .spacing([16.0, 4.0])
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new("On-chain").strong().small());
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} sats",
                                        info.ldk_onchain_balance_sats
                                    ))
                                    .monospace(),
                                );
                                ui.end_row();

                                ui.label(egui::RichText::new("Lightning").strong().small());
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} sats",
                                        info.ldk_ln_balance_sats
                                    ))
                                    .monospace(),
                                );
                                ui.end_row();
                            });

                        ui.add_space(8.0);

                        // Combined total
                        let total_sats = info.ldk_onchain_balance_sats + info.ldk_ln_balance_sats;
                        egui::Frame::new()
                            .fill(ui.visuals().faint_bg_color)
                            .inner_margin(10.0)
                            .corner_radius(4.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Total Combined").strong());
                                    ui.add_space(12.0);
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} ehash + {} sats",
                                            ws.total_balance, total_sats
                                        ))
                                        .monospace(),
                                    );
                                });
                            });
                    }
                }
            });
    }

    fn render_lightning_section(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Lightning")
            .default_open(false)
            .show(ui, |ui| {
                if let Some(ref info) = self.wallet_state.node_info {
                    let active = info.ldk_channels.iter().filter(|c| c.is_usable).count();
                    let total = info.ldk_channels.len();
                    let total_local: u64 =
                        info.ldk_channels.iter().map(|c| c.local_balance_sats).sum();

                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "{} channels ({} active) | {} sats local",
                            total, active, total_local
                        ));
                    });
                } else {
                    ui.label("Node info unavailable.");
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Full channel management in");
                    if ui
                        .link("Lightning view")
                        .on_hover_text("Switch to the Lightning tab")
                        .clicked()
                    {
                        self.active_view = ActiveView::Lightning;
                    }
                });

                // Keep action status visible here too (within its TTL)
                if let Some((status, is_error)) = self.ln_form.fresh_action_status() {
                    let color = if is_error {
                        egui::Color32::from_rgb(255, 80, 80)
                    } else {
                        egui::Color32::from_rgb(80, 220, 80)
                    };
                    ui.colored_label(color, status);
                }
            });
    }
}

/// Label and color for a keyset lifecycle state.
fn lifecycle_label(state: &KeysetLifecycle) -> (&'static str, egui::Color32) {
    match state {
        KeysetLifecycle::Active => ("Active", egui::Color32::from_rgb(80, 200, 120)),
        KeysetLifecycle::Calculating => ("Calculating", egui::Color32::from_rgb(255, 200, 50)),
        KeysetLifecycle::Melting => ("Melting", egui::Color32::from_rgb(100, 180, 255)),
        KeysetLifecycle::Expired => ("Expired", egui::Color32::from_rgb(158, 158, 158)),
    }
}
