use eframe::egui::{self, Color32};

use crate::app::EhashGui;
use crate::ui::widgets::tranche_slider;

/// Configuration for a single difficulty tranche.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TrancheConfig {
    pub name: String,
    pub difficulty_min: u64,
    pub difficulty_max: u64,
    pub payout_multiplier: f64,
    #[serde(with = "color32_serde")]
    pub color: Color32,
}

impl TrancheConfig {
    pub fn difficulty_range_display(&self) -> String {
        format!("2^{} - 2^{}", self.difficulty_min, self.difficulty_max)
    }
}

/// Serialization helper for Color32
mod color32_serde {
    use eframe::egui::Color32;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Rgba {
        r: u8,
        g: u8,
        b: u8,
        a: u8,
    }

    pub fn serialize<S: Serializer>(color: &Color32, s: S) -> Result<S::Ok, S::Error> {
        Rgba {
            r: color.r(),
            g: color.g(),
            b: color.b(),
            a: color.a(),
        }
        .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Color32, D::Error> {
        let rgba = Rgba::deserialize(d)?;
        Ok(Color32::from_rgba_premultiplied(rgba.r, rgba.g, rgba.b, rgba.a))
    }
}

/// Wizard step during first-time tranche setup.
#[derive(Debug, Clone, PartialEq)]
pub enum WizardStep {
    ChooseTemplate,
    AdjustBoundaries,
    Confirm,
}

/// UI mode for the tranche configuration panel.
#[derive(Debug, Clone, PartialEq)]
pub enum TrancheMode {
    Table,
    Wizard(WizardStep),
}

/// Holds mutable UI state for tranche configuration editing.
pub struct TrancheState {
    pub mode: TrancheMode,
    pub tranches: Vec<TrancheConfig>,
    pub selected_row: Option<usize>,
    /// Scratch thresholds used by the slider (boundaries between tranches).
    pub thresholds: Vec<u64>,
    /// Whether the user has ever saved a tranche config.
    pub has_saved_config: bool,
}

impl Default for TrancheState {
    fn default() -> Self {
        Self {
            mode: TrancheMode::Wizard(WizardStep::ChooseTemplate),
            tranches: Vec::new(),
            selected_row: None,
            thresholds: Vec::new(),
            has_saved_config: false,
        }
    }
}

impl TrancheState {
    /// Initialize from a persisted config. If tranches exist, show table mode.
    pub fn from_config(tranches: Vec<TrancheConfig>) -> Self {
        if tranches.is_empty() {
            Self::default()
        } else {
            let thresholds = Self::extract_thresholds(&tranches);
            Self {
                mode: TrancheMode::Table,
                tranches,
                selected_row: None,
                thresholds,
                has_saved_config: true,
            }
        }
    }

    /// Extract boundary thresholds from tranche configs.
    /// Each interior boundary is the max of one tranche / min of the next.
    fn extract_thresholds(tranches: &[TrancheConfig]) -> Vec<u64> {
        if tranches.len() <= 1 {
            return Vec::new();
        }
        tranches.windows(2).map(|w| w[0].difficulty_max).collect()
    }

    /// Rebuild tranche configs from the current thresholds, preserving names/colors.
    pub fn rebuild_from_thresholds(&mut self) {
        let num_tranches = self.thresholds.len() + 1;
        // Ensure we have enough tranche entries
        while self.tranches.len() < num_tranches {
            let idx = self.tranches.len();
            self.tranches.push(TrancheConfig {
                name: format!("Tranche {}", idx + 1),
                difficulty_min: 10,
                difficulty_max: 50,
                payout_multiplier: 1.0,
                color: default_tranche_colors()[idx % default_tranche_colors().len()],
            });
        }
        self.tranches.truncate(num_tranches);

        // Update boundaries
        let min_diff = *tranche_slider::DIFFICULTY_RANGE.start();
        let max_diff = *tranche_slider::DIFFICULTY_RANGE.end();

        for (i, tranche) in self.tranches.iter_mut().enumerate() {
            tranche.difficulty_min = if i == 0 {
                min_diff
            } else {
                self.thresholds[i - 1]
            };
            tranche.difficulty_max = if i == num_tranches - 1 {
                max_diff
            } else {
                self.thresholds[i]
            };
        }
    }
}

/// Apply a preset template, returning thresholds and tranche configs.
pub fn apply_template(template: &str) -> (Vec<u64>, Vec<TrancheConfig>) {
    let colors = default_tranche_colors();
    match template {
        "standard_4" => {
            let thresholds = vec![20, 30, 40];
            let configs = vec![
                TrancheConfig {
                    name: "Easy".into(),
                    difficulty_min: 10,
                    difficulty_max: 20,
                    payout_multiplier: 1.0,
                    color: colors[0],
                },
                TrancheConfig {
                    name: "Medium".into(),
                    difficulty_min: 20,
                    difficulty_max: 30,
                    payout_multiplier: 4.0,
                    color: colors[1],
                },
                TrancheConfig {
                    name: "Hard".into(),
                    difficulty_min: 30,
                    difficulty_max: 40,
                    payout_multiplier: 16.0,
                    color: colors[2],
                },
                TrancheConfig {
                    name: "Expert".into(),
                    difficulty_min: 40,
                    difficulty_max: 50,
                    payout_multiplier: 64.0,
                    color: colors[3],
                },
            ];
            (thresholds, configs)
        }
        "high_diff" => {
            let thresholds = vec![15, 25, 40];
            let configs = vec![
                TrancheConfig {
                    name: "Low 1".into(),
                    difficulty_min: 10,
                    difficulty_max: 15,
                    payout_multiplier: 1.0,
                    color: colors[0],
                },
                TrancheConfig {
                    name: "Low 2".into(),
                    difficulty_min: 15,
                    difficulty_max: 25,
                    payout_multiplier: 2.0,
                    color: colors[1],
                },
                TrancheConfig {
                    name: "High 1".into(),
                    difficulty_min: 25,
                    difficulty_max: 40,
                    payout_multiplier: 32.0,
                    color: colors[2],
                },
                TrancheConfig {
                    name: "High 2".into(),
                    difficulty_min: 40,
                    difficulty_max: 50,
                    payout_multiplier: 128.0,
                    color: colors[3],
                },
            ];
            (thresholds, configs)
        }
        _ => (vec![30], vec![
            TrancheConfig {
                name: "Lower".into(),
                difficulty_min: 10,
                difficulty_max: 30,
                payout_multiplier: 1.0,
                color: colors[0],
            },
            TrancheConfig {
                name: "Upper".into(),
                difficulty_min: 30,
                difficulty_max: 50,
                payout_multiplier: 8.0,
                color: colors[1],
            },
        ]),
    }
}

fn default_tranche_colors() -> Vec<Color32> {
    vec![
        Color32::from_rgb(66, 133, 244),   // blue
        Color32::from_rgb(52, 168, 83),    // green
        Color32::from_rgb(251, 188, 4),    // yellow/amber
        Color32::from_rgb(234, 67, 53),    // red
        Color32::from_rgb(154, 100, 232),  // purple
        Color32::from_rgb(255, 112, 67),   // orange
    ]
}

impl EhashGui {
    pub fn render_tranche_panel(&mut self, ui: &mut egui::Ui) {
        match self.tranche_state.mode.clone() {
            TrancheMode::Table => self.render_tranche_table(ui),
            TrancheMode::Wizard(step) => self.render_tranche_wizard(ui, step),
        }
    }

    fn render_tranche_table(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Tranche Configuration");
            if ui.button("+ Add Tranche").clicked() {
                self.add_tranche();
            }
            if self.tranche_state.tranches.len() > 1 {
                if ui.button("- Remove Last").clicked() {
                    self.remove_last_tranche();
                }
            }
            if ui.button("Reset (Wizard)").clicked() {
                self.tranche_state.mode = TrancheMode::Wizard(WizardStep::ChooseTemplate);
            }
        });

        ui.add_space(8.0);

        // Multi-thumb slider for adjusting all boundaries at once
        if !self.tranche_state.thresholds.is_empty() {
            ui.label("Drag thresholds to adjust tranche boundaries:");
            let colors: Vec<Color32> = self
                .tranche_state
                .tranches
                .iter()
                .map(|t| t.color)
                .collect();
            let slider_response = tranche_slider::tranche_slider(
                ui,
                &mut self.tranche_state.thresholds,
                &colors,
            );
            if slider_response.changed() || slider_response.dragged() {
                self.tranche_state.rebuild_from_thresholds();
            }
        }

        ui.add_space(8.0);

        // Table grid
        egui::Grid::new("tranche_config_grid")
            .striped(true)
            .num_columns(5)
            .min_col_width(60.0)
            .show(ui, |ui| {
                ui.strong("Name");
                ui.strong("Difficulty Min");
                ui.strong("Difficulty Max");
                ui.strong("Payout Mult.");
                ui.strong("Color");
                ui.end_row();

                let num_tranches = self.tranche_state.tranches.len();
                for i in 0..num_tranches {
                    let is_selected = self.tranche_state.selected_row == Some(i);
                    let tranche = &self.tranche_state.tranches[i];

                    // Row highlight on selection
                    let label_response = ui.selectable_label(is_selected, &tranche.name);
                    if label_response.clicked() {
                        self.tranche_state.selected_row = Some(i);
                    }

                    // DragValue for precise difficulty min
                    let mut diff_min = self.tranche_state.tranches[i].difficulty_min;
                    ui.add(
                        egui::DragValue::new(&mut diff_min)
                            .range(*tranche_slider::DIFFICULTY_RANGE.start()..=*tranche_slider::DIFFICULTY_RANGE.end())
                            .prefix("2^")
                            .speed(0.2),
                    );
                    if diff_min != self.tranche_state.tranches[i].difficulty_min {
                        self.tranche_state.tranches[i].difficulty_min = diff_min;
                        self.sync_thresholds_from_tranches();
                    }

                    // DragValue for precise difficulty max
                    let mut diff_max = self.tranche_state.tranches[i].difficulty_max;
                    ui.add(
                        egui::DragValue::new(&mut diff_max)
                            .range(*tranche_slider::DIFFICULTY_RANGE.start()..=*tranche_slider::DIFFICULTY_RANGE.end())
                            .prefix("2^")
                            .speed(0.2),
                    );
                    if diff_max != self.tranche_state.tranches[i].difficulty_max {
                        self.tranche_state.tranches[i].difficulty_max = diff_max;
                        self.sync_thresholds_from_tranches();
                    }

                    // Payout multiplier
                    let mut mult = self.tranche_state.tranches[i].payout_multiplier;
                    ui.add(
                        egui::DragValue::new(&mut mult)
                            .range(0.1..=1000.0)
                            .suffix("x")
                            .speed(0.5),
                    );
                    self.tranche_state.tranches[i].payout_multiplier = mult;

                    // Color swatch
                    let color = self.tranche_state.tranches[i].color;
                    let (swatch_rect, _) =
                        ui.allocate_exact_size(egui::vec2(20.0, 16.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(swatch_rect, 2.0, color);

                    ui.end_row();
                }
            });

        // Selected row editing
        if let Some(idx) = self.tranche_state.selected_row {
            if idx < self.tranche_state.tranches.len() {
                ui.separator();
                ui.label("Edit selected tranche:");
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.tranche_state.tranches[idx].name);
                });
            }
        }
    }

    fn render_tranche_wizard(&mut self, ui: &mut egui::Ui, step: WizardStep) {
        ui.heading("Tranche Setup Wizard");
        ui.add_space(4.0);

        // Step indicator
        ui.horizontal(|ui| {
            let steps = ["1. Template", "2. Adjust", "3. Confirm"];
            for (i, label) in steps.iter().enumerate() {
                let current = match &step {
                    WizardStep::ChooseTemplate => 0,
                    WizardStep::AdjustBoundaries => 1,
                    WizardStep::Confirm => 2,
                };
                if i == current {
                    ui.strong(*label);
                } else {
                    ui.label(*label);
                }
                if i < steps.len() - 1 {
                    ui.label(">");
                }
            }
        });

        ui.separator();

        match step {
            WizardStep::ChooseTemplate => {
                ui.label("Choose a starting template for your tranche configuration:");
                ui.add_space(8.0);

                if ui.button("Standard 4-tier (evenly spaced)").clicked() {
                    let (thresholds, configs) = apply_template("standard_4");
                    self.tranche_state.thresholds = thresholds;
                    self.tranche_state.tranches = configs;
                    self.tranche_state.mode =
                        TrancheMode::Wizard(WizardStep::AdjustBoundaries);
                }

                ui.add_space(4.0);

                if ui.button("High-difficulty Focus (2 low, 2 high)").clicked() {
                    let (thresholds, configs) = apply_template("high_diff");
                    self.tranche_state.thresholds = thresholds;
                    self.tranche_state.tranches = configs;
                    self.tranche_state.mode =
                        TrancheMode::Wizard(WizardStep::AdjustBoundaries);
                }

                ui.add_space(4.0);

                if ui.button("Simple 2-tier").clicked() {
                    let (thresholds, configs) = apply_template("simple");
                    self.tranche_state.thresholds = thresholds;
                    self.tranche_state.tranches = configs;
                    self.tranche_state.mode =
                        TrancheMode::Wizard(WizardStep::AdjustBoundaries);
                }
            }
            WizardStep::AdjustBoundaries => {
                ui.label(
                    "Drag the thresholds to fine-tune the boundaries between difficulty tranches:",
                );
                ui.add_space(8.0);

                let colors: Vec<Color32> = self
                    .tranche_state
                    .tranches
                    .iter()
                    .map(|t| t.color)
                    .collect();
                let slider_resp = tranche_slider::tranche_slider(
                    ui,
                    &mut self.tranche_state.thresholds,
                    &colors,
                );
                if slider_resp.changed() || slider_resp.dragged() {
                    self.tranche_state.rebuild_from_thresholds();
                }

                ui.add_space(8.0);

                // Show current tranche summary
                for tranche in &self.tranche_state.tranches {
                    ui.horizontal(|ui| {
                        let (swatch_rect, _) =
                            ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                        ui.painter().rect_filled(swatch_rect, 2.0, tranche.color);
                        ui.label(format!(
                            "{}: {} ({}x payout)",
                            tranche.name,
                            tranche.difficulty_range_display(),
                            tranche.payout_multiplier,
                        ));
                    });
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("<< Back").clicked() {
                        self.tranche_state.mode =
                            TrancheMode::Wizard(WizardStep::ChooseTemplate);
                    }
                    if ui.button("Next >>").clicked() {
                        self.tranche_state.mode = TrancheMode::Wizard(WizardStep::Confirm);
                    }
                });
            }
            WizardStep::Confirm => {
                ui.label("Review your tranche configuration:");
                ui.add_space(8.0);

                egui::Grid::new("wizard_confirm_grid")
                    .striped(true)
                    .num_columns(4)
                    .show(ui, |ui| {
                        ui.strong("Name");
                        ui.strong("Difficulty Range");
                        ui.strong("Payout Multiplier");
                        ui.strong("Color");
                        ui.end_row();

                        for tranche in &self.tranche_state.tranches {
                            ui.label(&tranche.name);
                            ui.label(tranche.difficulty_range_display());
                            ui.label(format!("{}x", tranche.payout_multiplier));
                            let (swatch_rect, _) = ui
                                .allocate_exact_size(egui::vec2(16.0, 12.0), egui::Sense::hover());
                            ui.painter().rect_filled(swatch_rect, 2.0, tranche.color);
                            ui.end_row();
                        }
                    });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("<< Back").clicked() {
                        self.tranche_state.mode =
                            TrancheMode::Wizard(WizardStep::AdjustBoundaries);
                    }
                    if ui.button("Confirm & Save").clicked() {
                        self.tranche_state.has_saved_config = true;
                        self.tranche_state.mode = TrancheMode::Table;
                        // TODO: persist to config via Persistence
                    }
                });
            }
        }
    }

    fn add_tranche(&mut self) {
        let colors = default_tranche_colors();
        let n = self.tranche_state.tranches.len();
        let last_max = self
            .tranche_state
            .tranches
            .last()
            .map(|t| t.difficulty_max)
            .unwrap_or(10);

        // New tranche splits the last one
        let new_boundary = ((last_max + *tranche_slider::DIFFICULTY_RANGE.end()) / 2)
            .min(*tranche_slider::DIFFICULTY_RANGE.end() - 1);

        // Shrink last tranche and add new one after it
        if let Some(last) = self.tranche_state.tranches.last_mut() {
            last.difficulty_max = new_boundary;
        }

        self.tranche_state.tranches.push(TrancheConfig {
            name: format!("Tranche {}", n + 1),
            difficulty_min: new_boundary,
            difficulty_max: *tranche_slider::DIFFICULTY_RANGE.end(),
            payout_multiplier: 2.0_f64.powi(n as i32),
            color: colors[n % colors.len()],
        });

        self.tranche_state.thresholds.push(new_boundary);
    }

    fn remove_last_tranche(&mut self) {
        if self.tranche_state.tranches.len() > 1 {
            self.tranche_state.tranches.pop();
            self.tranche_state.thresholds.pop();

            // Extend the new last tranche to the max
            if let Some(last) = self.tranche_state.tranches.last_mut() {
                last.difficulty_max = *tranche_slider::DIFFICULTY_RANGE.end();
            }
        }
    }

    /// Sync internal thresholds vec from the tranche configs (after DragValue edits).
    fn sync_thresholds_from_tranches(&mut self) {
        self.tranche_state.thresholds = self
            .tranche_state
            .tranches
            .windows(2)
            .map(|w| w[0].difficulty_max)
            .collect();
    }
}
