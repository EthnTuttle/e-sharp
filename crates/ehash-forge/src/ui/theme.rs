use eframe::egui::{self, Color32};

pub const ERROR: Color32 = Color32::from_rgb(220, 80, 80);
pub const ERROR_SOFT: Color32 = Color32::from_rgb(200, 100, 100);
pub const SUCCESS: Color32 = Color32::from_rgb(80, 200, 80);
pub const WARNING: Color32 = Color32::from_rgb(200, 180, 60);
pub const MUTED: Color32 = Color32::from_rgb(150, 150, 150);

pub fn copy_button(ui: &mut egui::Ui, text: &str) -> bool {
    let clicked = ui.small_button("copy").clicked();
    if clicked {
        ui.ctx().copy_text(text.to_string());
    }
    clicked
}
