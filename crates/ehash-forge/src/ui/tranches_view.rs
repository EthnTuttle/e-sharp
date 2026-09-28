//! Tranches view — display of tranche configuration and economics from the mint.

use eframe::egui::{self, Color32};

use refiner_fire::{tier_color, Tier};

use crate::ui::theme;
use crate::wallet_task::{KeysetLifecycle, WalletState};

/// Render the tranches configuration view.
pub fn render(ui: &mut egui::Ui, wallet_state: &WalletState) {
    ui.heading("Tranche Configuration");
    ui.add_space(8.0);

    if wallet_state.loading {
        ui.spinner();
        ui.label("Loading tranche config...");
        return;
    }

    match &wallet_state.tranche_config {
        Some(config) => {
            // Global parameters section
            theme::card_frame().show(ui, |ui| {
                ui.strong("Pool Economics");
                ui.add_space(4.0);
                egui::Grid::new("global_params")
                    .num_columns(2)
                    .spacing([24.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("Melt window:");
                        ui.label(format!(
                            "{} blocks (~{} days)",
                            config.melting_expiry_blocks,
                            config.melting_expiry_blocks * 10 / 1440
                        ));
                        ui.end_row();

                        ui.label("Coinbase maturity:");
                        ui.label(format!("{} blocks", config.coinbase_maturity_blocks));
                        ui.end_row();

                        ui.label("Mint fee:");
                        ui.label(format!("{}%", config.mint_fee_percent));
                        ui.end_row();

                        ui.label("Minimum melt:");
                        ui.label(format!("{} sats", config.min_melt_sats));
                        ui.end_row();
                    });
            });

            ui.add_space(12.0);

            // Tranche table
            egui::Grid::new("tranches_grid")
                .num_columns(10)
                .spacing([12.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    ui.strong("");
                    ui.strong("Tier");
                    ui.strong("Difficulty");
                    ui.strong("Share %");
                    ui.strong("Multiplier");
                    ui.strong("Base Reward");
                    ui.strong("Weight");
                    ui.strong("Unit");
                    ui.strong("Balance");
                    ui.strong("Keysets");
                    ui.end_row();

                    for tranche in &config.tranches {
                        let tier = tier_from_index(tranche.index);
                        let palette = tier_color(tier);

                        // Colored tier dot
                        let (rect, _) = ui.allocate_exact_size(
                            egui::Vec2::new(12.0, 12.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().circle_filled(rect.center(), 5.0, palette.base);

                        // Tier name
                        ui.colored_label(palette.base, &tranche.tier_label);

                        // Difficulty range (powers of 2)
                        ui.label(format!(
                            "2^{} – 2^{}",
                            tranche.difficulty_min, tranche.difficulty_max
                        ));

                        // Share of difficulty space
                        ui.label(format!("{:.1}%", tranche.range_fraction * 100.0));

                        // Payout multiplier
                        ui.colored_label(
                            multiplier_color(tranche.payout_multiplier),
                            format!("{}x", tranche.payout_multiplier),
                        );

                        // Base reward in ehash
                        ui.label(format!("{}", tranche.base_reward));

                        // Weight
                        ui.label(format!("{}", tranche.weight));

                        // Unit, the wallet's balance in it, and the
                        // lifecycle state of the keysets holding it
                        ui.monospace(&tranche.unit);
                        let balance = wallet_state
                            .unit_balances
                            .iter()
                            .find(|u| u.unit == tranche.unit)
                            .map(|u| u.total)
                            .unwrap_or(0);
                        ui.label(format!("{}", balance));
                        ui.label(keyset_states(wallet_state, &tranche.unit));

                        ui.end_row();
                    }
                });

            // Legacy (pre-tranche-unit) balance: melt-only
            if let Some(legacy) = wallet_state
                .unit_balances
                .iter()
                .find(|u| u.unit == ehash_cli::units::LEGACY_UNIT && u.total > 0)
            {
                ui.add_space(8.0);
                ui.label(format!(
                    "Legacy unit ehash: {} ({}); melt only",
                    legacy.total,
                    keyset_states(wallet_state, &legacy.unit)
                ));
            }

            // Visual difficulty distribution bar
            ui.add_space(16.0);
            ui.strong("Difficulty Distribution");
            ui.add_space(4.0);
            render_distribution_bar(ui, config);
        }
        None => {
            ui.colored_label(theme::WARNING, "Could not fetch tranche configuration from mint.");
            ui.label("Ensure the mint is reachable and try again.");
        }
    }
}

/// Lifecycle states of the wallet's keysets in `unit`, with their balance,
/// e.g. "Active 8, Melting 4".
fn keyset_states(wallet_state: &WalletState, unit: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (state, name) in [
        (KeysetLifecycle::Active, "Active"),
        (KeysetLifecycle::Calculating, "Calculating"),
        (KeysetLifecycle::Melting, "Melting"),
        (KeysetLifecycle::Expired, "Expired"),
    ] {
        let keysets: Vec<_> = wallet_state
            .keysets
            .iter()
            .filter(|k| k.unit == unit && k.lifecycle == state)
            .collect();
        if keysets.is_empty() {
            continue;
        }
        let balance: u64 = keysets.iter().map(|k| k.balance).sum();
        parts.push(format!("{} {}", name, balance));
    }
    if parts.is_empty() {
        "-".to_string()
    } else {
        parts.join(", ")
    }
}

fn render_distribution_bar(ui: &mut egui::Ui, config: &crate::wallet_task::TrancheConfig) {
    let available_width = ui.available_width().min(600.0);
    let bar_height = 24.0;
    let (rect, _) = ui.allocate_exact_size(
        egui::Vec2::new(available_width, bar_height),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 3.0, Color32::from_rgb(20, 18, 15));

    let mut x = rect.left();
    for tranche in &config.tranches {
        let width = (tranche.range_fraction as f32) * rect.width();
        if width < 1.0 {
            x += width;
            continue;
        }
        let tier = tier_from_index(tranche.index);
        let palette = tier_color(tier);
        let segment = egui::Rect::from_min_size(
            egui::Pos2::new(x, rect.top()),
            egui::Vec2::new(width, bar_height),
        );
        painter.rect_filled(segment, 0.0, palette.base);
        x += width;
    }

    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, theme::BORDER_SUBTLE),
        egui::StrokeKind::Outside,
    );
}

fn multiplier_color(mult: f64) -> Color32 {
    if mult >= 8.0 {
        Color32::from_rgb(255, 140, 0)
    } else if mult >= 4.0 {
        Color32::from_rgb(255, 215, 0)
    } else if mult >= 2.0 {
        Color32::from_rgb(200, 210, 225)
    } else {
        Color32::from_rgb(180, 175, 168)
    }
}

fn tier_from_index(index: usize) -> Tier {
    match index {
        0 => Tier::Iron,
        1 => Tier::Bronze,
        2 => Tier::Silver,
        3 => Tier::Gold,
        4 => Tier::Platinum,
        5 => Tier::Ruby,
        _ => Tier::Firstfruit,
    }
}
