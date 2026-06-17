//! Translator view — monitor ehash-translator.service status and logs.

use eframe::egui;

use crate::config::ForgeConfig;
use crate::translator::TranslatorStatus;

/// Render the translator service monitor view.
pub fn render(ui: &mut egui::Ui, status: &TranslatorStatus, config: &ForgeConfig) {
    ui.heading("Translator Monitor");
    ui.add_space(8.0);

    // Display configured HPub
    if config.hpub.is_empty() {
        ui.colored_label(
            egui::Color32::from_rgb(200, 180, 60),
            "Your HPub: (not set — configure in Settings)",
        );
    } else {
        ui.horizontal(|ui| {
            ui.strong("Your HPub:");
            ui.monospace(&config.hpub);
        });
    }
    ui.add_space(8.0);

    // Service status indicator
    ui.horizontal(|ui| {
        let (color, label) = if status.active {
            (egui::Color32::from_rgb(80, 200, 80), "RUNNING")
        } else if status.state == "unknown" {
            (egui::Color32::from_rgb(150, 150, 150), "UNKNOWN")
        } else {
            (egui::Color32::from_rgb(200, 80, 80), "STOPPED")
        };

        let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(12.0, 12.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 6.0, color);

        ui.strong(label);
        ui.label(format!("({})", status.state));
    });

    ui.add_space(8.0);

    // Share count
    if let Some(count) = status.share_count {
        ui.label(format!("Shares submitted: {}", count));
        ui.add_space(4.0);
    }

    // Error display
    if let Some(ref err) = status.error {
        ui.colored_label(egui::Color32::from_rgb(220, 100, 80), format!("Error: {}", err));
        ui.add_space(8.0);
    }

    ui.separator();
    ui.add_space(4.0);

    // Recent logs
    ui.strong("Recent Logs");
    ui.add_space(4.0);

    if status.recent_logs.is_empty() {
        ui.label("No log output available.");
    } else {
        egui::ScrollArea::vertical()
            .max_height(400.0)
            .show(ui, |ui| {
                for line in &status.recent_logs {
                    ui.monospace(line);
                }
            });
    }
}
