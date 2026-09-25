//! Onboarding view — wallet key generation or import when no wallet exists.

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use crate::ui::theme;
use crate::wallet_task::WalletCommand;

/// Form state for the import field.
#[derive(Debug, Clone, Default)]
pub struct OnboardingForm {
    pub import_hex: String,
    pub error_message: Option<String>,
    pub generated_secret: Option<String>,
    pub backup_acknowledged: bool,
    /// Path and error of an unreadable wallet.json. While set, generating
    /// or importing a key is disabled: the file may hold the only copy of
    /// the current key.
    pub corrupt: Option<(String, String)>,
}

/// Render the onboarding (wallet init) view.
///
/// Returns `true` if the user has acknowledged the backup and is ready to proceed.
pub fn render(
    ui: &mut egui::Ui,
    form: &mut OnboardingForm,
    cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) -> bool {
    // If a key was just generated, show the backup screen
    if let Some(ref secret) = form.generated_secret.clone() {
        return render_backup_screen(ui, form, secret);
    }

    ui.vertical_centered(|ui| {
        ui.add_space(40.0);
        ui.heading("Welcome to ehash Forge");
        ui.add_space(8.0);
        let blocked = form.corrupt.is_some();
        if let Some((path, error)) = &form.corrupt {
            ui.colored_label(
                theme::ERROR,
                format!("The wallet file {} cannot be read:", path),
            );
            ui.colored_label(theme::ERROR_SOFT, error);
            ui.add_space(4.0);
            ui.colored_label(
                theme::WARNING,
                "It may hold your only copy of the wallet key. Restore it from a backup, \
                 or move it aside (it is kept next to the original) to create or import a key.",
            );
            ui.add_space(8.0);
            if ui.button("Move aside").clicked() {
                form.error_message = None;
                let _ = cmd_tx.send(WalletCommand::QuarantineWallet);
            }
        } else {
            ui.label("No wallet found. Create or import one to get started.");
        }
        ui.add_space(24.0);

        // Generate button
        if ui
            .add_enabled(!blocked, egui::Button::new("Generate New Wallet"))
            .clicked()
        {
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
            && form
                .import_hex
                .trim()
                .chars()
                .all(|c| c.is_ascii_hexdigit());

        if ui
            .add_enabled(hex_valid && !blocked, egui::Button::new("Import"))
            .clicked()
        {
            form.error_message = None;
            let _ = cmd_tx.send(WalletCommand::ImportWallet {
                hex_key: form.import_hex.trim().to_string(),
            });
        }

        if !form.import_hex.is_empty() && !hex_valid {
            ui.add_space(4.0);
            ui.colored_label(theme::ERROR_SOFT, "Key must be exactly 64 hex characters");
        }

        if let Some(ref msg) = form.error_message {
            ui.add_space(8.0);
            ui.colored_label(theme::ERROR, msg);
        }
    });

    false
}

fn render_backup_screen(ui: &mut egui::Ui, form: &mut OnboardingForm, secret: &str) -> bool {
    ui.vertical_centered(|ui| {
        ui.add_space(40.0);
        ui.heading("Back Up Your Wallet Key");
        ui.add_space(8.0);
        ui.colored_label(
            theme::WARNING,
            "Write this down or store it securely. You cannot recover it later.",
        );
        ui.add_space(16.0);

        ui.horizontal(|ui| {
            ui.monospace(secret);
            theme::copy_button(ui, secret);
        });

        ui.add_space(16.0);
        ui.checkbox(
            &mut form.backup_acknowledged,
            "I have securely backed up this key",
        );
        ui.add_space(12.0);

        if ui
            .add_enabled(form.backup_acknowledged, egui::Button::new("Continue"))
            .clicked()
        {
            form.generated_secret = None;
            form.backup_acknowledged = false;
        }
    });

    // Continue means wallet is ready
    form.generated_secret.is_none() && form.backup_acknowledged == false
}
