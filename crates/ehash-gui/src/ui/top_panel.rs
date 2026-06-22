use eframe::egui;

use crate::app::{ActiveView, EhashGui};
use crate::types::{ServiceId, ServiceState};
use crate::ui::setup_wizard::SetupWizard;

impl EhashGui {
    pub fn render_top_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Hashboard");
                ui.separator();

                if ui
                    .selectable_label(self.active_view == ActiveView::Stack, "Stack")
                    .clicked()
                {
                    self.active_view = ActiveView::Stack;
                }
                if ui
                    .selectable_label(self.active_view == ActiveView::Lightning, "Lightning")
                    .clicked()
                {
                    self.active_view = ActiveView::Lightning;
                }
                if ui
                    .selectable_label(self.active_view == ActiveView::Connections, "Connections")
                    .clicked()
                {
                    self.active_view = ActiveView::Connections;
                }

                // Right-aligned buttons
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .selectable_label(self.show_config, "\u{2699} Config")
                        .clicked()
                    {
                        self.show_config = !self.show_config;
                    }

                    let mint_running = matches!(
                        self.service_states.get(&ServiceId::EhashMint),
                        Some(ServiceState::Running)
                    );
                    if !mint_running && self.setup_wizard.is_none() {
                        if ui.button("Setup Wizard").clicked() {
                            self.setup_wizard = Some(SetupWizard::new(
                                crate::supervisor::systemd::UnitFileState::NotFound,
                                crate::supervisor::systemd::UnitFileState::NotFound,
                            ));
                        }
                    }

                    let jdc_running = matches!(
                        self.service_states.get(&ServiceId::Jdc),
                        Some(ServiceState::Running)
                    );
                    if mint_running && !jdc_running && self.setup_wizard.is_none() {
                        if ui.button("Setup JDC").clicked() {
                            let mut wizard = SetupWizard::new(
                                crate::supervisor::systemd::UnitFileState::Enabled,
                                crate::supervisor::systemd::UnitFileState::NotFound,
                            );
                            wizard.role = Some(crate::ui::setup_wizard::Role::Operator);
                            wizard.step = crate::ui::setup_wizard::WizardStep::Config;
                            // Pre-populate from NodeInfo if available
                            if let Some(ref info) = self.wallet_state.node_info {
                                wizard.sv2_listen_host = "127.0.0.1".to_string();
                                wizard.sv2_listen_port = info.sv2_port.to_string();
                                wizard.sv2_authority_public_key = info.authority_pubkey.clone();
                            }
                            self.setup_wizard = Some(wizard);
                        }
                    }

                    let translator_running = matches!(
                        self.service_states.get(&ServiceId::Translator),
                        Some(ServiceState::Running)
                    );
                    if !translator_running && self.setup_wizard.is_none() {
                        if ui.button("Setup Translator").clicked() {
                            let mut wizard = SetupWizard::new(
                                crate::supervisor::systemd::UnitFileState::Enabled,
                                crate::supervisor::systemd::UnitFileState::NotFound,
                            );
                            wizard.role = Some(crate::ui::setup_wizard::Role::Miner);
                            wizard.step = crate::ui::setup_wizard::WizardStep::Binaries;
                            // Pre-populate JDC pubkey from NodeInfo if local JDC is running
                            if jdc_running {
                                if let Some(ref info) = self.wallet_state.node_info {
                                    wizard.miner_jdc_authority_pubkey = info.authority_pubkey.clone();
                                    wizard.miner_jdc_port = info.sv2_port.to_string();
                                    wizard.miner_upstream_selection = 0;
                                }
                            }
                            // Trigger binary discovery
                            wizard.translator_binary = crate::ui::setup_wizard::AsyncStatus::InProgress;
                            wizard.tunnel_binary = crate::ui::setup_wizard::AsyncStatus::InProgress;
                            wizard.mint_binary = crate::ui::setup_wizard::AsyncStatus::InProgress;
                            wizard.actions.push(
                                crate::ui::setup_wizard::WizardAction::DiscoverBinaries(vec![
                                    "ehash-mint".to_string(),
                                    "ehash-translator".to_string(),
                                    "iroh-tunnel".to_string(),
                                ]),
                            );
                            self.setup_wizard = Some(wizard);
                        }
                    }
                });
            });
        });
    }
}
