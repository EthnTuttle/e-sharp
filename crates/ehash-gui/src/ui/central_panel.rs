use eframe::egui;

use crate::app::EhashGui;
use crate::channels::{Command, KeysetLifecycle};
use crate::types::{ServiceId, ServiceState};
use crate::ui::log_viewer::render_log_viewer;
use crate::wallet::task::WalletCommand;

impl EhashGui {
    pub fn render_central_panel(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            self.render_stack_view(ui);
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

                // Per-keyset breakdown
                if !ws.keysets.is_empty() {
                    ui.strong("Keysets");
                    ui.add_space(4.0);
                    egui::Grid::new("wallet_keyset_grid")
                        .striped(true)
                        .num_columns(4)
                        .spacing([16.0, 4.0])
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Keyset ID").strong().small());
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
                                ui.label(
                                    egui::RichText::new(&short_id).monospace(),
                                ).on_hover_text(&ks.keyset_id);

                                ui.label(
                                    egui::RichText::new(format!("{}", ks.balance)).monospace(),
                                );

                                let (state_label, state_color) = match &ks.state {
                                    KeysetLifecycle::Active => (
                                        "Active",
                                        egui::Color32::from_rgb(80, 200, 120),
                                    ),
                                    KeysetLifecycle::Calculating => (
                                        "Calculating",
                                        egui::Color32::from_rgb(255, 200, 50),
                                    ),
                                    KeysetLifecycle::Melting => (
                                        "Melting",
                                        egui::Color32::from_rgb(100, 180, 255),
                                    ),
                                    KeysetLifecycle::Expired => (
                                        "Expired",
                                        egui::Color32::from_rgb(158, 158, 158),
                                    ),
                                };
                                ui.colored_label(state_color, state_label);

                                ui.label(format!("#{}", ks.tranche_index));
                                ui.end_row();
                            }
                        });

                    ui.add_space(8.0);
                }

                // LDK balances from node_info
                if let Some(ref info) = ws.node_info {
                    ui.strong("LDK Balances");
                    ui.add_space(4.0);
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
                    let total_sats =
                        info.ldk_onchain_balance_sats + info.ldk_ln_balance_sats;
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
            });
    }

    fn render_lightning_section(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Lightning")
            .default_open(false)
            .show(ui, |ui| {
                // 1. Get Funding Address
                ui.horizontal(|ui| {
                    if ui.button("Get Funding Address").clicked() {
                        self.send_wallet_command(WalletCommand::GetFundingAddress);
                    }
                    if let Some(ref addr) = self.ln_form.funding_address {
                        let short = if addr.len() > 40 {
                            format!("{}...", &addr[..40])
                        } else {
                            addr.clone()
                        };
                        ui.monospace(&short);
                        if ui.small_button("Copy").clicked() {
                            ui.ctx().copy_text(addr.clone());
                        }
                    }
                });

                ui.add_space(8.0);

                // 2. Channels table
                ui.strong("Channels");
                if let Some(ref info) = self.wallet_state.node_info {
                    if info.ldk_channels.is_empty() {
                        ui.label("No channels open.");
                    } else {
                        let mut close_request: Option<(String, String)> = None;
                        egui::Grid::new("ln_channels_grid")
                            .striped(true)
                            .num_columns(6)
                            .show(ui, |ui| {
                                ui.strong("Peer");
                                ui.strong("Capacity");
                                ui.strong("Local");
                                ui.strong("Remote");
                                ui.strong("Status");
                                ui.strong("");
                                ui.end_row();

                                for ch in &info.ldk_channels {
                                    let short_peer = if ch.peer_node_id.len() > 12 {
                                        format!("{}...", &ch.peer_node_id[..12])
                                    } else {
                                        ch.peer_node_id.clone()
                                    };
                                    ui.label(&short_peer).on_hover_text(&ch.peer_node_id);
                                    ui.label(format!("{}", ch.capacity_sats));
                                    ui.label(format!("{}", ch.local_balance_sats));
                                    ui.label(format!("{}", ch.remote_balance_sats));
                                    ui.label(if ch.is_usable { "Active" } else { "Inactive" });
                                    if ui.small_button("Close").clicked() {
                                        close_request = Some((
                                            ch.user_channel_id.clone(),
                                            ch.peer_node_id.clone(),
                                        ));
                                    }
                                    ui.end_row();
                                }
                            });
                        if let Some((channel_id, peer_id)) = close_request {
                            self.send_wallet_command(WalletCommand::CloseChannel {
                                user_channel_id: channel_id,
                                counterparty_node_id: peer_id,
                                force: false,
                            });
                        }
                    }
                } else {
                    ui.label("Node info unavailable.");
                }

                ui.add_space(12.0);

                // 3. Connect Peer form
                ui.strong("Connect Peer");
                egui::Grid::new("connect_peer_grid")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("Node ID:");
                        ui.text_edit_singleline(&mut self.ln_form.connect_node_id);
                        ui.end_row();

                        ui.label("Address:");
                        ui.text_edit_singleline(&mut self.ln_form.connect_address);
                        ui.end_row();
                    });
                if ui.button("Connect").clicked() {
                    let node_id = self.ln_form.connect_node_id.trim().to_string();
                    let address = self.ln_form.connect_address.trim().to_string();
                    if !node_id.is_empty() && !address.is_empty() {
                        self.send_wallet_command(WalletCommand::ConnectPeer {
                            node_id,
                            address,
                        });
                    }
                }

                ui.add_space(12.0);

                // 4. Open Channel form
                ui.strong("Open Channel");
                egui::Grid::new("open_channel_grid")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("Peer Node ID:");
                        ui.text_edit_singleline(&mut self.ln_form.open_node_id);
                        ui.end_row();

                        ui.label("Address:");
                        ui.text_edit_singleline(&mut self.ln_form.open_address);
                        ui.end_row();

                        ui.label("Amount (sats):");
                        ui.text_edit_singleline(&mut self.ln_form.open_amount_sats);
                        ui.end_row();

                        ui.label("Push (msat):");
                        ui.text_edit_singleline(&mut self.ln_form.open_push_msat);
                        ui.end_row();
                    });
                if ui.button("Open Channel").clicked() {
                    let node_id = self.ln_form.open_node_id.trim().to_string();
                    let address = self.ln_form.open_address.trim().to_string();
                    let amount_sats: u64 = self
                        .ln_form
                        .open_amount_sats
                        .trim()
                        .parse()
                        .unwrap_or(0);
                    let push_msat: Option<u64> = {
                        let s = self.ln_form.open_push_msat.trim();
                        if s.is_empty() {
                            None
                        } else {
                            s.parse().ok()
                        }
                    };
                    if !node_id.is_empty() && !address.is_empty() && amount_sats > 0 {
                        self.send_wallet_command(WalletCommand::OpenChannel {
                            node_id,
                            address,
                            amount_sats,
                            push_msat,
                        });
                    }
                }

                ui.add_space(8.0);

                // 5. Action status line
                if let Some(ref status) = self.ln_form.action_status {
                    let color = if self.ln_form.action_is_error {
                        egui::Color32::from_rgb(255, 80, 80)
                    } else {
                        egui::Color32::from_rgb(80, 220, 80)
                    };
                    ui.colored_label(color, status);
                }
            });
    }
}
