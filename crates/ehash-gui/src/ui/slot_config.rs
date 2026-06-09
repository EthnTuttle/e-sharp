use eframe::egui;

use crate::app::EhashGui;
use crate::persistence::config::{SlotDefinition, TransportMode};
use crate::types::ServiceId;

impl EhashGui {
    pub fn render_slot_config_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Slot Configuration");
        ui.separator();

        let mut config_changed = false;

        // Ensure config.slots has enough entries
        while self.config.slots.len() < self.num_slots {
            self.config.slots.push(SlotDefinition::default());
        }

        let active = self.active_slot;
        if active >= self.config.slots.len() {
            ui.label("No slot selected.");
            return;
        }

        ui.group(|ui| {
            ui.label(format!("Slot {} Settings", active + 1));
            ui.separator();

            // Editable slot name
            ui.horizontal(|ui| {
                ui.label("Name:");
                let name = &mut self.config.slots[active].name;
                let response = ui.text_edit_singleline(name);
                if response.lost_focus() || response.changed() {
                    config_changed = true;
                }
            });

            ui.add_space(8.0);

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

            // Solo mode toggle
            let solo = &mut self.config.slots[active].solo_mode;
            if ui
                .checkbox(solo, "Solo mode (only one service runs at a time)")
                .changed()
            {
                config_changed = true;
            }

            ui.add_space(8.0);
            ui.separator();

            // Transport mode selector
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

            // When SSH is selected, show connection profile selector
            if let TransportMode::Ssh { ref mut profile_name } = self.config.slots[active].transport
            {
                ui.add_space(4.0);
                ui.label("Connection Profile:");

                let profiles = &self.config.connection_profiles;
                let profile_names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();

                if profiles.is_empty() {
                    ui.colored_label(
                        egui::Color32::YELLOW,
                        "No profiles configured. Add one in Preferences.",
                    );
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
        });

        ui.add_space(12.0);

        // Add / Remove slot buttons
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
                // Remove the last slot (or current if it's the last)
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

        ui.add_space(8.0);
        ui.label(format!("Slots: {} / 4", self.num_slots));

        // Persist changes
        if config_changed {
            if let Err(e) = self.persistence.save_config(&self.config) {
                self.last_error = Some(format!("Failed to save config: {}", e));
            }
        }
    }
}
