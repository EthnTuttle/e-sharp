//! Settings view — edit and persist forge configuration.

use eframe::egui;

use crate::config::ForgeConfig;
use crate::ui::theme;

/// Mutable state for the settings form fields.
#[derive(Debug, Clone)]
pub struct SettingsForm {
    pub mint_node_id: String,
    /// Status message after save attempt.
    pub status_message: Option<(String, bool)>,
}

impl SettingsForm {
    /// Initialize form fields from the current config.
    pub fn from_config(config: &ForgeConfig) -> Self {
        Self {
            mint_node_id: config.mint_node_id.clone(),
            status_message: None,
        }
    }

    /// Save form values back to disk.
    pub fn save(&mut self) {
        let config = ForgeConfig {
            hpub: String::new(),
            mint_node_id: self.mint_node_id.trim().to_string(),
            harvest_reserve: 0,
        };

        match config.save() {
            Ok(()) => {
                self.status_message = Some(("Settings saved. Restart Forge to apply.".to_string(), true));
            }
            Err(e) => {
                self.status_message = Some((format!("Save failed: {}", e), false));
            }
        }
    }
}

/// Render the settings view.
pub fn render(ui: &mut egui::Ui, form: &mut SettingsForm, wallet_hpub: Option<&str>) {
    ui.heading("Settings");
    ui.add_space(8.0);

    ui.label("Configuration is stored at:");
    ui.monospace(ForgeConfig::path().display().to_string());
    ui.add_space(12.0);

    // Mint Node ID field
    ui.strong("Mint Node ID");
    ui.add_space(2.0);
    ui.text_edit_singleline(&mut form.mint_node_id);
    ui.add_space(2.0);
    ui.weak("Paste the mint operator's Iroh Node ID (base32). Connection uses Iroh QUIC.");
    ui.add_space(12.0);

    // HPub display (read-only, derived from wallet key)
    ui.strong("HPub (Hash Public Key)");
    ui.add_space(2.0);
    if let Some(hpub) = wallet_hpub {
        ui.horizontal(|ui| {
            ui.monospace(hpub);
            theme::copy_button(ui, hpub);
        });
        ui.add_space(2.0);
        ui.weak("Derived from wallet key. Use this in your SV2 translator config.");
    } else {
        ui.weak("No wallet loaded — generate one from the onboarding screen.");
    }
    ui.add_space(16.0);

    // Save button + Enter key
    let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
    if ui.button("Save").clicked() || enter_pressed {
        form.save();
    }

    // Status message
    if let Some((ref msg, success)) = form.status_message {
        ui.add_space(8.0);
        let color = if success { theme::SUCCESS } else { theme::ERROR };
        ui.colored_label(color, msg);
    }
}
