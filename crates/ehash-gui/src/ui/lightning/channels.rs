use eframe::egui;

use crate::app::EhashGui;
use crate::wallet::task::WalletCommand;

impl EhashGui {
    pub fn render_ln_channels(&mut self, ui: &mut egui::Ui) {
        // Auto-fetch peers once on first open so the panel doesn't misleadingly
        // show "No peers connected" until a manual Refresh. Gated on a flag, not
        // on peers.is_empty(), so a genuinely empty list doesn't re-dispatch every
        // frame.
        if !self.ln_view.peers_loaded {
            self.ln_view.peers_loaded = true;
            self.send_wallet_command(WalletCommand::FetchPeers);
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            self.render_channel_list(ui);
            ui.add_space(16.0);
            self.render_connect_peer_form(ui);
            ui.add_space(16.0);
            self.render_open_channel_form(ui);
            ui.add_space(16.0);
            self.render_peers_section(ui);
            ui.add_space(8.0);
            self.render_ln_action_status(ui);
        });
    }

    fn render_channel_list(&mut self, ui: &mut egui::Ui) {
        ui.heading("Channels");
        ui.add_space(4.0);

        // Get Funding Address button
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
                ui.monospace(&short).on_hover_text(addr);
                if ui.small_button("Copy").clicked() {
                    ui.ctx().copy_text(addr.clone());
                }
            }
        });

        ui.add_space(8.0);

        let node_info = self.wallet_state.node_info.clone();

        match node_info {
            None => {
                ui.label("Node info unavailable.");
            }
            Some(ref info) if info.ldk_channels.is_empty() => {
                ui.label("No channels open.");
            }
            Some(ref info) => {
                let mut close_request: Option<(String, String, bool)> = None;
                let mut clicked_channel: Option<String> = None;

                for ch in &info.ldk_channels {
                    let is_selected = self
                        .ln_view
                        .selected_channel_id
                        .as_ref()
                        .map(|id| id == &ch.user_channel_id)
                        .unwrap_or(false);

                    let frame_fill = if is_selected {
                        ui.visuals().selection.bg_fill
                    } else {
                        ui.visuals().faint_bg_color
                    };

                    egui::Frame::new()
                        .fill(frame_fill)
                        .inner_margin(8.0)
                        .corner_radius(4.0)
                        .show(ui, |ui| {
                            // Liquidity bar
                            let capacity = ch.capacity_sats.max(1);
                            let local_ratio = ch.local_balance_sats as f32 / capacity as f32;

                            let bar_width = ui.available_width().min(300.0);
                            let bar_height = 10.0;
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(bar_width, bar_height),
                                egui::Sense::hover(),
                            );

                            let painter = ui.painter();
                            // Remote (blue) background
                            painter.rect_filled(rect, 3.0, egui::Color32::from_rgb(60, 120, 200));
                            // Local (green) foreground
                            let local_width = rect.width() * local_ratio;
                            let local_rect = egui::Rect::from_min_size(
                                rect.min,
                                egui::vec2(local_width, bar_height),
                            );
                            painter.rect_filled(
                                local_rect,
                                3.0,
                                egui::Color32::from_rgb(80, 200, 120),
                            );

                            ui.add_space(4.0);

                            // Channel summary row
                            ui.horizontal(|ui| {
                                let short_peer = if ch.peer_node_id.len() > 12 {
                                    format!("{}...", &ch.peer_node_id[..12])
                                } else {
                                    ch.peer_node_id.clone()
                                };

                                if ui
                                    .selectable_label(is_selected, &short_peer)
                                    .on_hover_text(&ch.peer_node_id)
                                    .clicked()
                                {
                                    clicked_channel = Some(ch.user_channel_id.clone());
                                }

                                ui.separator();
                                ui.label(format!("cap: {}", ch.capacity_sats));
                                ui.separator();
                                ui.label(format!("local: {}", ch.local_balance_sats));
                                ui.separator();
                                ui.label(format!("remote: {}", ch.remote_balance_sats));
                                ui.separator();

                                let status_color = if ch.is_usable {
                                    egui::Color32::from_rgb(80, 200, 120)
                                } else {
                                    egui::Color32::from_rgb(200, 200, 80)
                                };
                                ui.colored_label(
                                    status_color,
                                    if ch.is_usable { "Active" } else { "Inactive" },
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        // Force close button
                                        let confirming_force = self
                                            .ln_view
                                            .confirm_force_close
                                            .as_ref()
                                            .map(|id| id == &ch.user_channel_id)
                                            .unwrap_or(false);

                                        if confirming_force {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(255, 100, 100),
                                                "Confirm force close?",
                                            );
                                            if ui.small_button("Yes").clicked() {
                                                close_request = Some((
                                                    ch.user_channel_id.clone(),
                                                    ch.peer_node_id.clone(),
                                                    true,
                                                ));
                                                self.ln_view.confirm_force_close = None;
                                            }
                                            if ui.small_button("No").clicked() {
                                                self.ln_view.confirm_force_close = None;
                                            }
                                        } else {
                                            if ui.small_button("Force").clicked() {
                                                self.ln_view.confirm_force_close =
                                                    Some(ch.user_channel_id.clone());
                                            }
                                        }

                                        // Cooperative close button
                                        if ui.small_button("Close").clicked() {
                                            close_request = Some((
                                                ch.user_channel_id.clone(),
                                                ch.peer_node_id.clone(),
                                                false,
                                            ));
                                        }
                                    },
                                );
                            });

                            // Expanded detail when selected
                            if is_selected {
                                ui.add_space(4.0);
                                ui.separator();
                                ui.add_space(4.0);

                                egui::Grid::new(format!("ch_detail_{}", ch.user_channel_id))
                                    .num_columns(2)
                                    .spacing([12.0, 4.0])
                                    .show(ui, |ui| {
                                        ui.label("Channel ID:");
                                        ui.monospace(&ch.user_channel_id);
                                        ui.end_row();

                                        ui.label("Peer Node ID:");
                                        ui.horizontal(|ui| {
                                            ui.monospace(&ch.peer_node_id);
                                            if ui.small_button("Copy").clicked() {
                                                ui.ctx().copy_text(ch.peer_node_id.clone());
                                            }
                                        });
                                        ui.end_row();

                                        ui.label("Capacity:");
                                        ui.monospace(format!("{} sats", ch.capacity_sats));
                                        ui.end_row();

                                        ui.label("Local balance:");
                                        ui.monospace(format!("{} sats", ch.local_balance_sats));
                                        ui.end_row();

                                        ui.label("Remote balance:");
                                        ui.monospace(format!("{} sats", ch.remote_balance_sats));
                                        ui.end_row();

                                        ui.label("Usable:");
                                        ui.label(if ch.is_usable { "Yes" } else { "No" });
                                        ui.end_row();
                                    });
                            }
                        });

                    ui.add_space(4.0);
                }

                // Handle channel selection toggle
                if let Some(id) = clicked_channel {
                    if self.ln_view.selected_channel_id.as_ref() == Some(&id) {
                        self.ln_view.selected_channel_id = None;
                    } else {
                        self.ln_view.selected_channel_id = Some(id);
                    }
                }

                // Handle close request
                if let Some((channel_id, peer_id, force)) = close_request {
                    self.send_wallet_command(WalletCommand::CloseChannel {
                        user_channel_id: channel_id,
                        counterparty_node_id: peer_id,
                        force,
                    });
                }
            }
        }
    }

    fn render_connect_peer_form(&mut self, ui: &mut egui::Ui) {
        ui.heading("Connect Peer");
        ui.add_space(4.0);

        egui::Grid::new("ln_connect_peer_grid")
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label("Node ID:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.ln_form.connect_node_id)
                        .desired_width(400.0),
                );
                ui.end_row();

                ui.label("Address:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.ln_form.connect_address)
                        .desired_width(400.0),
                );
                ui.end_row();
            });

        ui.add_space(4.0);
        if ui.button("Connect").clicked() {
            let node_id = self.ln_form.connect_node_id.trim().to_string();
            let address = self.ln_form.connect_address.trim().to_string();
            if !node_id.is_empty() && !address.is_empty() {
                self.send_wallet_command(WalletCommand::ConnectPeer { node_id, address });
            } else {
                self.ln_form.set_action_status(
                    "Enter both a node ID and address to connect.".to_string(),
                    true,
                );
            }
        }
    }

    fn render_open_channel_form(&mut self, ui: &mut egui::Ui) {
        ui.heading("Open Channel");
        ui.add_space(4.0);

        egui::Grid::new("ln_open_channel_grid")
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label("Peer Node ID:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.ln_form.open_node_id).desired_width(400.0),
                );
                ui.end_row();

                ui.label("Address:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.ln_form.open_address).desired_width(400.0),
                );
                ui.end_row();

                ui.label("Amount (sats):");
                ui.add(
                    egui::TextEdit::singleline(&mut self.ln_form.open_amount_sats)
                        .desired_width(120.0),
                );
                ui.end_row();

                ui.label("Push (msat):");
                ui.add(
                    egui::TextEdit::singleline(&mut self.ln_form.open_push_msat)
                        .desired_width(120.0),
                );
                ui.end_row();
            });

        // The backend (cdk-ldk-node /api/channels/open) always opens an announced
        // (public) channel, so no "Announce" toggle is offered — it would be a
        // control with no effect.

        ui.add_space(4.0);
        if ui.button("Open Channel").clicked() {
            let node_id = self.ln_form.open_node_id.trim().to_string();
            let address = self.ln_form.open_address.trim().to_string();
            let amount_parse = self.ln_form.open_amount_sats.trim().parse::<u64>();
            // A non-empty push that fails to parse is an error, not silently "no push".
            let push_str = self.ln_form.open_push_msat.trim().to_string();
            let push_parse: Result<Option<u64>, ()> = if push_str.is_empty() {
                Ok(None)
            } else {
                push_str.parse::<u64>().map(Some).map_err(|_| ())
            };

            if node_id.is_empty() || address.is_empty() {
                self.ln_form.set_action_status(
                    "Enter a peer node ID and address to open a channel.".to_string(),
                    true,
                );
            } else if !matches!(amount_parse, Ok(a) if a > 0) {
                self.ln_form.set_action_status(
                    "Enter a valid channel amount (whole sats > 0).".to_string(),
                    true,
                );
            } else if push_parse.is_err() {
                self.ln_form.set_action_status(
                    "Push amount is not a valid whole number of msat.".to_string(),
                    true,
                );
            } else {
                self.send_wallet_command(WalletCommand::OpenChannel {
                    node_id,
                    address,
                    amount_sats: amount_parse.unwrap(),
                    push_msat: push_parse.unwrap(),
                });
            }
        }
    }

    fn render_peers_section(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Peers");
            if ui.small_button("Refresh").clicked() {
                self.send_wallet_command(WalletCommand::FetchPeers);
            }
        });
        ui.add_space(4.0);

        if self.ln_view.peers.is_empty() {
            ui.label("No peers connected. Use Connect Peer above to add one.");
        } else {
            egui::Grid::new("ln_peers_grid")
                .striped(true)
                .num_columns(3)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Node ID").strong());
                    ui.label(egui::RichText::new("Address").strong());
                    ui.label(egui::RichText::new("Status").strong());
                    ui.end_row();

                    for peer in &self.ln_view.peers {
                        let short_id = if peer.node_id.len() > 16 {
                            format!(
                                "{}...{}",
                                &peer.node_id[..8],
                                &peer.node_id[peer.node_id.len() - 8..]
                            )
                        } else {
                            peer.node_id.clone()
                        };
                        ui.monospace(&short_id).on_hover_text(&peer.node_id);
                        ui.label(&peer.address);

                        let (label, color) = if peer.is_connected {
                            ("Connected", egui::Color32::from_rgb(80, 200, 120))
                        } else {
                            ("Disconnected", egui::Color32::from_rgb(200, 80, 80))
                        };
                        ui.colored_label(color, label);
                        ui.end_row();
                    }
                });
        }
    }

    fn render_ln_action_status(&self, ui: &mut egui::Ui) {
        if let Some((status, is_error)) = self.ln_form.fresh_action_status() {
            let color = if is_error {
                egui::Color32::from_rgb(255, 80, 80)
            } else {
                egui::Color32::from_rgb(80, 220, 80)
            };
            ui.colored_label(color, status);
        }
    }
}
