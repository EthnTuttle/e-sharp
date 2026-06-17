//! Settings view — edit and persist forge configuration.

use eframe::egui;

use crate::config::ForgeConfig;

/// Mutable state for the settings form fields.
#[derive(Debug, Clone)]
pub struct SettingsForm {
    pub mint_url: String,
    pub hpub: String,
    /// Status message after save attempt.
    pub status_message: Option<(String, bool)>,
}

impl SettingsForm {
    /// Initialize form fields from the current config.
    pub fn from_config(config: &ForgeConfig) -> Self {
        Self {
            mint_url: config.mint_url.clone(),
            hpub: config.hpub.clone(),
            status_message: None,
        }
    }

    /// Save form values back to disk.
    pub fn save(&mut self) {
        let config = ForgeConfig {
            mint_url: self.mint_url.clone(),
            hpub: self.hpub.clone(),
        };

        match config.save() {
            Ok(()) => {
                self.status_message = Some(("Settings saved.".to_string(), true));
            }
            Err(e) => {
                self.status_message = Some((format!("Save failed: {}", e), false));
            }
        }
    }
}

/// Render the settings view.
pub fn render(ui: &mut egui::Ui, form: &mut SettingsForm) {
    ui.heading("Settings");
    ui.add_space(8.0);

    ui.label("Configuration is stored at:");
    ui.monospace(ForgeConfig::path().display().to_string());
    ui.add_space(12.0);

    // Mint URL field
    ui.strong("Mint URL");
    ui.add_space(2.0);
    ui.text_edit_singleline(&mut form.mint_url);
    ui.add_space(8.0);

    // HPub field
    ui.strong("HPub (Hash Public Key)");
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new("Your public key for share attribution in the SV2 translator.")
            .weak(),
    );
    ui.add_space(2.0);
    let hpub_edit = egui::TextEdit::singleline(&mut form.hpub)
        .hint_text("Enter your hash public key for share attribution");
    ui.add(hpub_edit);
    ui.add_space(16.0);

    // Save button
    if ui.button("Save").clicked() {
        form.save();
    }

    // Status message
    if let Some((ref msg, success)) = form.status_message {
        ui.add_space(8.0);
        let color = if success {
            egui::Color32::from_rgb(80, 200, 80)
        } else {
            egui::Color32::from_rgb(220, 100, 80)
        };
        ui.colored_label(color, msg);
    }
}
