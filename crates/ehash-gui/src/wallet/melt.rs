use eframe::egui;

use crate::app::EhashGui;
use crate::channels::KeysetLifecycle;
use crate::wallet::task::WalletCommand;

pub struct MeltForm {
    pub invoice: String,
    pub amount: String,
    pub selected_keyset: Option<String>,
    pub status_message: Option<String>,
}

impl Default for MeltForm {
    fn default() -> Self {
        Self {
            invoice: String::new(),
            amount: String::new(),
            selected_keyset: None,
            status_message: None,
        }
    }
}

impl EhashGui {
    pub fn render_melt_form(&mut self, ui: &mut egui::Ui) {
        let meltable: Vec<_> = self
            .wallet_state
            .keysets
            .iter()
            .filter(|k| k.state == KeysetLifecycle::Melting)
            .collect();

        if meltable.is_empty() {
            ui.label("No keysets available for melting.");
            return;
        }

        ui.horizontal(|ui| {
            ui.label("Keyset:");
            egui::ComboBox::from_id_salt("melt_keyset")
                .selected_text(
                    self.melt_form
                        .selected_keyset
                        .as_deref()
                        .unwrap_or("Select..."),
                )
                .show_ui(ui, |ui| {
                    for keyset in &meltable {
                        let label = format!("{} ({} ehash)", keyset.keyset_id, keyset.balance);
                        ui.selectable_value(
                            &mut self.melt_form.selected_keyset,
                            Some(keyset.keyset_id.clone()),
                            label,
                        );
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("Amount (ehash):");
            ui.text_edit_singleline(&mut self.melt_form.amount);
        });

        // Show available balance for selected keyset
        if let Some(ref selected) = self.melt_form.selected_keyset {
            if let Some(keyset) = meltable.iter().find(|k| &k.keyset_id == selected) {
                ui.label(format!("Available: {} ehash", keyset.balance));
            }
        }

        ui.horizontal(|ui| {
            ui.label("BOLT11 Invoice:");
            ui.text_edit_singleline(&mut self.melt_form.invoice);
        });

        // Validation
        let amount_valid = self.melt_form.amount.parse::<u64>().ok().filter(|&a| a > 0);
        let keyset_selected = self.melt_form.selected_keyset.is_some();
        let invoice_filled = !self.melt_form.invoice.trim().is_empty();
        let can_melt = amount_valid.is_some() && keyset_selected && invoice_filled;

        ui.add_enabled_ui(can_melt, |ui| {
            if ui.button("Execute Melt").clicked() {
                if let (Some(keyset_id), Some(amount)) =
                    (self.melt_form.selected_keyset.clone(), amount_valid)
                {
                    let invoice = self.melt_form.invoice.trim().to_string();
                    self.send_wallet_command(WalletCommand::ExecuteMelt {
                        keyset_id,
                        amount,
                        invoice,
                    });
                    self.melt_form.status_message =
                        Some("Melt submitted, waiting for confirmation...".to_string());
                }
            }
        });

        // Show pending melt status
        if let Some(ref pending) = self.wallet_state.pending_melt {
            ui.separator();
            ui.colored_label(
                egui::Color32::YELLOW,
                format!(
                    "Pending: {} ehash from keyset {}",
                    pending.amount, pending.keyset_id
                ),
            );
        }

        // Show status message
        if let Some(ref msg) = self.melt_form.status_message {
            ui.label(msg.as_str());
        }
    }
}
