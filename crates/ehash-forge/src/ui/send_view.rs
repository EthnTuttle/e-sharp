//! Send view — export ecash tokens as a cashuB string for transfer.

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use crate::wallet_task::{WalletCommand, WalletState};

/// Form state for the send view.
#[derive(Debug, Clone, Default)]
pub struct SendForm {
    pub amount: String,
    pub last_token: Option<String>,
}

/// Render the send (token export) view.
pub fn render(
    ui: &mut egui::Ui,
    wallet_state: &WalletState,
    form: &mut SendForm,
    cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    ui.heading("Send Tokens");
    ui.add_space(8.0);
    ui.label(format!("Available balance: {} ehash", wallet_state.total_balance));
    ui.add_space(12.0);

    // Amount input
    ui.label("Amount (ehash):");
    ui.add(
        egui::TextEdit::singleline(&mut form.amount)
            .desired_width(200.0)
            .hint_text("e.g. 100"),
    );
    ui.add_space(8.0);

    // Validation
    let parsed_amount: Option<u64> = form.amount.trim().parse().ok();
    let amount_valid = parsed_amount
        .map(|a| a > 0 && a <= wallet_state.total_balance)
        .unwrap_or(false);

    if !form.amount.is_empty() && !amount_valid {
        if let Some(a) = parsed_amount {
            if a == 0 {
                ui.colored_label(egui::Color32::from_rgb(200, 100, 100), "Amount must be > 0");
            } else if a > wallet_state.total_balance {
                ui.colored_label(
                    egui::Color32::from_rgb(200, 100, 100),
                    format!("Exceeds balance ({})", wallet_state.total_balance),
                );
            }
        } else {
            ui.colored_label(
                egui::Color32::from_rgb(200, 100, 100),
                "Must be a valid number",
            );
        }
    }

    ui.add_space(8.0);

    if ui
        .add_enabled(amount_valid, egui::Button::new("Create Token"))
        .clicked()
    {
        if let Some(amount) = parsed_amount {
            form.last_token = None;
            let _ = cmd_tx.send(WalletCommand::SendTokens { amount });
            form.amount.clear();
        }
    }

    // Display generated token
    if let Some(ref token) = form.last_token {
        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);
        ui.strong("Token created:");
        ui.add_space(4.0);

        let mut token_display = token.clone();
        let response = ui.add(
            egui::TextEdit::multiline(&mut token_display)
                .desired_width(ui.available_width().min(500.0))
                .desired_rows(4)
                .font(egui::TextStyle::Monospace),
        );
        response.context_menu(|ui| {
            if ui.button("Copy").clicked() {
                ui.ctx().copy_text(token.clone());
                ui.close_menu();
            }
        });

        ui.add_space(4.0);
        if ui.button("Copy to clipboard").clicked() {
            ui.ctx().copy_text(token.clone());
        }
    }
}
