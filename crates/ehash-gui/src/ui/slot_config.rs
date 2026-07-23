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
                    // The effective unit name BEFORE any edit this frame — used to
                    // migrate the matching `remote_services` entry so renaming a
                    // unit does not silently un-remote the service and orphan a
                    // stale entry (remote_services stores effective unit strings).
                    let old_unit = self.config.unit_name(service);
                    let mut unit_text = self
                        .config
                        .services
                        .get(&service)
                        .and_then(|s| s.unit_name.clone())
                        .unwrap_or_default();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut unit_text)
                                .hint_text(service.default_unit_name()),
                        )
                        .changed()
                    {
                        self.config.services.get_mut(&service).unwrap().unit_name =
                            if unit_text.trim().is_empty() {
                                None
                            } else {
                                Some(unit_text.trim().to_string())
                            };
                        // Recompute the effective name and migrate remote_services
                        // in place so an already-remote service stays remote.
                        let new_unit = self.config.unit_name(service);
                        if new_unit != old_unit {
                            for u in self.config.remote_services.iter_mut() {
                                if *u == old_unit {
                                    *u = new_unit.clone();
                                }
                            }
                        }
                        config_changed = true;
                    }
                });

                ui.add_space(2.0);
            }
        });

        ui.add_space(12.0);

        // === Remote host (SSH-managed services) ===
        ui.group(|ui| {
            ui.strong("Remote Host");
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "Manage selected services on another machine over SSH \
                     (systemctl + journal logs). Use an ssh destination or \
                     ~/.ssh/config alias, e.g. user@host or bigdeal.",
                )
                .small()
                .weak(),
            );
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label("SSH host:");
                let mut host_text = self.config.remote_host.clone().unwrap_or_default();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut host_text)
                            .hint_text("user@host or ssh-config alias")
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    self.config.remote_host = if host_text.trim().is_empty() {
                        None
                    } else {
                        Some(host_text.trim().to_string())
                    };
                    config_changed = true;
                }
            });

            ui.add_space(6.0);

            // Per-service remote toggle. Each toggle adds/removes the service's
            // effective unit name from `remote_services`. Disabled (with an
            // explanatory hint) until an SSH host is set.
            let host_set = self
                .config
                .remote_host
                .as_ref()
                .map(|h| !h.trim().is_empty())
                .unwrap_or(false);

            ui.add_enabled_ui(host_set, |ui| {
                ui.label(egui::RichText::new("Managed remotely:").small());
                for &service in ServiceId::ALL {
                    let unit = self.config.unit_name(service);
                    let mut is_remote = self.config.remote_services.iter().any(|u| u == &unit);
                    if ui
                        .checkbox(&mut is_remote, service.display_name())
                        .on_hover_text(format!("unit: {}", unit))
                        .changed()
                    {
                        if is_remote {
                            if !self.config.remote_services.contains(&unit) {
                                self.config.remote_services.push(unit);
                            }
                        } else {
                            self.config.remote_services.retain(|u| u != &unit);
                        }
                        config_changed = true;
                    }
                }
            });

            if !host_set {
                ui.label(
                    egui::RichText::new("Set an SSH host to enable per-service remote management.")
                        .small()
                        .italics()
                        .weak(),
                );
            }

            // Advanced: remote daemon ports + remote bitcoind cookie path. The
            // defaults are standard, so this stays collapsed for the common case.
            if host_set {
                ui.add_space(4.0);
                egui::CollapsingHeader::new(
                    egui::RichText::new("Advanced remote ports").small(),
                )
                .id_salt("advanced_remote_ports")
                .default_open(false)
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(
                            "Real ports of the remote daemons (SSH-forwarded to \
                             127.0.0.1 locally for metrics + wallet).",
                        )
                        .small()
                        .weak(),
                    );
                    ui.add_space(4.0);

                    let rp = &mut self.config.remote_ports;
                    egui::Grid::new("remote_ports_grid")
                        .num_columns(2)
                        .spacing([12.0, 4.0])
                        .show(ui, |ui| {
                            ui.label("bitcoind RPC:");
                            if ui.add(egui::DragValue::new(&mut rp.bitcoind_rpc)).changed() {
                                config_changed = true;
                            }
                            ui.end_row();

                            ui.label("mint HTTP:");
                            if ui.add(egui::DragValue::new(&mut rp.mint_http)).changed() {
                                config_changed = true;
                            }
                            ui.end_row();

                            ui.label("mint LDK web:");
                            if ui.add(egui::DragValue::new(&mut rp.mint_ldk_web)).changed() {
                                config_changed = true;
                            }
                            ui.end_row();

                            ui.label("JDC monitoring:");
                            if ui.add(egui::DragValue::new(&mut rp.jdc_monitoring)).changed() {
                                config_changed = true;
                            }
                            ui.end_row();

                            ui.label("Translator monitoring:");
                            if ui
                                .add(egui::DragValue::new(&mut rp.translator_monitoring))
                                .changed()
                            {
                                config_changed = true;
                            }
                            ui.end_row();
                        });

                    // Remote bitcoind cookie path — only relevant when bitcoind is remote.
                    if self.config.is_remote(ServiceId::Bitcoind) {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Remote cookie:");
                            let mut cookie = self
                                .config
                                .remote_bitcoind_cookie_path
                                .clone()
                                .unwrap_or_default();
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut cookie)
                                        .hint_text("~/.bitcoin/.cookie")
                                        .desired_width(f32::INFINITY),
                                )
                                .on_hover_text(
                                    "Path to bitcoind's cookie ON THE REMOTE HOST \
                                     (read over SSH for RPC auth).",
                                )
                                .changed()
                            {
                                self.config.remote_bitcoind_cookie_path =
                                    if cookie.trim().is_empty() {
                                        None
                                    } else {
                                        Some(cookie.trim().to_string())
                                    };
                                config_changed = true;
                            }
                        });
                    }
                });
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
                self.last_error =
                    Some((format!("Failed to save config: {}", e), std::time::Instant::now()));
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

            // When the mint is remote-managed, the DB lives on the remote host and
            // the reset runs over SSH — say so explicitly in the confirmation.
            let mint_target = match self.config.service_location(ServiceId::EhashMint) {
                Some(host) => format!("on the REMOTE host ({host})"),
                None => "on this machine".to_string(),
            };

            if ui
                .button(egui::RichText::new("Reset Mint DB").color(egui::Color32::from_rgb(255, 120, 120)))
                .on_hover_text("Delete the mint SQLite database")
                .clicked()
            {
                self.confirm_dialog = Some(ConfirmDialog {
                    title: "Reset Mint Database".to_string(),
                    message: format!(
                        "This will permanently delete the mint database {mint_target}.\n\
                         All issued tokens, keyset history, and share records will be lost.\n\
                         The mint service will be stopped first.\n\n\
                         Are you absolutely sure?"
                    ),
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
                    message: format!(
                        "This will permanently delete the LOCAL wallet AND the mint database {mint_target}.\n\
                         All tokens, wallet data, keyset history, and share records will be lost.\n\
                         The mint service will be stopped first.\n\n\
                         THIS CANNOT BE UNDONE. Are you absolutely sure?"
                    ),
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
