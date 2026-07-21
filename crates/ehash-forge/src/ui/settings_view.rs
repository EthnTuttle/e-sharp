//! Settings view — edit and persist forge configuration.

use eframe::egui;

use crate::config::ForgeConfig;
use crate::ui::theme;

/// Mutable state for the settings form fields.
#[derive(Debug, Clone)]
pub struct SettingsForm {
    pub mint_node_id: String,
    pub mint_host: String,
    /// Selected transport: "iroh" or "http".
    pub mint_transport: String,
    pub mint_http_url: String,
    /// Status message after save attempt.
    pub status_message: Option<(String, bool)>,
}

impl SettingsForm {
    /// Initialize form fields from the current config.
    pub fn from_config(config: &ForgeConfig) -> Self {
        Self {
            mint_node_id: config.mint_node_id.clone(),
            mint_host: config.mint_host.clone(),
            mint_transport: config.mint_transport.clone(),
            mint_http_url: config.mint_http_url.clone(),
            status_message: None,
        }
    }

    /// Save form values back to disk.
    pub fn save(&mut self) {
        let config = ForgeConfig {
            hpub: String::new(),
            mint_node_id: self.mint_node_id.trim().to_string(),
            mint_host: self.mint_host.trim().to_string(),
            mint_transport: self.mint_transport.clone(),
            mint_http_url: self.mint_http_url.trim().to_string(),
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

    // Transport toggle
    ui.strong("Mint Transport");
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.selectable_value(&mut form.mint_transport, "iroh".to_string(), "Iroh (P2P)");
        ui.selectable_value(&mut form.mint_transport, "http".to_string(), "HTTP (direct)");
    });
    ui.add_space(2.0);
    ui.weak("Iroh: P2P/NAT traversal. HTTP: direct REST API (reliable for LAN/co-located mints).");
    ui.add_space(12.0);

    // Mint Node ID field (always shown — used for token provenance in both modes)
    ui.strong("Mint Node ID");
    ui.add_space(2.0);
    ui.text_edit_singleline(&mut form.mint_node_id);
    ui.add_space(2.0);
    ui.weak("The mint operator's Iroh Node ID (base32). Identifies the mint for token provenance.");
    ui.add_space(12.0);

    if form.mint_transport == "http" {
        // HTTP URL field
        ui.strong("Mint HTTP URL");
        ui.add_space(2.0);
        ui.text_edit_singleline(&mut form.mint_http_url);
        ui.add_space(2.0);
        ui.weak("Base URL of the mint's HTTP API (e.g., http://192.168.1.105:8092).");
        ui.add_space(12.0);
    } else {
        // Mint Host (direct Iroh address hint)
        ui.strong("Mint Host (optional)");
        ui.add_space(2.0);
        ui.text_edit_singleline(&mut form.mint_host);
        ui.add_space(2.0);
        ui.weak("Direct IP:port for Iroh (e.g., 192.168.1.105:44560). Used when relay/discovery is unavailable.");
        ui.add_space(12.0);
    }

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
