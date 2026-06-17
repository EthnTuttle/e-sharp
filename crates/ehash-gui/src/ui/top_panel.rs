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
                    .selectable_label(matches!(self.active_view, ActiveView::Stack), "Stack")
                    .clicked()
                {
                    self.active_view = ActiveView::Stack;
                }

                if ui
                    .selectable_label(matches!(self.active_view, ActiveView::Mining), "Mining")
                    .clicked()
                {
                    self.active_view = ActiveView::Mining;
                }

                if ui
                    .selectable_label(matches!(self.active_view, ActiveView::Forge), "Forge")
                    .clicked()
                {
                    self.active_view = ActiveView::Forge;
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
                });
            });
        });
    }
}
