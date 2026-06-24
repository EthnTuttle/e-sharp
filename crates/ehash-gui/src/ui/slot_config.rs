use eframe::egui;

use crate::app::{ConfirmDialog, EhashGui};
use crate::channels::Command;
use crate::persistence::config::ServiceConfig;
use crate::types::ServiceId;

impl EhashGui {
    pub fn render_config_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Configuration");
        ui.separator();

        let mut config_changed = false;

        // === Per-service enable/disable + unit name override ===
        ui.group(|ui| {
            ui.strong("Services");
            ui.add_space(4.0);

            for &service in ServiceId::ALL {
                let svc_config = self
                    .config
                    .services
                    .entry(service)
                    .or_insert_with(ServiceConfig::default);

                let mut enabled = svc_config.enabled;
                if ui.checkbox(&mut enabled, service.display_name()).changed() {
                    self.config
                        .services
                        .get_mut(&service)
                        .unwrap()
                        .enabled = enabled;
                    config_changed = true;
                }

                // Expandable unit name override
                let id_salt = format!("unit_override_{}", service.name());
                egui::CollapsingHeader::new(
                    egui::RichText::new(format!("Unit: {}", service.default_unit_name()))
                        .small()
                        .weak(),
                )
                .id_salt(&id_salt)
                .default_open(false)
                .show(ui, |ui| {
                    let svc = self.config.services.get_mut(&service).unwrap();
                    let mut unit_text = svc
                        .unit_name
                        .clone()
                        .unwrap_or_default();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut unit_text)
                                .hint_text(service.default_unit_name()),
                        )
                        .changed()
                    {
                        svc.unit_name = if unit_text.is_empty() {
                            None
                        } else {
                            Some(unit_text)
                        };
                        config_changed = true;
                    }
                });

                ui.add_space(2.0);
            }
        });

        ui.add_space(12.0);

        // === .env file path ===
        ui.group(|ui| {
            ui.strong("Environment");
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                ui.label(".env file:");
                let mut path_text = self
                    .config
                    .env_file
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut path_text)
                            .hint_text("/path/to/.env")
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    self.config.env_file = if path_text.is_empty() {
                        None
                    } else {
                        Some(std::path::PathBuf::from(path_text))
                    };
                    config_changed = true;
                }
            });
        });

        ui.add_space(8.0);

        // === Mint URL ===
        ui.group(|ui| {
            ui.strong("Mint");
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                ui.label("Mint URL:");
                let mut mint_text = self.config.mint_url.clone().unwrap_or_default();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut mint_text)
                            .hint_text("https://mint.example.com")
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    self.config.mint_url = if mint_text.is_empty() {
                        None
                    } else {
                        Some(mint_text)
                    };
                    config_changed = true;
                }
            });
        });

        // === Persist on change ===
        if config_changed {
            if let Err(e) = self.persistence.save_config(&self.config) {
                self.last_error = Some(format!("Failed to save config: {}", e));
            }
        }

        ui.add_space(20.0);
        ui.separator();
        ui.add_space(8.0);

        // === Danger Zone ===
        ui.group(|ui| {
            ui.colored_label(
                egui::Color32::from_rgb(255, 80, 80),
                egui::RichText::new("Danger Zone").strong(),
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("These actions permanently delete data and cannot be undone.")
                    .small()
                    .weak(),
            );
            ui.add_space(8.0);

            if ui
                .button(egui::RichText::new("Reset Wallet DB").color(egui::Color32::from_rgb(255, 120, 120)))
                .on_hover_text("Delete local wallet (tokens.json, wallet.json)")
                .clicked()
            {
                self.confirm_dialog = Some(ConfirmDialog {
                    title: "Reset Wallet Database".to_string(),
                    message: "This will permanently delete your local wallet and all token proofs.\n\
                              Any unmelted tokens will be LOST FOREVER.\n\n\
                              Are you absolutely sure?"
                        .to_string(),
                    command: Command::ResetWalletDb,
                });
            }

            ui.add_space(4.0);

            if ui
                .button(egui::RichText::new("Reset Mint DB").color(egui::Color32::from_rgb(255, 120, 120)))
                .on_hover_text("Delete the mint SQLite database")
                .clicked()
            {
                self.confirm_dialog = Some(ConfirmDialog {
                    title: "Reset Mint Database".to_string(),
                    message: "This will permanently delete the mint database.\n\
                              All issued tokens, keyset history, and share records will be lost.\n\
                              The mint service will be stopped first.\n\n\
                              Are you absolutely sure?"
                        .to_string(),
                    command: Command::ResetMintDb,
                });
            }

            ui.add_space(4.0);

            if ui
                .button(egui::RichText::new("Reset ALL Databases").color(egui::Color32::from_rgb(255, 60, 60)))
                .on_hover_text("Delete both the wallet and mint databases")
                .clicked()
            {
                self.confirm_dialog = Some(ConfirmDialog {
                    title: "Reset ALL Databases".to_string(),
                    message: "This will permanently delete BOTH the wallet AND the mint database.\n\
                              All tokens, wallet data, keyset history, and share records will be lost.\n\
                              The mint service will be stopped first.\n\n\
                              THIS CANNOT BE UNDONE. Are you absolutely sure?"
                        .to_string(),
                    command: Command::ResetAllDbs,
                });
            }

            // Show status of last reset operation
            if let Some(status) = &self.db_reset_status {
                ui.add_space(8.0);
                if status.success {
                    ui.colored_label(
                        egui::Color32::from_rgb(100, 255, 100),
                        &status.message,
                    );
                } else {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 100, 100),
                        &status.message,
                    );
                }
            }
        });
    }
}
