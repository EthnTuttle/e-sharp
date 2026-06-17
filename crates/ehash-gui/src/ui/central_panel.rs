use eframe::egui;

use crate::app::{ActiveView, EhashGui, ForgeSubTab};
use crate::channels::Command;
use crate::types::{ServiceId, ServiceState};
use crate::ui::log_viewer::render_log_viewer;
use crate::wallet::task::WalletCommand;

impl EhashGui {
    pub fn render_central_panel(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            match self.active_view {
                ActiveView::Forge => self.render_forge_view(ui),
                ActiveView::Mining => self.render_mining_view(ui),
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
            if ui
                .selectable_label(self.forge_sub_tab == ForgeSubTab::Node, "Node")
                .clicked()
            {
                self.forge_sub_tab = ForgeSubTab::Node;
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
            ForgeSubTab::Node => {
                self.render_node_view(ui);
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
                if ui.button("Start Stack").clicked() {
                    self.active_view = ActiveView::Stack;
                }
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

    fn render_node_view(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            if let Some(ref info) = self.wallet_state.node_info {
                // --- Mint Info ---
                ui.heading("Mint");
                egui::Grid::new("mint_info_grid")
                    .num_columns(2)
                    .spacing([20.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("Name:");
                        ui.label(&info.mint_name);
                        ui.end_row();

                        if !info.mint_version.is_empty() {
                            ui.strong("Version:");
                            ui.label(&info.mint_version);
                            ui.end_row();
                        }

                        ui.strong("HTTP API:");
                        ui.label(format!("127.0.0.1:{}", info.http_port));
                        ui.end_row();

                        ui.strong("Sv2 Noise:");
                        ui.label(format!("0.0.0.0:{}", info.sv2_port));
                        ui.end_row();

                        if !info.authority_pubkey.is_empty() {
                            ui.strong("Authority pubkey:");
                            let short = if info.authority_pubkey.len() > 16 {
                                format!("{}...{}", &info.authority_pubkey[..8], &info.authority_pubkey[info.authority_pubkey.len()-8..])
                            } else {
                                info.authority_pubkey.clone()
                            };
                            if ui.label(&short).on_hover_text("Click to copy full key").clicked() {
                                ui.ctx().copy_text(info.authority_pubkey.clone());
                            }
                            ui.end_row();
                        }
                    });

                // --- BOLT12 Offer ---
                ui.add_space(12.0);
                ui.heading("BOLT12 Offer");
                if let Some(ref offer) = info.bolt12_offer {
                    ui.label("Inbound payments to this offer trigger keyset rotation:");
                    ui.add_space(4.0);
                    let short_offer = if offer.len() > 60 {
                        format!("{}...", &offer[..60])
                    } else {
                        offer.clone()
                    };
                    if ui.code(&short_offer).on_hover_text("Click to copy full offer").clicked() {
                        ui.ctx().copy_text(offer.clone());
                    }
                } else {
                    ui.label("No BOLT12 offer available (LDK not enabled or not started).");
                }

                // --- Keyset Lifecycle ---
                ui.add_space(12.0);
                ui.heading("Keysets");
                if self.wallet_state.keysets.is_empty() {
                    ui.label("No keysets yet.");
                } else {
                    egui::Grid::new("node_keyset_grid")
                        .striped(true)
                        .num_columns(4)
                        .show(ui, |ui| {
                            ui.strong("ID");
                            ui.strong("State");
                            ui.strong("Balance");
                            ui.strong("Tranche");
                            ui.end_row();

                            for ks in &self.wallet_state.keysets {
                                let short_id = if ks.keyset_id.len() > 12 {
                                    format!("{}...", &ks.keyset_id[..12])
                                } else {
                                    ks.keyset_id.clone()
                                };
                                ui.label(&short_id).on_hover_text(&ks.keyset_id);
                                let state_label = match ks.state {
                                    crate::channels::KeysetLifecycle::Active => "Active",
                                    crate::channels::KeysetLifecycle::Calculating => "Calculating",
                                    crate::channels::KeysetLifecycle::Melting => "Melting",
                                    crate::channels::KeysetLifecycle::Expired => "Expired",
                                };
                                ui.label(state_label);
                                ui.label(format!("{}", ks.balance));
                                ui.label(format!("T{}", ks.tranche_index));
                                ui.end_row();
                            }
                        });
                }

                // --- LDK / Lightning ---
                ui.add_space(12.0);
                ui.heading("Lightning (LDK)");
                if let Some(ref node_id) = info.ldk_node_id {
                    egui::Grid::new("ldk_info_grid")
                        .num_columns(2)
                        .spacing([20.0, 4.0])
                        .show(ui, |ui| {
                            ui.strong("Node ID:");
                            let short_node = format!("{}...{}", &node_id[..8], &node_id[node_id.len()-8..]);
                            if ui.label(&short_node).on_hover_text("Click to copy").clicked() {
                                ui.ctx().copy_text(node_id.clone());
                            }
                            ui.end_row();

                            if let Some(port) = info.ldk_listen_port {
                                ui.strong("P2P Listen:");
                                ui.label(format!("0.0.0.0:{}", port));
                                ui.end_row();
                            }

                            ui.strong("On-chain:");
                            ui.label(format!("{} sats", info.ldk_onchain_balance_sats));
                            ui.end_row();

                            ui.strong("LN balance:");
                            ui.label(format!("{} sats", info.ldk_ln_balance_sats));
                            ui.end_row();
                        });

                    // Channels
                    ui.add_space(8.0);
                    ui.strong(format!("Channels ({})", info.ldk_channels.len()));
                    if info.ldk_channels.is_empty() {
                        ui.label("No channels open. Open a channel to enable melt payouts.");
                    } else {
                        egui::Grid::new("channels_grid")
                            .striped(true)
                            .num_columns(5)
                            .show(ui, |ui| {
                                ui.strong("Peer");
                                ui.strong("Capacity");
                                ui.strong("Local");
                                ui.strong("Remote");
                                ui.strong("Status");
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
                                    ui.end_row();
                                }
                            });
                    }
                } else {
                    ui.label("LDK not running. Enable [ldk] in config for Lightning payouts.");
                }

                // --- Connection Info (for JDC) ---
                ui.add_space(12.0);
                ui.heading("JDC Connection");
                ui.label("Configure your JDC with these values:");
                ui.add_space(4.0);
                egui::Grid::new("jdc_conn_grid")
                    .num_columns(2)
                    .spacing([20.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("address:");
                        ui.label("127.0.0.1");
                        ui.end_row();

                        ui.strong("port:");
                        ui.label(format!("{}", info.sv2_port));
                        ui.end_row();

                        ui.strong("authority_pubkey:");
                        let pk = if info.authority_pubkey.is_empty() {
                            "(not yet configured)".to_string()
                        } else if info.authority_pubkey.len() > 16 {
                            format!("{}...{}", &info.authority_pubkey[..8], &info.authority_pubkey[info.authority_pubkey.len()-8..])
                        } else {
                            info.authority_pubkey.clone()
                        };
                        if ui.label(&pk).on_hover_text("Click to copy").clicked() {
                            ui.ctx().copy_text(info.authority_pubkey.clone());
                        }
                        ui.end_row();
                    });
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.heading("Connecting to mint...");
                    ui.label("Waiting for the mint HTTP API to respond.");
                    ui.add_space(8.0);
                    ui.label("If the mint isn't running, switch to the Stack tab and start it.");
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
