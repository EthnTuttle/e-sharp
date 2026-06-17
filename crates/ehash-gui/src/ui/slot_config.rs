use eframe::egui;

use crate::app::EhashGui;
use crate::persistence::config::{SlotDefinition, SlotProfile, TransportMode};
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

        // === Profile Selector ===
        ui.group(|ui| {
            ui.strong("Profile");
            ui.add_space(4.0);

            let current_profile = self.config.slots[active].profile.clone();
            let profile_label = match &current_profile {
                SlotProfile::Operator => "Operator (full stack)",
                SlotProfile::Miner => "Miner (remote pool)",
                SlotProfile::Custom => "Custom",
            };

            let mut new_profile = current_profile.clone();
            egui::ComboBox::from_id_salt(format!("slot_profile_{}", active))
                .selected_text(profile_label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut new_profile,
                        SlotProfile::Operator,
                        "Operator (full stack)",
                    );
                    ui.selectable_value(
                        &mut new_profile,
                        SlotProfile::Miner,
                        "Miner (remote pool)",
                    );
                    ui.selectable_value(&mut new_profile, SlotProfile::Custom, "Custom");
                });

            if new_profile != current_profile {
                self.config.slots[active].profile = new_profile.clone();
                // Auto-set services based on profile
                match new_profile {
                    SlotProfile::Miner => {
                        self.config.slots[active].services = ServiceId::miner_services();
                    }
                    SlotProfile::Operator => {
                        self.config.slots[active].services = ServiceId::ALL.to_vec();
                    }
                    SlotProfile::Custom => {
                        // Keep current services as-is
                    }
                }
                config_changed = true;
            }
        });

        ui.add_space(8.0);

        // === Miner: Iroh Connection (prominent) ===
        if self.config.slots[active].profile == SlotProfile::Miner {
            ui.group(|ui| {
                ui.strong("Connection");
                ui.add_space(4.0);

                // Connection status indicator
                let iroh_running = self
                    .service_states
                    .get(&(active, ServiceId::IrohTunnel))
                    .map(|s| matches!(s, crate::types::ServiceState::Running))
                    .unwrap_or(false);

                ui.horizontal(|ui| {
                    let (dot_color, status_text) = if iroh_running {
                        (egui::Color32::from_rgb(80, 200, 120), "Connected")
                    } else {
                        (egui::Color32::from_rgb(158, 158, 158), "Not connected")
                    };
                    let dot = egui::RichText::new("\u{25CF}").color(dot_color);
                    ui.label(dot);
                    ui.label(status_text);
                });

                ui.add_space(8.0);

                // Paste connection ticket or node ID
                ui.label("Paste connection ticket or node ID:");
                ui.label(
                    egui::RichText::new("Get this from the remote machine running your JDC/mint")
                        .weak()
                        .small(),
                );
                ui.add_space(4.0);

                let ticket_text = self.config.slots[active]
                    .iroh_connection_ticket
                    .clone()
                    .or_else(|| self.config.slots[active].iroh_remote_node_id.clone())
                    .unwrap_or_default();
                let mut edit_text = ticket_text;

                let response = ui.add(
                    egui::TextEdit::multiline(&mut edit_text)
                        .hint_text("node ID (64 hex chars / base32) or full ticket")
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );

                if response.changed() {
                    let trimmed = edit_text.trim().to_string();
                    if trimmed.is_empty() {
                        self.config.slots[active].iroh_remote_node_id = None;
                        self.config.slots[active].iroh_connection_ticket = None;
                    } else {
                        // Simple heuristic: bare node ID is <= 64 chars (hex) or ~52 chars (base32)
                        // Tickets are longer and contain relay hints
                        let is_bare_node_id = trimmed.len() <= 64
                            && trimmed.chars().all(|c| c.is_ascii_hexdigit() || c.is_ascii_alphanumeric());
                        if is_bare_node_id {
                            self.config.slots[active].iroh_remote_node_id = Some(trimmed);
                            self.config.slots[active].iroh_connection_ticket = None;
                        } else {
                            // It's a ticket — store the full ticket and extract node_id (first segment)
                            let node_id_part = trimmed.split(&['/', '?', '#'][..])
                                .next()
                                .unwrap_or(&trimmed)
                                .to_string();
                            self.config.slots[active].iroh_remote_node_id = Some(node_id_part);
                            self.config.slots[active].iroh_connection_ticket = Some(trimmed);
                        }
                    }
                    config_changed = true;
                }

                ui.add_space(8.0);

                // Show current remote node ID (resolved)
                if let Some(ref node_id) = self.config.slots[active].iroh_remote_node_id {
                    if !node_id.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Remote node:").small());
                            let display = if node_id.len() > 16 {
                                format!("{}...{}", &node_id[..8], &node_id[node_id.len()-8..])
                            } else {
                                node_id.clone()
                            };
                            ui.label(egui::RichText::new(display).monospace().small());
                        });
                    }
                }

                // Show local node ID so user can share it
                if let Some(ref local_id) = self.iroh_local_node_id {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Your node ID:").small());
                        let display = if local_id.len() > 16 {
                            format!("{}...{}", &local_id[..8], &local_id[local_id.len()-8..])
                        } else {
                            local_id.clone()
                        };
                        if ui.small_button("\u{1F4CB}").on_hover_text("Copy to clipboard").clicked() {
                            ui.output_mut(|o| o.copied_text = local_id.clone());
                        }
                        ui.label(egui::RichText::new(display).monospace().small());
                    });
                }
            });
            ui.add_space(8.0);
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
