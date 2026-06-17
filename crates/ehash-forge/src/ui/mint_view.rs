//! Mint view — redeem PAID quotes for ecash tokens.

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use crate::wallet_task::{WalletCommand, WalletState};

/// Render the mint (quote redemption) view.
pub fn render(
    ui: &mut egui::Ui,
    wallet_state: &WalletState,
    cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) {
    ui.heading("Mint Tokens");
    ui.add_space(8.0);
    ui.label("Redeem PAID mining share quotes for ecash tokens.");
    ui.add_space(12.0);

    if wallet_state.pending_quotes.is_empty() {
        ui.colored_label(
            egui::Color32::from_rgb(150, 150, 150),
            "No pending quotes. Mining shares will appear here when ready.",
        );
        return;
    }

    // Mint All button
    let total_amount: u64 = wallet_state.pending_quotes.iter().map(|q| q.amount).sum();
    let mint_all_label = format!(
        "Mint All ({} quotes, {} ehash)",
        wallet_state.pending_quotes.len(),
        total_amount
    );
    if ui.button(mint_all_label).clicked() {
        let _ = cmd_tx.send(WalletCommand::MintAllQuotes);
    }

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(8.0);

    // Quote table
    egui::Grid::new("pending_quotes_grid")
        .num_columns(3)
        .spacing([16.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            ui.strong("Quote ID");
            ui.strong("Amount");
            ui.strong("");
            ui.end_row();

            for quote in &wallet_state.pending_quotes {
                let short_id = truncate_id(&quote.quote_id);
                ui.monospace(&short_id);
                ui.label(format!("{} ehash", quote.amount));
                if ui.small_button("Mint").clicked() {
                    let _ = cmd_tx.send(WalletCommand::MintQuote {
                        quote_id: quote.quote_id.clone(),
                    });
                }
                ui.end_row();
            }
        });
}

fn truncate_id(id: &str) -> String {
    if id.len() > 16 {
        format!("{}...{}", &id[..8], &id[id.len() - 4..])
    } else {
        id.to_string()
    }
}
