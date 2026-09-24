//! LNURL management sub-tab for the Lightning view.

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use crate::channels::{LnurlInvoiceEntry, LnurlStatus, LnurlViewState};
use crate::wallet::task::WalletCommand;

/// Render the LNURL sub-tab.
pub fn render_lnurl(
    ui: &mut egui::Ui,
    state: &mut LnurlViewState,
    bolt12_offer: Option<&str>,
    wallet_cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    // Auto-fetch ONCE on first open. Gate on `loaded` (not on status.is_none())
    // so an empty/None result does not re-dispatch every frame and busy-loop.
    if !state.loaded && !state.loading {
        state.loading = true;
        let _ = wallet_cmd_tx.send(WalletCommand::FetchLnurlStatus);
        let _ = wallet_cmd_tx.send(WalletCommand::FetchLnurlInvoices);
    }

    // Loading spinner
    if state.loading {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Loading LNURL status...");
        });
    }

    // Status card / error / empty state
    match &state.status {
        Some(status) => {
            render_status_card(ui, status);
            ui.add_space(8.0);
        }
        None => {
            if !state.loading {
                if let Some(err) = &state.error {
                    ui.colored_label(egui::Color32::from_rgb(255, 100, 100), err);
                } else {
                    ui.label("LNURL not configured.");
                }
                ui.add_space(8.0);
            }
        }
    }

    // BOLT12 Offer section
    render_bolt12_section(ui, bolt12_offer);
    ui.add_space(8.0);

    // Invoice activity table
    if !state.invoices.is_empty() {
        render_invoice_table(ui, &state.invoices);
        ui.add_space(8.0);
    }

    // Refresh button
    if ui.button("Refresh").clicked() {
        state.loading = true;
        let _ = wallet_cmd_tx.send(WalletCommand::FetchLnurlStatus);
        let _ = wallet_cmd_tx.send(WalletCommand::FetchLnurlInvoices);
    }
}

fn render_status_card(ui: &mut egui::Ui, status: &LnurlStatus) {
    egui::Frame::new()
        .fill(egui::Color32::from_rgb(25, 35, 50))
        .inner_margin(12.0)
        .corner_radius(4.0)
        .show(ui, |ui| {
            // Lightning address with health dot
            ui.horizontal(|ui| {
                // Health dot
                let dot_color = if status.enabled {
                    egui::Color32::from_rgb(80, 220, 120)
                } else {
                    egui::Color32::from_rgb(255, 80, 80)
                };
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 5.0, dot_color);

                ui.label(
                    egui::RichText::new(format!("\u{26a1} {}", status.lightning_address))
                        .size(18.0)
                        .strong(),
                );
            });

            ui.add_space(6.0);

            // Stats row
            ui.horizontal(|ui| {
                ui.label(format!(
                    "Invoices: {} issued, {} paid",
                    status.invoices_issued, status.invoices_paid
                ));
            });

            // Config row
            let min_sats = status.min_sendable_msat / 1000;
            let max_sats = status.max_sendable_msat / 1000;
            ui.horizontal(|ui| {
                ui.label(format!("Min: {} sats | Max: {} sats", min_sats, max_sats));
            });

            // Domain
            if !status.domain.is_empty() {
                ui.label(
                    egui::RichText::new(format!("Domain: {}", status.domain))
                        .small()
                        .weak(),
                );
            }
        });
}

fn render_bolt12_section(ui: &mut egui::Ui, bolt12_offer: Option<&str>) {
    egui::CollapsingHeader::new("BOLT12 Offer")
        .default_open(true)
        .show(ui, |ui| match bolt12_offer {
            Some(offer) => {
                let display = if offer.len() > 60 {
                    format!("{}...", &offer[..60])
                } else {
                    offer.to_string()
                };
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&display).monospace().small());
                    if ui.small_button("Copy").clicked() {
                        ui.ctx().copy_text(offer.to_string());
                    }
                });
            }
            None => {
                ui.label(
                    egui::RichText::new("No BOLT12 offer available")
                        .weak()
                        .italics(),
                );
            }
        });
}

fn render_invoice_table(ui: &mut egui::Ui, invoices: &[LnurlInvoiceEntry]) {
    egui::CollapsingHeader::new("Invoice Activity")
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new("lnurl_invoices_grid")
                .striped(true)
                .num_columns(4)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    // Header
                    ui.label(egui::RichText::new("Amount (sats)").strong().small());
                    ui.label(egui::RichText::new("Time").strong().small());
                    ui.label(egui::RichText::new("Settled").strong().small());
                    ui.label(egui::RichText::new("Comment").strong().small());
                    ui.end_row();

                    for invoice in invoices {
                        // Amount
                        let sats = invoice.amount_msat / 1000;
                        ui.label(egui::RichText::new(format!("{}", sats)).monospace());

                        // Time (relative)
                        let time_str = format_relative_time(invoice.created_at);
                        ui.label(&time_str);

                        // Settled indicator
                        let (settled_icon, settled_color) = if invoice.settled {
                            ("\u{2713}", egui::Color32::from_rgb(80, 220, 120))
                        } else {
                            ("\u{2717}", egui::Color32::from_rgb(255, 80, 80))
                        };
                        ui.colored_label(settled_color, settled_icon);

                        // Comment
                        let comment = invoice.comment.as_deref().unwrap_or("-");
                        // Truncate on a char boundary, not a byte offset — the
                        // comment is arbitrary third-party payer text, so a
                        // multi-byte char straddling byte 30 would panic (and crash
                        // the whole egui render loop) with a byte slice.
                        let display_comment = if comment.chars().count() > 30 {
                            format!("{}...", comment.chars().take(30).collect::<String>())
                        } else {
                            comment.to_string()
                        };
                        ui.label(&display_comment).on_hover_text(comment);

                        ui.end_row();
                    }
                });
        });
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
