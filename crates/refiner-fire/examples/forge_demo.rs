use eframe::egui;
use refiner_fire::*;

fn mock_snapshot() -> WalletSnapshot {
    WalletSnapshot {
        total_balance: 14_750,
        previous_balance: Some(14_200),
        loading: false,
        keysets: vec![
            KeysetState {
                keyset_id: "ks_active_001".to_string(),
                phase: KeysetPhase::Active,
                balance: 3200,
                tranche: TrancheInfo {
                    tier: Tier::Silver,
                    difficulty_min: 25,
                    difficulty_max: 35,
                    payout_multiplier: 8.0,
                },
                phase_age_secs: 120,
                secs_until_expiry: 7200,
                max_lifetime_secs: 7200,
            },
            KeysetState {
                keyset_id: "ks_active_gold".to_string(),
                phase: KeysetPhase::Active,
                balance: 850,
                tranche: TrancheInfo {
                    tier: Tier::Gold,
                    difficulty_min: 35,
                    difficulty_max: 45,
                    payout_multiplier: 32.0,
                },
                phase_age_secs: 60,
                secs_until_expiry: 7200,
                max_lifetime_secs: 7200,
            },
            KeysetState {
                keyset_id: "ks_melt_iron".to_string(),
                phase: KeysetPhase::Melting,
                balance: 5500,
                tranche: TrancheInfo {
                    tier: Tier::Iron,
                    difficulty_min: 10,
                    difficulty_max: 20,
                    payout_multiplier: 1.0,
                },
                phase_age_secs: 1800,
                secs_until_expiry: 5400,
                max_lifetime_secs: 7200,
            },
            KeysetState {
                keyset_id: "ks_melt_bronze_near".to_string(),
                phase: KeysetPhase::Melting,
                balance: 2800,
                tranche: TrancheInfo {
                    tier: Tier::Bronze,
                    difficulty_min: 20,
                    difficulty_max: 25,
                    payout_multiplier: 4.0,
                },
                phase_age_secs: 6000,
                secs_until_expiry: 600,
                max_lifetime_secs: 7200,
            },
            KeysetState {
                keyset_id: "ks_firstfruit_block".to_string(),
                phase: KeysetPhase::Melting,
                balance: 1500,
                tranche: TrancheInfo {
                    tier: Tier::Firstfruit,
                    difficulty_min: 45,
                    difficulty_max: 50,
                    payout_multiplier: 256.0,
                },
                phase_age_secs: 3600,
                secs_until_expiry: 3600,
                max_lifetime_secs: 7200,
            },
            KeysetState {
                keyset_id: "ks_expired_old".to_string(),
                phase: KeysetPhase::Expired,
                balance: 900,
                tranche: TrancheInfo {
                    tier: Tier::Silver,
                    difficulty_min: 25,
                    difficulty_max: 35,
                    payout_multiplier: 8.0,
                },
                phase_age_secs: 14400,
                secs_until_expiry: 0,
                max_lifetime_secs: 7200,
            },
        ],
    }
}

struct DemoApp {
    forge_view: ForgeView,
    snapshot: WalletSnapshot,
    show_compact: bool,
}

impl DemoApp {
    fn new() -> Self {
        Self {
            forge_view: ForgeView::new(),
            snapshot: mock_snapshot(),
            show_compact: false,
        }
    }
}

impl eframe::App for DemoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("demo_top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Refiner's Fire — Demo");
                ui.separator();
                if ui.selectable_label(!self.show_compact, "Forge").clicked() {
                    self.show_compact = false;
                }
                if ui.selectable_label(self.show_compact, "Compact").clicked() {
                    self.show_compact = true;
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                if self.show_compact {
                    CompactView::show(ui, &self.snapshot);
                } else {
                    let events = self.forge_view.show(ui, &self.snapshot);
                    for event in events {
                        match event {
                            ForgeEvent::MeltRequested { keyset_id, amount, invoice } => {
                                println!("MELT: keyset={}, amount={}, invoice={}", keyset_id, amount, invoice);
                            }
                            ForgeEvent::RefreshRequested => {
                                println!("REFRESH requested");
                            }
                        }
                    }
                }
            });
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([480.0, 700.0])
            .with_title("Refiner's Fire Demo"),
        ..Default::default()
    };
    eframe::run_native(
        "Refiner's Fire Demo",
        options,
        Box::new(|_cc| Ok(Box::new(DemoApp::new()))),
    )
}
