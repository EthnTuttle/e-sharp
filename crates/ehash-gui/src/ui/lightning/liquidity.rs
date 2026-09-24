//! Liquidity management sub-tab for the Lightning view.

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use crate::app::LnManagementForm;
use crate::channels::{BoltzViewState, ChannelInfo, NodeInfo};
use crate::wallet::task::WalletCommand;

/// Known LSP nodes for quick-connect.
const KNOWN_LSPS: &[(&str, &str, &str)] = &[
    (
        "ACINQ",
        "03864ef025fde8fb587d989186ce6a4a186895ee44a926bfc370e2c366597a3f8f",
        "3.33.236.230:9735",
    ),
    (
        "Voltage",
        "03aefa43fbb4009b21a4129d05953974b7dbabbbfb511921410f83f0a9d220c120",
        "44.228.24.253:9735",
    ),
    (
        "Olympus",
        "031b301307574bbe9b9ac7b79cbe1700e31e544513eae0b5d7497483083f99e581",
        "45.86.229.190:9735",
    ),
];

/// Render the Liquidity management sub-tab.
pub fn render_liquidity(
    ui: &mut egui::Ui,
    node_info: Option<&NodeInfo>,
    ln_form: &mut LnManagementForm,
    wallet_cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
    boltz_state: &mut BoltzViewState,
) {
    // Whether the LDK admin endpoint answered this refresh. When false the
    // channel data / balances are UNKNOWN (tunnel down), not genuinely zero.
    let ldk_reachable = node_info.map(|i| i.ldk_reachable).unwrap_or(false);
    let (total_local, total_remote, total_capacity) = compute_totals(node_info);

    // Wrap the whole tab in a vertical scroll area — this view is taller than the
    // window on small screens, and the bare CentralPanel does not scroll, so the
    // lower sections (LSP, Boltz, On-Chain Send) would otherwise be clipped and
    // unreachable. Mirrors the Channels tab (channels.rs).
    egui::ScrollArea::vertical().show(ui, |ui| {
        if node_info.is_none() {
            ui.label("Node info unavailable.");
            ui.add_space(12.0);
        } else if !ldk_reachable {
            // Distinguish "LDK unreachable" from "genuinely empty" so the capacity
            // bar does not read as a definitive drained (0-sats) node.
            ui.colored_label(
                egui::Color32::from_rgb(255, 180, 100),
                "Lightning unavailable (mint LDK endpoint unreachable) — capacity unknown.",
            );
            ui.add_space(12.0);
        } else {
            // Capacity overview bar
            render_capacity_bar(ui, total_local, total_remote, total_capacity);
            ui.add_space(12.0);

            // Per-channel liquidity list
            let channels = node_info.map(|i| i.ldk_channels.as_slice()).unwrap_or(&[]);
            if !channels.is_empty() {
                render_channel_liquidity(ui, channels);
                ui.add_space(8.0);

                // Health warnings panel
                render_health_warnings(ui, channels);
                ui.add_space(12.0);
            } else {
                ui.label("No channels open.");
                ui.add_space(12.0);
            }
        }

        // LSP / Boltz / On-Chain sections always render so the operator can still
        // act (e.g. connect to an LSP) even while channel data is unavailable.
        render_lsp_section(ui, ln_form, wallet_cmd_tx);
        ui.add_space(12.0);

        // Boltz Swaps section
        render_boltz_swaps(ui, boltz_state, wallet_cmd_tx);
        ui.add_space(12.0);

        // On-chain send form
        render_onchain_send(ui, ln_form, wallet_cmd_tx);

        // Action status feedback (e.g. LSP connect/open result). Rendered here so
        // channel actions triggered from this tab are acknowledged on this tab.
        if let Some((status, is_error)) = ln_form.fresh_action_status() {
            ui.add_space(8.0);
            let color = if is_error {
                egui::Color32::from_rgb(255, 80, 80)
            } else {
                egui::Color32::from_rgb(80, 220, 80)
            };
            ui.colored_label(color, status);
        }
    });
}

fn compute_totals(node_info: Option<&NodeInfo>) -> (u64, u64, u64) {
    if let Some(info) = node_info {
        if !info.ldk_channels.is_empty() {
            let total_local: u64 = info.ldk_channels.iter().map(|c| c.local_balance_sats).sum();
            let total_remote: u64 = info
                .ldk_channels
                .iter()
                .map(|c| c.remote_balance_sats)
                .sum();
            let total_capacity: u64 = info.ldk_channels.iter().map(|c| c.capacity_sats).sum();
            return (total_local, total_remote, total_capacity);
        }
    }

    (0, 0, 0)
}

fn render_capacity_bar(
    ui: &mut egui::Ui,
    total_local: u64,
    total_remote: u64,
    total_capacity: u64,
) {
    egui::Frame::new()
        .fill(egui::Color32::from_rgb(25, 30, 40))
        .inner_margin(10.0)
        .corner_radius(4.0)
        .show(ui, |ui| {
            ui.label(egui::RichText::new("Channel Capacity Overview").strong());
            ui.add_space(6.0);

            // Bar visualization
            let available_width = ui.available_width().min(500.0);
            let bar_height = 20.0;
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(available_width, bar_height),
                egui::Sense::hover(),
            );

            if total_capacity > 0 {
                // Draw a muted background first: the leftover (capacity - local -
                // remote) is channel reserve / commitment overhead / in-flight HTLCs,
                // which belongs to NEITHER spendable side. Scaling the blue segment
                // from total_remote (not `capacity - local`) keeps the bar honest
                // with the numeric labels below it.
                ui.painter()
                    .rect_filled(rect, 2.0, egui::Color32::from_rgb(60, 60, 60));

                let local_frac = total_local as f32 / total_capacity as f32;
                let local_width = available_width * local_frac;
                let remote_frac = total_remote as f32 / total_capacity as f32;
                let remote_width = available_width * remote_frac;

                // Local (outbound) segment - green
                let local_rect =
                    egui::Rect::from_min_size(rect.min, egui::vec2(local_width, bar_height));
                ui.painter()
                    .rect_filled(local_rect, 2.0, egui::Color32::from_rgb(80, 200, 80));

                // Remote (inbound) segment - blue, drawn from the right edge
                let remote_rect = egui::Rect::from_min_size(
                    egui::pos2(rect.max.x - remote_width, rect.min.y),
                    egui::vec2(remote_width, bar_height),
                );
                ui.painter()
                    .rect_filled(remote_rect, 2.0, egui::Color32::from_rgb(80, 140, 220));
            } else {
                // Empty bar
                ui.painter()
                    .rect_filled(rect, 2.0, egui::Color32::from_rgb(60, 60, 60));
            }

            ui.add_space(6.0);

            // Text summary
            let ratio = if total_capacity > 0 {
                (total_local as f64 / total_capacity as f64 * 100.0) as u64
            } else {
                0
            };

            ui.horizontal(|ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(80, 200, 80),
                    format!("Outbound: {} sats", format_sats(total_local)),
                );
                ui.label("|");
                ui.colored_label(
                    egui::Color32::from_rgb(80, 140, 220),
                    format!("Inbound: {} sats", format_sats(total_remote)),
                );
                ui.label("|");
                ui.label(format!("Ratio: {}% outbound", ratio));
            });
        });
}

fn render_channel_liquidity(ui: &mut egui::Ui, channels: &[ChannelInfo]) {
    egui::CollapsingHeader::new("Per-Channel Liquidity")
        .default_open(true)
        .show(ui, |ui| {
            // Sort by imbalance (most imbalanced first)
            let mut sorted_channels: Vec<&ChannelInfo> = channels.iter().collect();
            sorted_channels.sort_by(|a, b| {
                let imbalance_a = channel_imbalance(a);
                let imbalance_b = channel_imbalance(b);
                imbalance_b
                    .partial_cmp(&imbalance_a)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            for ch in sorted_channels {
                ui.horizontal(|ui| {
                    // Peer (truncated)
                    let short_peer = if ch.peer_node_id.len() > 12 {
                        format!("{}...", &ch.peer_node_id[..12])
                    } else {
                        ch.peer_node_id.clone()
                    };
                    ui.label(egui::RichText::new(&short_peer).monospace().small())
                        .on_hover_text(&ch.peer_node_id);

                    ui.label(format!("{} sats", format_sats(ch.capacity_sats)));

                    // Mini liquidity bar
                    let bar_width = 100.0;
                    let bar_height = 12.0;
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(bar_width, bar_height),
                        egui::Sense::hover(),
                    );

                    if ch.capacity_sats > 0 {
                        let local_frac = ch.local_balance_sats as f32 / ch.capacity_sats as f32;
                        let local_width = bar_width * local_frac;

                        // Local (green)
                        let local_rect = egui::Rect::from_min_size(
                            rect.min,
                            egui::vec2(local_width, bar_height),
                        );
                        ui.painter().rect_filled(
                            local_rect,
                            1.0,
                            egui::Color32::from_rgb(80, 200, 80),
                        );

                        // Remote (blue)
                        let remote_rect = egui::Rect::from_min_size(
                            egui::pos2(rect.min.x + local_width, rect.min.y),
                            egui::vec2(bar_width - local_width, bar_height),
                        );
                        ui.painter().rect_filled(
                            remote_rect,
                            1.0,
                            egui::Color32::from_rgb(80, 140, 220),
                        );
                    } else {
                        ui.painter()
                            .rect_filled(rect, 1.0, egui::Color32::from_rgb(60, 60, 60));
                    }

                    // Warnings
                    if ch.capacity_sats > 0 {
                        let local_pct =
                            (ch.local_balance_sats as f64 / ch.capacity_sats as f64) * 100.0;
                        let remote_pct =
                            (ch.remote_balance_sats as f64 / ch.capacity_sats as f64) * 100.0;

                        if local_pct < 10.0 {
                            ui.colored_label(egui::Color32::from_rgb(255, 220, 50), "Low outbound");
                        } else if remote_pct < 10.0 {
                            ui.colored_label(egui::Color32::from_rgb(255, 220, 50), "Low inbound");
                        }
                    }
                });
            }
        });
}

fn render_health_warnings(ui: &mut egui::Ui, channels: &[ChannelInfo]) {
    let low_local = channels
        .iter()
        .filter(|ch| {
            ch.capacity_sats > 0 && (ch.local_balance_sats as f64 / ch.capacity_sats as f64) < 0.10
        })
        .count();

    let low_remote = channels
        .iter()
        .filter(|ch| {
            ch.capacity_sats > 0 && (ch.remote_balance_sats as f64 / ch.capacity_sats as f64) < 0.10
        })
        .count();

    if low_local > 0 || low_remote > 0 {
        egui::Frame::new()
            .fill(egui::Color32::from_rgb(50, 40, 20))
            .inner_margin(8.0)
            .corner_radius(4.0)
            .show(ui, |ui| {
                ui.label(egui::RichText::new("Health Warnings").strong());
                if low_local > 0 {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 220, 50),
                        format!(
                            "{} channel{} below 10% local balance (low outbound)",
                            low_local,
                            if low_local == 1 { "" } else { "s" }
                        ),
                    );
                }
                if low_remote > 0 {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 220, 50),
                        format!(
                            "{} channel{} below 10% remote balance (low inbound)",
                            low_remote,
                            if low_remote == 1 { "" } else { "s" }
                        ),
                    );
                }
            });
    }
}

fn render_lsp_section(
    ui: &mut egui::Ui,
    ln_form: &mut LnManagementForm,
    wallet_cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    egui::CollapsingHeader::new("LSP Quick-Connect")
        .default_open(true)
        .show(ui, |ui| {
            ui.label("Pre-configured LSP nodes for easy channel opening:");
            ui.add_space(4.0);

            // Channel size for the quick-open. Reuses the shared open-channel amount
            // field so the value is consistent with the Channels tab.
            ui.horizontal(|ui| {
                ui.label("Channel size (sats):");
                ui.add(
                    egui::TextEdit::singleline(&mut ln_form.open_amount_sats).desired_width(120.0),
                );
            });
            ui.add_space(4.0);

            for (name, node_id, address) in KNOWN_LSPS {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(*name).strong());
                    let short_id = if node_id.len() > 12 {
                        format!("{}...", &node_id[..12])
                    } else {
                        node_id.to_string()
                    };
                    ui.label(egui::RichText::new(&short_id).monospace().small())
                        .on_hover_text(*node_id);

                    if ui.small_button("Connect + Open").clicked() {
                        let amount_sats: u64 = ln_form.open_amount_sats.trim().parse().unwrap_or(0);
                        if amount_sats > 0 {
                            // Connect to the peer, then open the channel. Both commands
                            // already have handlers in the wallet task.
                            let _ = wallet_cmd_tx.send(WalletCommand::ConnectPeer {
                                node_id: node_id.to_string(),
                                address: address.to_string(),
                            });
                            let _ = wallet_cmd_tx.send(WalletCommand::OpenChannel {
                                node_id: node_id.to_string(),
                                address: address.to_string(),
                                amount_sats,
                                push_msat: None,
                            });
                            ln_form.set_action_status(
                                format!(
                                    "Connecting to {name} and opening a {} sat channel…",
                                    format_sats(amount_sats)
                                ),
                                false,
                            );
                        } else {
                            ln_form.set_action_status(
                                "Enter a valid channel size (whole sats) before connecting."
                                    .to_string(),
                                true,
                            );
                        }
                    }
                });
            }
        });
}

fn render_onchain_send(
    ui: &mut egui::Ui,
    ln_form: &mut LnManagementForm,
    wallet_cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    egui::CollapsingHeader::new("On-Chain Send")
        .default_open(false)
        .show(ui, |ui| {
            // Dedicated fields — never shared with the channel-open/connect forms,
            // so a leftover channel-size amount cannot be sent on-chain by mistake.
            egui::Grid::new("onchain_send_grid")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label("Address:");
                    ui.text_edit_singleline(&mut ln_form.onchain_send_address);
                    ui.end_row();

                    ui.label("Amount (sats):");
                    ui.text_edit_singleline(&mut ln_form.onchain_send_amount_sats);
                    ui.end_row();
                });

            ui.add_space(4.0);

            // Two-step: first click validates and stages a confirmation, second
            // click (in the confirm panel) actually dispatches the irreversible send.
            if ln_form.pending_onchain_send.is_none() {
                if ui.button("Send").clicked() {
                    let address = ln_form.onchain_send_address.trim().to_string();
                    // Match on the parse result so a genuine 0 and a non-integer
                    // (e.g. "0.5", "1,000", "1btc") both surface a clear error
                    // instead of the button silently doing nothing.
                    match ln_form.onchain_send_amount_sats.trim().parse::<u64>() {
                        Ok(amount_sats) if amount_sats > 0 && !address.is_empty() => {
                            ln_form.pending_onchain_send = Some(crate::app::PendingOnchainSend {
                                address,
                                amount_sats,
                            });
                        }
                        _ => {
                            ln_form.set_action_status(
                                "Enter a valid on-chain address and a whole-number amount in sats."
                                    .to_string(),
                                true,
                            );
                        }
                    }
                }
            } else {
                let pending = ln_form.pending_onchain_send.clone().unwrap();
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(50, 30, 20))
                    .inner_margin(8.0)
                    .corner_radius(4.0)
                    .show(ui, |ui| {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 180, 100),
                            format!(
                                "Send {} sats on-chain to {}? This is irreversible.",
                                format_sats(pending.amount_sats),
                                pending.address,
                            ),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                ln_form.pending_onchain_send = None;
                            }
                            ui.add_space(12.0);
                            if ui
                                .button(
                                    egui::RichText::new("Confirm Send")
                                        .color(egui::Color32::from_rgb(255, 80, 80)),
                                )
                                .clicked()
                            {
                                let _ = wallet_cmd_tx.send(WalletCommand::SendOnchain {
                                    address: pending.address.clone(),
                                    amount_sats: pending.amount_sats,
                                });
                                ln_form.pending_onchain_send = None;
                                ln_form.onchain_send_address.clear();
                                ln_form.onchain_send_amount_sats.clear();
                            }
                        });
                    });
            }
        });
}

fn render_boltz_swaps(
    ui: &mut egui::Ui,
    boltz_state: &mut BoltzViewState,
    wallet_cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    egui::CollapsingHeader::new("Boltz Swaps")
        .default_open(true)
        .show(ui, |ui| {
            // Fee/limits display
            if let Some(info) = &boltz_state.info {
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "Network: {} | Chain: {} | Limits: {}-{} sats",
                        info.network, info.claim_chain, info.min_sats, info.max_sats
                    ));
                });
                ui.add_space(4.0);
            } else {
                if ui.button("Load Boltz Info").clicked() {
                    let _ = wallet_cmd_tx.send(WalletCommand::BoltzGetInfo);
                }
                ui.add_space(4.0);
            }

            // Action buttons
            ui.horizontal(|ui| {
                if ui.button("Drain to Chain (Restore Inbound)").clicked() {
                    boltz_state.show_reverse_form = !boltz_state.show_reverse_form;
                    boltz_state.show_submarine_form = false;
                }
                if ui.button("Fund from Chain (Restore Outbound)").clicked() {
                    boltz_state.show_submarine_form = !boltz_state.show_submarine_form;
                    boltz_state.show_reverse_form = false;
                }
            });

            // Reverse swap form
            if boltz_state.show_reverse_form {
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(30, 35, 45))
                    .inner_margin(8.0)
                    .corner_radius(4.0)
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("Reverse Swap (LN -> Chain)").strong());
                        ui.label("Pays a Boltz invoice to receive on-chain funds. Restores inbound capacity.");
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label("Amount (sats):");
                            ui.text_edit_singleline(&mut boltz_state.reverse_amount);
                        });
                        // Gate on `loading` so a rapid double-click cannot submit
                        // two swaps (doubled fees + double liquidity drain) before
                        // the first create round-trips.
                        let btn = ui.add_enabled(
                            !boltz_state.loading,
                            egui::Button::new("Create Reverse Swap"),
                        );
                        if boltz_state.loading {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Creating swap…");
                            });
                        }
                        if btn.clicked() {
                            match boltz_state.reverse_amount.trim().parse::<u64>() {
                                Ok(amount) if amount > 0 && in_boltz_limits(boltz_state, amount) => {
                                    let _ = wallet_cmd_tx.send(WalletCommand::BoltzCreateReverse {
                                        amount_sats: amount,
                                    });
                                    boltz_state.loading = true;
                                    boltz_state.error = None;
                                }
                                _ => {
                                    boltz_state.error = Some(boltz_amount_error(boltz_state));
                                }
                            }
                        }
                    });
            }

            // Submarine swap form
            if boltz_state.show_submarine_form {
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(30, 35, 45))
                    .inner_margin(8.0)
                    .corner_radius(4.0)
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("Submarine Swap (Chain -> LN)").strong());
                        ui.label("Sends on-chain funds to Boltz who pays your invoice. Restores outbound capacity.");
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label("Invoice:");
                            ui.text_edit_singleline(&mut boltz_state.submarine_invoice);
                        });
                        let btn = ui.add_enabled(
                            !boltz_state.loading,
                            egui::Button::new("Create Submarine Swap"),
                        );
                        if boltz_state.loading {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Creating swap…");
                            });
                        }
                        if btn.clicked() {
                            let invoice = boltz_state.submarine_invoice.trim().to_string();
                            if !invoice.is_empty() {
                                let _ = wallet_cmd_tx.send(WalletCommand::BoltzCreateSubmarine { invoice });
                                boltz_state.loading = true;
                                boltz_state.error = None;
                            } else {
                                boltz_state.error = Some("Enter a Lightning invoice to swap.".to_string());
                            }
                        }
                    });
            }

            // Error display
            if let Some(err) = &boltz_state.error {
                ui.add_space(4.0);
                ui.colored_label(egui::Color32::from_rgb(255, 100, 100), err);
            }

            // Active swaps list
            if !boltz_state.active_swaps.is_empty() {
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Active Swaps").strong());
                for swap in &boltz_state.active_swaps {
                    ui.horizontal(|ui| {
                        let type_label = if swap.swap_type == "reverse" { "REV" } else { "SUB" };
                        ui.label(egui::RichText::new(type_label).monospace().small());
                        ui.label(format!("{} sats", format_sats(swap.amount_sats)));
                        ui.label(egui::RichText::new(&swap.status).small());
                        ui.label(
                            egui::RichText::new(&swap.id[..8.min(swap.id.len())])
                                .monospace()
                                .small(),
                        ).on_hover_text(&swap.id);
                    });
                }
            }

            // History (collapsed)
            if !boltz_state.history.is_empty() {
                ui.add_space(4.0);
                egui::CollapsingHeader::new(format!("History ({})", boltz_state.history.len()))
                    .default_open(false)
                    .show(ui, |ui| {
                        for swap in &boltz_state.history {
                            ui.horizontal(|ui| {
                                let type_label = if swap.swap_type == "reverse" { "REV" } else { "SUB" };
                                ui.label(egui::RichText::new(type_label).monospace().small());
                                ui.label(format!("{} sats", format_sats(swap.amount_sats)));
                                ui.label(egui::RichText::new(&swap.status).small());
                            });
                        }
                    });
            }

            // Refresh button
            ui.add_space(4.0);
            if ui.small_button("Refresh Swaps").clicked() {
                let _ = wallet_cmd_tx.send(WalletCommand::BoltzListSwaps);
            }
        });
}

/// Whether `amount` is within the Boltz min/max limits (if known). When the
/// limits have not been loaded yet, we cannot pre-validate, so allow it through
/// and let the server enforce.
fn in_boltz_limits(boltz_state: &BoltzViewState, amount: u64) -> bool {
    match &boltz_state.info {
        Some(info) if info.min_sats > 0 || info.max_sats > 0 => {
            amount >= info.min_sats && (info.max_sats == 0 || amount <= info.max_sats)
        }
        _ => true,
    }
}

/// Build a helpful amount-validation error, including the limit range if known.
fn boltz_amount_error(boltz_state: &BoltzViewState) -> String {
    match &boltz_state.info {
        Some(info) if info.min_sats > 0 || info.max_sats > 0 => format!(
            "Enter a valid amount between {} and {} sats.",
            format_sats(info.min_sats),
            format_sats(info.max_sats),
        ),
        _ => "Enter a valid whole-number amount in sats.".to_string(),
    }
}

/// Calculate how imbalanced a channel is (0.0 = perfectly balanced, 1.0 = completely one-sided).
fn channel_imbalance(ch: &ChannelInfo) -> f64 {
    if ch.capacity_sats == 0 {
        return 0.0;
    }
    let local_frac = ch.local_balance_sats as f64 / ch.capacity_sats as f64;
    // Distance from 0.5 (perfect balance), normalized to 0..1
    (local_frac - 0.5).abs() * 2.0
}

/// Format a number of sats with comma grouping.
fn format_sats(sats: u64) -> String {
    let s = sats.to_string();
    let mut result = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            result.push(',');
        }
        result.push(ch);
    }
    result.chars().rev().collect()
}
