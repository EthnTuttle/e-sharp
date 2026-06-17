//! Onboarding view — wallet key generation or import when no wallet exists.

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use crate::wallet_task::WalletCommand;

/// Form state for the import field.
#[derive(Debug, Clone, Default)]
pub struct OnboardingForm {
    pub import_hex: String,
    pub error_message: Option<String>,
}

/// Render the onboarding (wallet init) view.
pub fn render(
    ui: &mut egui::Ui,
    form: &mut OnboardingForm,
    cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    ui.vertical_centered(|ui| {
        ui.add_space(40.0);
        ui.heading("Welcome to ehash Forge");
        ui.add_space(8.0);
        ui.label("No wallet found. Create or import one to get started.");
        ui.add_space(24.0);

        // Generate button
        if ui.button("Generate New Wallet").clicked() {
            form.error_message = None;
            let _ = cmd_tx.send(WalletCommand::GenerateWallet);
        }

        ui.add_space(24.0);
        ui.separator();
        ui.add_space(16.0);

        // Import section
        ui.label("Or import an existing secret key (64 hex characters):");
        ui.add_space(4.0);

        let import_edit = egui::TextEdit::singleline(&mut form.import_hex)
            .desired_width(460.0)
            .hint_text("hex-encoded 32-byte secret key")
            .font(egui::TextStyle::Monospace);
        ui.add(import_edit);
        ui.add_space(8.0);

        let hex_valid = form.import_hex.trim().len() == 64
            && form.import_hex.trim().chars().all(|c| c.is_ascii_hexdigit());

        if ui.add_enabled(hex_valid, egui::Button::new("Import")).clicked() {
            form.error_message = None;
            let _ = cmd_tx.send(WalletCommand::ImportWallet {
                hex_key: form.import_hex.trim().to_string(),
            });
        }

        if !form.import_hex.is_empty() && !hex_valid {
            ui.add_space(4.0);
            ui.colored_label(
                egui::Color32::from_rgb(200, 100, 100),
                "Key must be exactly 64 hex characters",
            );
        }

        if let Some(ref msg) = form.error_message {
            ui.add_space(8.0);
            ui.colored_label(egui::Color32::from_rgb(220, 80, 80), msg);
        }
    });
}
