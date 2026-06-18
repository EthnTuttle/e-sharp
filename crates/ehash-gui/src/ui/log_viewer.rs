use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use eframe::egui;

use crate::types::ServiceId;

pub struct LogBuffer {
    lines: HashMap<ServiceId, VecDeque<String>>,
    max_lines: usize,
    pub filter_text: String,
}

impl LogBuffer {
    pub fn new(max_lines: usize) -> Self {
        Self {
            lines: HashMap::new(),
            max_lines,
            filter_text: String::new(),
        }
    }

    pub fn push(&mut self, service: ServiceId, line: String) {
        let buffer = self.lines.entry(service).or_insert_with(VecDeque::new);
        buffer.push_back(line);
        if buffer.len() > self.max_lines {
            buffer.pop_front();
        }
    }

    pub fn get(&self, service: ServiceId) -> Option<&VecDeque<String>> {
        self.lines.get(&service)
    }

    /// Export the current buffer for a service to a file.
    /// Returns the path written to on success.
    pub fn export(&self, service: ServiceId) -> Option<PathBuf> {
        let lines = self.get(service)?;
        if lines.is_empty() {
            return None;
        }

        let dir = std::env::temp_dir();
        let filename = format!("ehash-{}-logs-{}.txt", service.name(), chrono::Utc::now().format("%Y%m%d-%H%M%S"));
        let path = dir.join(filename);

        let content: String = lines.iter().map(|l| format!("{}\n", l)).collect();
        match std::fs::write(&path, &content) {
            Ok(_) => Some(path),
            Err(_) => None,
        }
    }
}

fn colorized_line(line: &str) -> egui::RichText {
    let color = if line.contains("ERROR") {
        egui::Color32::from_rgb(255, 80, 80)
    } else if line.contains("WARN") {
        egui::Color32::from_rgb(255, 200, 60)
    } else if line.contains("DEBUG") {
        egui::Color32::from_rgb(130, 170, 255)
    } else if line.contains("TRACE") {
        egui::Color32::from_rgb(140, 140, 140)
    } else {
        egui::Color32::from_rgb(210, 210, 210)
    };
    egui::RichText::new(line).color(color)
}

pub fn render_log_viewer(ui: &mut egui::Ui, service: ServiceId, buffer: &mut LogBuffer) {
    // Filter input and export button row
    ui.horizontal(|ui| {
        ui.label("Filter:");
        ui.add(
            egui::TextEdit::singleline(&mut buffer.filter_text)
                .hint_text("Search logs (case-insensitive)...")
                .desired_width(300.0),
        );
        if ui.button("Clear").clicked() {
            buffer.filter_text.clear();
        }
        ui.separator();
        if ui.button("Export").clicked() {
            if let Some(path) = buffer.export(service) {
                tracing::info!("Logs exported to: {}", path.display());
            }
        }
    });

    ui.add_space(4.0);

    // Re-read filter after the mutable borrow above
    let filter_lower = buffer.filter_text.to_lowercase();
    let lines = buffer.get(service);

    egui::ScrollArea::vertical()
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);

            if let Some(lines) = lines {
                if filter_lower.is_empty() {
                    for line in lines.iter() {
                        ui.label(colorized_line(line));
                    }
                } else {
                    for line in lines.iter() {
                        if line.to_lowercase().contains(&filter_lower) {
                            ui.label(colorized_line(line));
                        }
                    }
                }
            } else {
                ui.colored_label(
                    egui::Color32::from_rgb(158, 158, 158),
                    "No log output yet. Start the service to see logs.",
                );
            }
        });
}
