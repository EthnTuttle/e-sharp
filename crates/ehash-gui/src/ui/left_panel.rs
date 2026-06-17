use eframe::egui;

use crate::app::EhashGui;
use crate::channels::SlotCommand;
use crate::persistence::config::SlotProfile;
use crate::types::{ServiceId, ServiceState};
use crate::ui::widgets::status_dot;

const TIER_LABELS: &[&str] = &[
    "Foundation",
    "Network",
    "Protocol",
    "Routing",
    "Mining",
    "Hashrate",
];

impl EhashGui {
    pub fn render_left_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("service_panel")
            .default_width(200.0)
            .show(ctx, |ui| {
                ui.heading("Services");
                ui.separator();

                ui.horizontal(|ui| {
                    if ui.button("Start All").clicked() {
                        self.send_command(SlotCommand::StartAll {
                            slot: self.active_slot,
                        });
                    }
                    if ui.button("Stop All").clicked() {
                        self.send_command(SlotCommand::StopAll {
                            slot: self.active_slot,
                        });
                    }
                });

                ui.separator();

                let slot_def = self.config.slots.get(self.active_slot);
                let slot_services: Vec<ServiceId> = match slot_def {
                    Some(s) => match s.profile {
                        SlotProfile::Miner => {
                            let miner_set = ServiceId::miner_services();
                            s.services.iter().filter(|svc| miner_set.contains(svc)).cloned().collect()
                        }
                        SlotProfile::Operator | SlotProfile::Custom => s.services.clone(),
                    },
                    None => ServiceId::ALL.to_vec(),
                };

                let startup_tiers = ServiceId::startup_order();
                for (tier_idx, tier) in startup_tiers.iter().enumerate() {
                    let tier_services: Vec<&ServiceId> = tier
                        .iter()
                        .filter(|s| slot_services.contains(s))
                        .collect();

                    if tier_services.is_empty() {
                        continue;
                    }

                    let label = TIER_LABELS.get(tier_idx).unwrap_or(&"Other");
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!("\u{2500} {} \u{2500}", label))
                            .small()
                            .weak(),
                    );

                    for &service in &tier_services {
                        let state = self
                            .service_states
                            .get(&(self.active_slot, *service))
                            .cloned()
                            .unwrap_or(ServiceState::Stopped);

                        ui.horizontal(|ui| {
                            status_dot(ui, &state);
                            let selected = self.selected_service == Some(*service);
                            if ui
                                .selectable_label(selected, service.display_name())
                                .clicked()
                            {
                                self.selected_service = Some(*service);
                            }
                        });

                        // Show failure hint inline
                        if let ServiceState::Failed(ref msg) = state {
                            ui.horizontal(|ui| {
                                ui.add_space(24.0);
                                ui.label(
                                    egui::RichText::new(msg.as_str())
                                        .small()
                                        .color(egui::Color32::from_rgb(200, 80, 80)),
                                );
                            });
                            if tier_idx > 0 {
                                ui.horizontal(|ui| {
                                    ui.add_space(24.0);
                                    ui.label(
                                        egui::RichText::new("Check that earlier services are running.")
                                            .small()
                                            .italics()
                                            .weak(),
                                    );
                                });
                            }
                        }

                        // Show action buttons for selected service
                        if self.selected_service == Some(*service) {
                            ui.horizontal(|ui| {
                                ui.add_space(24.0);
                                if state.can_start() && ui.small_button("Start").clicked() {
                                    self.send_command(SlotCommand::StartService {
                                        slot: self.active_slot,
                                        service: *service,
                                    });
                                }
                                if state.can_stop() && ui.small_button("Stop").clicked() {
                                    self.send_command(SlotCommand::StopService {
                                        slot: self.active_slot,
                                        service: *service,
                                    });
                                }
                                if matches!(state, ServiceState::Running) {
                                    if ui.small_button("Restart").clicked() {
                                        self.send_command(SlotCommand::StopService {
                                            slot: self.active_slot,
                                            service: *service,
                                        });
                                        self.send_command(SlotCommand::StartService {
                                            slot: self.active_slot,
                                            service: *service,
                                        });
                                    }
                                }
                            });
                        }
                    }
                }
            });
    }
}
