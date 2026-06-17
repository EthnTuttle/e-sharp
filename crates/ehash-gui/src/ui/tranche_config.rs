use eframe::egui::{self, Color32};

use crate::app::EhashGui;

/// Colors for tranche tiers, ordered by index.
const TRANCHE_COLORS: &[Color32] = &[
    Color32::from_rgb(66, 133, 244),  // blue - T0
    Color32::from_rgb(52, 168, 83),   // green - T1
    Color32::from_rgb(251, 188, 4),   // amber - T2
    Color32::from_rgb(234, 67, 53),   // red - T3
    Color32::from_rgb(154, 100, 232), // purple - T4
    Color32::from_rgb(255, 112, 67),  // orange - T5
];

fn color_for_index(idx: usize) -> Color32 {
    TRANCHE_COLORS[idx % TRANCHE_COLORS.len()]
}

impl EhashGui {
    pub fn render_tranches_view(&mut self, ui: &mut egui::Ui) {
        let tranche_config = self.wallet_state.tranche_config.clone();

        match tranche_config {
            None => {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.heading("No tranche configuration loaded");
                    ui.add_space(8.0);
                    ui.label(
                        "Connect to a mint to view tranches.",
                    );
                });
            }
            Some(config) => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // Summary header
                    ui.heading(format!(
                        "{} tranches configured, melting window: {} blocks",
                        config.tranches.len(),
                        config.melting_expiry_blocks,
                    ));
                    ui.add_space(12.0);

                    // Tranche table
                    egui::Grid::new("tranches_config_grid")
                        .striped(true)
                        .num_columns(5)
                        .min_col_width(60.0)
                        .spacing([16.0, 6.0])
                        .show(ui, |ui| {
                            ui.strong("Index");
                            ui.strong("Tier");
                            ui.strong("Difficulty");
                            ui.strong("Payout");
                            ui.strong("");
                            ui.end_row();

                            for tranche in &config.tranches {
                                // Index column
                                ui.label(format!("T{}", tranche.index));

                                // Tier label
                                ui.label(&tranche.tier_label);

                                // Difficulty range
                                ui.label(format!(
                                    "2^{} \u{2192} 2^{}",
                                    tranche.difficulty_min, tranche.difficulty_max
                                ));

                                // Payout multiplier
                                ui.label(format!("{}x", tranche.payout_multiplier));

                                // Color bar proportional to difficulty range width
                                let range_width = tranche
                                    .difficulty_max
                                    .saturating_sub(tranche.difficulty_min)
                                    as f32;
                                let max_range = 50.0_f32; // normalization ceiling
                                let bar_fraction =
                                    (range_width / max_range).clamp(0.05, 1.0);
                                let bar_max_width = 120.0;
                                let bar_width = bar_max_width * bar_fraction;

                                let color = color_for_index(tranche.index);
                                let (bar_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(bar_width, 14.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(bar_rect, 3.0, color);

                                ui.end_row();
                            }
                        });

                    // Explanatory text
                    ui.add_space(16.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.label(
                        "Tranches partition mining shares by difficulty. \
                         Higher-difficulty tranches earn larger payout multipliers \
                         but are found less frequently.",
                    );
                });
            }
        }
    }
}
