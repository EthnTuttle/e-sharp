use eframe::egui;

use crate::app::EhashGui;
use crate::channels::Command;
use crate::types::{ServiceId, ServiceState};
use crate::ui::widgets::{status_dot, status_dot_raw};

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

                // Remote host health line (only when a remote host is configured).
                if self.config.has_remote_services() {
                    let host = self
                        .remote_host_name
                        .as_deref()
                        .or(self.config.remote_host.as_deref())
                        .unwrap_or("remote");
                    let (color, txt) = match self.remote_host_reachable {
                        Some(true) => (
                            egui::Color32::from_rgb(80, 200, 120),
                            format!("{host} online"),
                        ),
                        Some(false) => (
                            egui::Color32::from_rgb(244, 67, 54),
                            format!("{host} OFFLINE"),
                        ),
                        None => (
                            egui::Color32::from_rgb(158, 158, 158),
                            format!("{host} \u{2026}"),
                        ),
                    };
                    ui.horizontal(|ui| {
                        status_dot_raw(ui, color);
                        ui.colored_label(color, egui::RichText::new(txt).small());
                    });
                    ui.separator();
                }

                ui.horizontal(|ui| {
                    if ui.button("Start All").clicked() {
                        self.send_command(Command::StartAll);
                    }
                    if ui.button("Stop All").clicked() {
                        self.send_command(Command::StopAll);
                    }
                });

                ui.separator();

                let startup_tiers = ServiceId::startup_order();
                for (tier_idx, tier) in startup_tiers.iter().enumerate() {
                    let tier_services: Vec<&ServiceId> = tier
                        .iter()
                        .filter(|s| self.config.is_enabled(**s))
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
                            .get(service)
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
                            // Ambient location badge: remote services get a host
                            // chip, local services a faint "local" label.
                            if let Some(host) = self.config.service_location(*service) {
                                ui.label(
                                    egui::RichText::new(host)
                                        .small()
                                        .color(egui::Color32::from_rgb(100, 180, 255)),
                                )
                                .on_hover_text("Managed on remote host via SSH");
                            } else {
                                ui.label(egui::RichText::new("local").small().weak());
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
                            if msg.contains("no wallet configured") {
                                ui.horizontal(|ui| {
                                    ui.add_space(24.0);
                                    if ui.small_button("Run Setup Wizard").clicked() {
                                        self.setup_wizard = Some(
                                            crate::ui::setup_wizard::SetupWizard::new(
                                                crate::supervisor::systemd::UnitFileState::NotFound,
                                                crate::supervisor::systemd::UnitFileState::NotFound,
                                            ),
                                        );
                                    }
                                });
                            } else if tier_idx > 0 {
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
                                    self.send_command(Command::StartService(*service));
                                }
                                if state.can_stop() && ui.small_button("Stop").clicked() {
                                    self.send_command(Command::StopService(*service));
                                }
                                if matches!(state, ServiceState::Running) {
                                    if ui.small_button("Restart").clicked() {
                                        self.send_command(Command::RestartService(*service));
                                    }
                                }
                            });
                        }
                    }
                }
            });
    }
}
