use eframe::egui;

use crate::app::EhashGui;

impl EhashGui {
    pub fn render_ln_overview(&mut self, ui: &mut egui::Ui) {
        let node_info = self.wallet_state.node_info.clone();

        match node_info {
            None => {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.spinner();
                    ui.add_space(8.0);
                    ui.label("Connecting to mint...");
                });
            }
            Some(info) => {
                // Node Identity
                ui.heading("Node Identity");
                ui.add_space(4.0);

                if let Some(ref node_id) = info.ldk_node_id {
                    ui.horizontal(|ui| {
                        ui.label("Node ID:");
                        let truncated = if node_id.len() > 20 {
                            format!("{}...{}", &node_id[..10], &node_id[node_id.len() - 10..])
                        } else {
                            node_id.clone()
                        };
                        ui.monospace(&truncated).on_hover_text(node_id);
                        if ui.small_button("Copy").clicked() {
                            ui.ctx().copy_text(node_id.clone());
                        }
                    });
                } else {
                    ui.label("Node ID: unavailable");
                }

                ui.add_space(16.0);

                // Balance Summary
                ui.heading("Balance Summary");
                ui.add_space(4.0);

                let total_capacity: u64 = info.ldk_channels.iter().map(|c| c.capacity_sats).sum();

                // When the LDK admin endpoint is unreachable (e.g. remote mint's
                // tunnel down), balances are UNKNOWN — show "unavailable" rather
                // than a definitive "0 sats" that reads as a drained node.
                let balance_cell = |ui: &mut egui::Ui, sats: u64| {
                    if info.ldk_reachable {
                        ui.label(egui::RichText::new(format!("{} sats", sats)).monospace());
                    } else {
                        ui.label(
                            egui::RichText::new("unavailable (LDK endpoint unreachable)")
                                .italics()
                                .weak(),
                        );
                    }
                };

                egui::Grid::new("ln_balance_grid")
                    .num_columns(2)
                    .spacing([24.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("On-chain balance:").strong());
                        balance_cell(ui, info.ldk_onchain_balance_sats);
                        ui.end_row();

                        ui.label(egui::RichText::new("Lightning balance:").strong());
                        balance_cell(ui, info.ldk_ln_balance_sats);
                        ui.end_row();

                        ui.label(egui::RichText::new("Total capacity:").strong());
                        balance_cell(ui, total_capacity);
                        ui.end_row();
                    });

                ui.add_space(16.0);

                // Channel Health
                ui.heading("Channel Health");
                ui.add_space(4.0);

                let total_channels = info.ldk_channels.len();
                let active_channels = info.ldk_channels.iter().filter(|c| c.is_usable).count();
                ui.label(format!(
                    "{} active / {} total channels",
                    active_channels, total_channels
                ));

                ui.add_space(8.0);

                // Liquidity ratio bar. These are LDK's *spendable* capacities
                // (outbound_capacity / inbound_capacity), which exclude channel
                // reserve, commitment-fee overhead and in-flight HTLCs — so they
                // are labelled "Sendable / Receivable" rather than "Local / Remote"
                // (which would imply full channel balance) and do NOT sum to
                // capacity. The leftover is reserve/overhead, shown as the muted
                // bar background rather than attributed to either side.
                //
                // Gated on ldk_reachable (not just total_capacity>0) so a PARTIAL
                // LDK failure — reachable=false but channels already populated —
                // does not present authoritative Sendable/Receivable figures while
                // the Balance Summary above shows those same values as
                // "unavailable". Matches balance_cell and liquidity.rs gating.
                if info.ldk_reachable && total_capacity > 0 {
                    let total_sendable: u64 =
                        info.ldk_channels.iter().map(|c| c.local_balance_sats).sum();
                    let total_receivable: u64 = info
                        .ldk_channels
                        .iter()
                        .map(|c| c.remote_balance_sats)
                        .sum();
                    let send_ratio = total_sendable as f32 / total_capacity as f32;
                    let recv_ratio = total_receivable as f32 / total_capacity as f32;

                    ui.label(format!(
                        "Sendable: {} sats ({:.0}%) / Receivable: {} sats ({:.0}%)",
                        total_sendable,
                        send_ratio * 100.0,
                        total_receivable,
                        recv_ratio * 100.0,
                    ));

                    let bar_width = ui.available_width().min(400.0);
                    let bar_height = 16.0;
                    let (rect, _response) = ui.allocate_exact_size(
                        egui::vec2(bar_width, bar_height),
                        egui::Sense::hover(),
                    );

                    let painter = ui.painter();

                    // Muted background = reserve / commitment overhead (belongs to
                    // neither spendable side).
                    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(60, 60, 60));

                    // Sendable portion (green), from the left.
                    let send_width = rect.width() * send_ratio;
                    let send_rect =
                        egui::Rect::from_min_size(rect.min, egui::vec2(send_width, bar_height));
                    painter.rect_filled(send_rect, 4.0, egui::Color32::from_rgb(80, 200, 120));

                    // Receivable portion (blue), from the right.
                    let recv_width = rect.width() * recv_ratio;
                    let recv_rect = egui::Rect::from_min_size(
                        egui::pos2(rect.max.x - recv_width, rect.min.y),
                        egui::vec2(recv_width, bar_height),
                    );
                    painter.rect_filled(recv_rect, 4.0, egui::Color32::from_rgb(60, 120, 200));
                }

                ui.add_space(16.0);

                // BOLT12 Offer
                if let Some(ref offer) = info.bolt12_offer {
                    ui.heading("BOLT12 Offer");
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let truncated = if offer.len() > 40 {
                            format!("{}...{}", &offer[..20], &offer[offer.len() - 16..])
                        } else {
                            offer.clone()
                        };
                        ui.monospace(&truncated).on_hover_text(offer);
                        if ui.small_button("Copy").clicked() {
                            ui.ctx().copy_text(offer.clone());
                        }
                    });
                }
            }
        }
    }
}
