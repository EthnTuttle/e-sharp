mod app;
mod channels;
mod forge;
mod persistence;
mod supervisor;
mod transport;
mod types;
mod ui;
mod wallet;

use eframe::egui;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tracing::warn!("THIS IS ALPHA SOFTWARE");
    tracing::warn!("Provided \"AS IS\" without warranty of any kind, express or implied.");
    tracing::warn!("Use at your own risk — may result in loss of funds.");
    tracing::warn!("Not suitable for production use.");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([800.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Hashboard",
        options,
        Box::new(|cc| Ok(Box::new(app::EhashGui::new(cc)))),
    )
}
