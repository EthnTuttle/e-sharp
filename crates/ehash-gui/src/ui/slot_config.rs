use eframe::egui;

use crate::app::EhashGui;
use crate::persistence::config::{SlotDefinition, TransportMode};
use crate::types::{Network, ServiceId};

impl EhashGui {
    pub fn render_slot_config_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Slot Configuration");
        ui.separator();

        let mut config_changed = false;

        while self.config.slots.len() < self.num_slots {
            self.config.slots.push(SlotDefinition::default());
        }

        let active = self.active_slot;
        if active >= self.config.slots.len() {
            ui.label("No slot selected.");
            return;
        }

        // === Basic Config ===
        ui.group(|ui| {
            ui.strong("Basic");
            ui.add_space(4.0);

            // Slot name
            ui.horizontal(|ui| {
                ui.label("Name:");
                let name = &mut self.config.slots[active].name;
                if ui.text_edit_singleline(name).changed() {
                    config_changed = true;
                }
            });

            // Network (mainnet only for now)
            ui.horizontal(|ui| {
                ui.label("Network:");
                ui.label("Mainnet");
            });
            self.config.slots[active].network = Network::Mainnet;

            ui.add_space(8.0);

            // Upstream pool (for JDC)
            ui.label("Upstream Pool:");
            ui.horizontal(|ui| {
                ui.label("URL:");
                let url = self.config.slots[active]
                    .upstream_pool_url
                    .get_or_insert_with(String::new);
                if ui
                    .add(egui::TextEdit::singleline(url).hint_text("pool.example.com:3333"))
                    .changed()
                {
                    config_changed = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Pubkey:");
                let pk = self.config.slots[active]
                    .upstream_pool_pubkey
                    .get_or_insert_with(String::new);
                if ui
                    .add(egui::TextEdit::singleline(pk).hint_text("hex authority pubkey"))
                    .changed()
                {
                    config_changed = true;
                }
            });

            ui.add_space(8.0);

            // Mining username
            ui.horizontal(|ui| {
                ui.label("Username:");
                let user = self.config.slots[active]
                    .mining_username
                    .get_or_insert_with(String::new);
                if ui
                    .add(egui::TextEdit::singleline(user).hint_text("hpub1... or pool account"))
                    .changed()
                {
                    config_changed = true;
                }
            });
        });

        ui.add_space(12.0);

        // === Deep Settings (collapsible) ===
        egui::CollapsingHeader::new("Advanced Settings")
            .default_open(false)
            .show(ui, |ui| {
                // Services checkboxes
                ui.label("Services:");
                for &service in ServiceId::ALL {
                    let enabled = self.config.slots[active].services.contains(&service);
                    let mut checked = enabled;
                    if ui.checkbox(&mut checked, service.display_name()).changed() {
                        if checked {
                            if !self.config.slots[active].services.contains(&service) {
                                self.config.slots[active].services.push(service);
                            }
                        } else {
                            self.config.slots[active]
                                .services
                                .retain(|s| *s != service);
                        }
                        config_changed = true;
                    }
                }

                ui.add_space(8.0);

                // Solo mode
                let solo = &mut self.config.slots[active].solo_mode;
                if ui
                    .checkbox(solo, "Solo mode (one service at a time)")
                    .changed()
                {
                    config_changed = true;
                }

                ui.add_space(8.0);
                ui.separator();

                // Transport
                ui.label("Transport:");
                let is_ssh = self.config.slots[active].transport.is_ssh();
                let mut transport_idx: usize = if is_ssh { 1 } else { 0 };
                let prev_idx = transport_idx;

                egui::ComboBox::from_id_salt(format!("transport_mode_{}", active))
                    .selected_text(if transport_idx == 0 { "Local" } else { "SSH Remote" })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut transport_idx, 0, "Local");
                        ui.selectable_value(&mut transport_idx, 1, "SSH Remote");
                    });

                if transport_idx != prev_idx {
                    self.config.slots[active].transport = if transport_idx == 0 {
                        TransportMode::Local
                    } else {
                        TransportMode::Ssh {
                            profile_name: String::new(),
                        }
                    };
                    config_changed = true;
                }

                if let TransportMode::Ssh { ref mut profile_name } =
                    self.config.slots[active].transport
                {
                    ui.add_space(4.0);
                    let profiles = &self.config.connection_profiles;
                    let profile_names: Vec<&str> =
                        profiles.iter().map(|p| p.name.as_str()).collect();

                    if profiles.is_empty() {
                        ui.colored_label(egui::Color32::YELLOW, "No SSH profiles configured.");
                    } else {
                        let mut selected = profile_names
                            .iter()
                            .position(|n| n == profile_name)
                            .unwrap_or(0);

                        let display = profile_names.get(selected).copied().unwrap_or("(none)");
                        egui::ComboBox::from_id_salt(format!("ssh_profile_{}", active))
                            .selected_text(display)
                            .show_ui(ui, |ui| {
                                for (i, name) in profile_names.iter().enumerate() {
                                    ui.selectable_value(&mut selected, i, *name);
                                }
                            });

                        let new_name = profile_names
                            .get(selected)
                            .map(|s| s.to_string())
                            .unwrap_or_default();
                        if *profile_name != new_name {
                            *profile_name = new_name;
                            config_changed = true;
                        }
                    }
                }

                ui.add_space(8.0);
                ui.separator();

                // Env file path
                ui.horizontal(|ui| {
                    ui.label(".env file:");
                    let path_str = self.config.slots[active]
                        .env_file
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    let mut path_edit = path_str;
                    if ui
                        .add(egui::TextEdit::singleline(&mut path_edit).hint_text("/path/to/.env"))
                        .changed()
                    {
                        self.config.slots[active].env_file = if path_edit.is_empty() {
                            None
                        } else {
                            Some(std::path::PathBuf::from(path_edit))
                        };
                        config_changed = true;
                    }
                });
            });

        ui.add_space(12.0);

        // Slot management
        ui.horizontal(|ui| {
            let can_add = self.num_slots < 4;
            if ui
                .add_enabled(can_add, egui::Button::new("+ Add Slot"))
                .clicked()
            {
                let new_name = format!("Slot {}", self.num_slots + 1);
                self.config.slots.push(SlotDefinition {
                    name: new_name,
                    ..SlotDefinition::default()
                });
                self.num_slots += 1;
                config_changed = true;
            }

            let can_remove = self.num_slots > 1;
            if ui
                .add_enabled(can_remove, egui::Button::new("- Remove Slot"))
                .clicked()
            {
                if self.num_slots > 1 {
                    self.num_slots -= 1;
                    if self.config.slots.len() > self.num_slots {
                        self.config.slots.truncate(self.num_slots);
                    }
                    if self.active_slot >= self.num_slots {
                        self.active_slot = self.num_slots - 1;
                    }
                    config_changed = true;
                }
            }
        });

        ui.label(format!("Slots: {} / 4", self.num_slots));

        // Persist
        if config_changed {
            if let Err(e) = self.persistence.save_config(&self.config) {
                self.last_error = Some(format!("Failed to save config: {}", e));
            }
        }
    }
}
