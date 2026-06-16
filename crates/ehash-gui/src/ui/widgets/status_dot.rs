use eframe::egui;

use crate::types::ServiceState;

pub fn status_dot(ui: &mut egui::Ui, state: &ServiceState) {
    let color = match state {
        ServiceState::Running => egui::Color32::from_rgb(76, 175, 80),     // green
        ServiceState::Building => egui::Color32::from_rgb(33, 150, 243),  // blue
        ServiceState::Starting | ServiceState::Stopping => {
            egui::Color32::from_rgb(255, 193, 7) // amber
        }
        ServiceState::Stopped => egui::Color32::from_rgb(158, 158, 158),   // grey
        ServiceState::Failed(_) => egui::Color32::from_rgb(244, 67, 54),   // red
    };

    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 5.0, color);
}
