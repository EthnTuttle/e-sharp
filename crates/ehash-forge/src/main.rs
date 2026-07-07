mod app;
mod config;
mod mint_transport;
#[cfg(feature = "iroh-transport")]
mod pair_service;
mod wallet_task;
mod translator;
mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 650.0])
            .with_min_inner_size([600.0, 400.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ehash Forge",
        options,
        Box::new(|cc| Ok(Box::new(app::ForgeApp::new(cc)))),
    )
}
