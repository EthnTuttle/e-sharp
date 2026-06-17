//! Cashout view — melt form for converting ehash to sats via BOLT11 invoice.

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use crate::wallet_task::{KeysetLifecycle, WalletCommand, WalletState};

/// Persistent form state for the melt/cashout view.
#[derive(Debug, Clone, Default)]
pub struct MeltForm {
    /// Selected keyset ID (empty string means nothing selected).
    pub selected_keyset: String,
    /// Amount input as a string (parsed to u64 on submit).
    pub amount: String,
    /// BOLT11 invoice text.
    pub invoice: String,
}

/// Render the cashout (melt) view.
pub fn render(
    ui: &mut egui::Ui,
    wallet_state: &WalletState,
    form: &mut MeltForm,
    cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    ui.heading("Cashout");
    ui.add_space(8.0);

    if wallet_state.loading {
        ui.spinner();
        ui.label("Loading wallet state...");
        return;
    }

    ui.label(format!("Total balance: {} ehash", wallet_state.total_balance));
    ui.add_space(12.0);
    ui.separator();
    ui.add_space(12.0);

    // Filter to only keysets in Melting state
    let meltable_keysets: Vec<_> = wallet_state
        .keysets
        .iter()
        .filter(|kb| kb.lifecycle == KeysetLifecycle::Melting)
        .collect();

    if meltable_keysets.is_empty() {
        ui.colored_label(
            egui::Color32::from_rgb(180, 180, 100),
            "No keysets are currently in the Melting phase.",
        );
        ui.add_space(4.0);
        ui.label("Keysets enter the Melting phase after the calculating period ends. Check back later.");
        return;
    }

    // --- Keyset selector ---
    ui.label("Select keyset:");
    egui::ComboBox::from_id_salt("melt_keyset_selector")
        .selected_text(if form.selected_keyset.is_empty() {
            "-- select keyset --".to_string()
        } else {
            let short_id = truncate_keyset_id(&form.selected_keyset);
            let balance = meltable_keysets
                .iter()
                .find(|kb| kb.keyset_id == form.selected_keyset)
                .map(|kb| kb.balance)
                .unwrap_or(0);
            format!("{} ({} ehash)", short_id, balance)
        })
        .width(360.0)
        .show_ui(ui, |ui| {
            for kb in &meltable_keysets {
                let short_id = truncate_keyset_id(&kb.keyset_id);
                let label = format!("{} - {} ehash", short_id, kb.balance);
                ui.selectable_value(&mut form.selected_keyset, kb.keyset_id.clone(), label);
            }
        });

    ui.add_space(8.0);

    // Show selected keyset balance
    let selected_balance = meltable_keysets
        .iter()
        .find(|kb| kb.keyset_id == form.selected_keyset)
        .map(|kb| kb.balance)
        .unwrap_or(0);

    if !form.selected_keyset.is_empty() {
        ui.label(format!("Available balance: {} ehash", selected_balance));
        ui.add_space(8.0);
    }

    // --- Amount input ---
    ui.label("Amount (ehash):");
    ui.add(
        egui::TextEdit::singleline(&mut form.amount)
            .desired_width(200.0)
            .hint_text("e.g. 1000"),
    );
    ui.add_space(8.0);

    // --- Invoice input ---
    ui.label("BOLT11 Invoice:");
    ui.add(
        egui::TextEdit::multiline(&mut form.invoice)
            .desired_width(ui.available_width().min(500.0))
            .desired_rows(4)
            .hint_text("lnbc..."),
    );
    ui.add_space(12.0);

    // --- Validation ---
    let parsed_amount: Option<u64> = form.amount.trim().parse().ok();
    let amount_valid = parsed_amount.map(|a| a > 0 && a <= selected_balance).unwrap_or(false);
    let invoice_trimmed = form.invoice.trim();
    let invoice_valid = invoice_trimmed.starts_with("lnbc")
        || invoice_trimmed.starts_with("lntb")
        || invoice_trimmed.starts_with("lnbcrt");
    let keyset_selected = !form.selected_keyset.is_empty()
        && meltable_keysets.iter().any(|kb| kb.keyset_id == form.selected_keyset);
    let can_submit = keyset_selected && amount_valid && invoice_valid;

    // Show validation hints
    if !form.amount.is_empty() && !amount_valid {
        if let Some(a) = parsed_amount {
            if a == 0 {
                ui.colored_label(egui::Color32::from_rgb(200, 100, 100), "Amount must be > 0");
            } else if a > selected_balance {
                ui.colored_label(
                    egui::Color32::from_rgb(200, 100, 100),
                    format!("Amount exceeds available balance ({})", selected_balance),
                );
            }
        } else {
            ui.colored_label(
                egui::Color32::from_rgb(200, 100, 100),
                "Amount must be a valid number",
            );
        }
    }

    if !form.invoice.is_empty() && !invoice_valid {
        ui.colored_label(
            egui::Color32::from_rgb(200, 100, 100),
            "Invoice must start with lnbc, lntb, or lnbcrt",
        );
    }

    ui.add_space(8.0);

    // --- Execute button ---
    let button = egui::Button::new("Execute Melt");
    if ui.add_enabled(can_submit, button).clicked() {
        if let Some(amount) = parsed_amount {
            let _ = cmd_tx.send(WalletCommand::ExecuteMelt {
                keyset_id: form.selected_keyset.clone(),
                amount,
                invoice: invoice_trimmed.to_string(),
            });
            // Clear the form after submission
            form.amount.clear();
            form.invoice.clear();
        }
    }
}

/// Truncate a keyset ID for display (show first 8 and last 4 chars).
fn truncate_keyset_id(id: &str) -> String {
    if id.len() > 14 {
        format!("{}...{}", &id[..8], &id[id.len() - 4..])
    } else {
        id.to_string()
    }
}
