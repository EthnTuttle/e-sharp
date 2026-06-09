use eframe::egui;

use crate::app::EhashGui;
use crate::channels::SlotCommand;
use crate::types::{ServiceId, ServiceState};
use crate::ui::widgets::status_dot;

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

                let services: Vec<ServiceId> = self
                    .config
                    .slots
                    .get(self.active_slot)
                    .map(|s| s.services.clone())
                    .unwrap_or_else(|| ServiceId::ALL.to_vec());

                for service in services {
                    let state = self
                        .service_states
                        .get(&(self.active_slot, service))
                        .cloned()
                        .unwrap_or(ServiceState::Stopped);

                    ui.horizontal(|ui| {
                        status_dot(ui, &state);
                        let selected = self.selected_service == Some(service);
                        if ui
                            .selectable_label(selected, service.display_name())
                            .clicked()
                        {
                            self.selected_service = Some(service);
                        }
                    });

                    // Show action buttons for selected service
                    if self.selected_service == Some(service) {
                        ui.horizontal(|ui| {
                            ui.add_space(20.0);
                            if state.can_start() && ui.small_button("Start").clicked() {
                                self.send_command(SlotCommand::StartService {
                                    slot: self.active_slot,
                                    service,
                                });
                            }
                            if state.can_stop() && ui.small_button("Stop").clicked() {
                                self.send_command(SlotCommand::StopService {
                                    slot: self.active_slot,
                                    service,
                                });
                            }
                        });
                    }
                }
            });
    }
}
