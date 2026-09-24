//! Payments sub-tab for the Lightning view.

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use crate::channels::{PaymentEntry, PaymentFilter, PaymentsState, PaymentsSummary};
use crate::wallet::task::WalletCommand;

/// Render the Payments sub-tab.
pub fn render_payments(
    ui: &mut egui::Ui,
    state: &mut PaymentsState,
    wallet_cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    // Auto-fetch ONCE on first open (before any fetch has completed). Gating on
    // `loaded` — not on `entries.is_empty()` — is essential: an empty result is a
    // valid loaded state, so keying off emptiness would re-dispatch every frame
    // and busy-loop (hammering the HTTP endpoint) whenever there are no payments.
    if !state.loaded && !state.loading {
        state.loading = true;
        let _ = wallet_cmd_tx.send(WalletCommand::FetchPayments {
            filter: state.filter,
            page: state.page,
        });
        let _ = wallet_cmd_tx.send(WalletCommand::FetchPaymentsSummary);
    }

    // Loading spinner
    if state.loading {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Loading payments...");
        });
        return;
    }

    // Summary card
    if let Some(ref summary) = state.summary {
        render_summary_card(ui, summary);
        ui.add_space(8.0);
    }

    // Filter row
    render_filter_row(ui, state, wallet_cmd_tx);
    ui.add_space(8.0);

    // Payments table
    if let Some(err) = &state.error {
        // A failed fetch must read as "unavailable", never as an empty history.
        ui.colored_label(egui::Color32::from_rgb(255, 100, 100), err);
    } else if state.entries.is_empty() {
        ui.label("No payments found.");
    } else {
        render_payments_table(ui, &state.entries);
    }

    ui.add_space(8.0);

    // Pagination
    render_pagination(ui, state, wallet_cmd_tx);
}

fn render_summary_card(ui: &mut egui::Ui, summary: &PaymentsSummary) {
    // The LDK backend supplies all-time totals only (no 24h split), so show those.
    let in_sats = summary.total_inbound_msat / 1000;
    let out_sats = summary.total_outbound_msat / 1000;

    egui::Frame::new()
        .fill(egui::Color32::from_rgb(30, 50, 40))
        .inner_margin(8.0)
        .corner_radius(4.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(80, 220, 120),
                    format!("Total In: {} sats", format_sats(in_sats)),
                );
                ui.label("|");
                ui.colored_label(
                    egui::Color32::from_rgb(255, 180, 80),
                    format!("Total Out: {} sats", format_sats(out_sats)),
                );
                ui.label("|");
                ui.label(format!("Total: {} payments", summary.total_count));
            });
        });
}

fn render_filter_row(
    ui: &mut egui::Ui,
    state: &mut PaymentsState,
    wallet_cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Filter:");
        if ui
            .selectable_value(&mut state.filter, PaymentFilter::All, "All")
            .clicked()
        {
            changed = true;
        }
        if ui
            .selectable_value(&mut state.filter, PaymentFilter::Inbound, "Incoming")
            .clicked()
        {
            changed = true;
        }
        if ui
            .selectable_value(&mut state.filter, PaymentFilter::Outbound, "Outgoing")
            .clicked()
        {
            changed = true;
        }
        if ui
            .selectable_value(&mut state.filter, PaymentFilter::Failed, "Failed")
            .clicked()
        {
            changed = true;
        }

        // Manual refresh — the tab auto-fetches only once (on first open), so this
        // is how the operator picks up new payments or recovers after a first load
        // that happened while the remote tunnel was down.
        if ui.button("\u{21bb} Refresh").clicked() {
            let _ = wallet_cmd_tx.send(WalletCommand::FetchPayments {
                filter: state.filter,
                page: state.page,
            });
            let _ = wallet_cmd_tx.send(WalletCommand::FetchPaymentsSummary);
        }
    });

    if changed {
        state.page = 0;
        let _ = wallet_cmd_tx.send(WalletCommand::FetchPayments {
            filter: state.filter,
            page: 0,
        });
    }
}

fn render_payments_table(ui: &mut egui::Ui, entries: &[PaymentEntry]) {
    egui::Grid::new("payments_table_grid")
        .striped(true)
        .num_columns(6)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            // Header
            ui.label(egui::RichText::new("Dir").strong().small());
            ui.label(egui::RichText::new("Amount (sats)").strong().small());
            ui.label(egui::RichText::new("Status").strong().small());
            ui.label(egui::RichText::new("Kind").strong().small());
            ui.label(egui::RichText::new("Time").strong().small());
            ui.label(egui::RichText::new("Hash").strong().small());
            ui.end_row();

            for entry in entries {
                // Direction arrow
                let dir_label = match entry.direction.as_str() {
                    "inbound" | "incoming" | "receive" => "\u{2193}", // down arrow
                    "outbound" | "outgoing" | "send" => "\u{2191}",   // up arrow
                    _ => "?",
                };
                let dir_color = match entry.direction.as_str() {
                    "inbound" | "incoming" | "receive" => egui::Color32::from_rgb(80, 220, 120),
                    "outbound" | "outgoing" | "send" => egui::Color32::from_rgb(255, 180, 80),
                    _ => egui::Color32::GRAY,
                };
                ui.colored_label(dir_color, dir_label);

                // Amount
                let amount_sats = entry.amount_msat.map(|m| m / 1000);
                let amount_str = match amount_sats {
                    Some(sats) => format_sats(sats),
                    None => "-".to_string(),
                };
                ui.label(egui::RichText::new(&amount_str).monospace());

                // Status (colored)
                let (status_color, status_text) = match entry.status.to_lowercase().as_str() {
                    "succeeded" | "complete" | "success" => {
                        (egui::Color32::from_rgb(80, 220, 120), "succeeded")
                    }
                    "pending" | "inflight" => (egui::Color32::from_rgb(255, 220, 50), "pending"),
                    "failed" | "error" => (egui::Color32::from_rgb(255, 80, 80), "failed"),
                    _ => (egui::Color32::GRAY, entry.status.as_str()),
                };
                ui.colored_label(status_color, status_text);

                // Kind
                ui.label(&entry.kind);

                // Time (relative)
                let time_str = match entry.timestamp {
                    Some(ts) => format_relative_time(ts),
                    None => "-".to_string(),
                };
                ui.label(&time_str);

                // Hash (truncated + copy)
                let hash_str = entry.payment_hash.as_deref().unwrap_or("-");
                let hash_display = if hash_str.len() > 12 {
                    format!("{}...", &hash_str[..12])
                } else {
                    hash_str.to_string()
                };
                let resp = ui.label(egui::RichText::new(&hash_display).monospace().small());
                if resp.clicked() {
                    if let Some(ref h) = entry.payment_hash {
                        ui.ctx().copy_text(h.clone());
                    }
                }
                resp.on_hover_text("Click to copy full hash");

                ui.end_row();
            }
        });
}

fn render_pagination(
    ui: &mut egui::Ui,
    state: &mut PaymentsState,
    wallet_cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    let total_pages = if state.total_count == 0 {
        1
    } else {
        (state.total_count + 24) / 25
    };

    ui.horizontal(|ui| {
        let can_prev = state.page > 0;
        if ui
            .add_enabled(can_prev, egui::Button::new("< Prev"))
            .clicked()
        {
            state.page = state.page.saturating_sub(1);
            let _ = wallet_cmd_tx.send(WalletCommand::FetchPayments {
                filter: state.filter.clone(),
                page: state.page,
            });
        }

        ui.label(format!("Page {} / {}", state.page + 1, total_pages));

        let can_next = (state.page as usize + 1) < total_pages;
        if ui
            .add_enabled(can_next, egui::Button::new("Next >"))
            .clicked()
        {
            state.page += 1;
            let _ = wallet_cmd_tx.send(WalletCommand::FetchPayments {
                filter: state.filter.clone(),
                page: state.page,
            });
        }
    });
}

/// Format a number of sats with visual grouping.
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

/// Format a unix timestamp as a relative time string.
fn format_relative_time(timestamp: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    if now <= timestamp {
        return "just now".to_string();
    }

    let diff = now - timestamp;
    if diff < 60 {
        format!("{}s ago", diff)
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
    }
}
