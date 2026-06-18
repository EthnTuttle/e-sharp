//! Receive view — import ecash tokens from a cashuB string.

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use crate::ui::theme;
use crate::wallet_task::WalletCommand;

/// Form state for the receive view.
#[derive(Debug, Clone, Default)]
pub struct ReceiveForm {
    pub token_str: String,
    pub status: Option<ReceiveStatus>,
}

#[derive(Debug, Clone)]
pub enum ReceiveStatus {
    Success(u64),
    Error(String),
}

/// Render the receive (token import) view. Returns true if a command was dispatched.
pub fn render(
    ui: &mut egui::Ui,
    form: &mut ReceiveForm,
    cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) -> bool {
    let mut fired = false;
    ui.heading("Receive Tokens");
    ui.add_space(8.0);
    ui.label("Paste a Cashu token string to import it into your wallet.");
    ui.add_space(12.0);

    // Token input
    ui.label("Token:");
    ui.add(
        egui::TextEdit::multiline(&mut form.token_str)
            .desired_width(ui.available_width().min(500.0))
            .desired_rows(4)
            .hint_text("cashuA... or cashuB..."),
    );
    ui.add_space(8.0);

    // Validation
    let trimmed = form.token_str.trim();
    let token_valid = trimmed.starts_with("cashuA") || trimmed.starts_with("cashuB");

    if !form.token_str.is_empty() && !token_valid {
        ui.colored_label(theme::ERROR_SOFT, "Token must start with cashuA or cashuB");
    }

    ui.add_space(4.0);

    let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
    if ui.add_enabled(token_valid, egui::Button::new("Receive")).clicked()
        || (enter_pressed && token_valid)
    {
        form.status = None;
        let _ = cmd_tx.send(WalletCommand::ReceiveToken {
            token_str: trimmed.to_string(),
        });
        form.token_str.clear();
        fired = true;
    }

    // Status display
    if let Some(ref status) = form.status {
        ui.add_space(12.0);
        match status {
            ReceiveStatus::Success(amount) => {
                ui.colored_label(theme::SUCCESS, format!("Received {} ehash", amount));
            }
            ReceiveStatus::Error(msg) => {
                ui.colored_label(theme::ERROR, msg);
            }
        }
    }

    fired
}
