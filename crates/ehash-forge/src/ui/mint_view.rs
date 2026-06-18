//! Mint view — redeem PAID quotes for ecash tokens.

use eframe::egui;
use tokio::sync::mpsc as tokio_mpsc;

use crate::ui::theme;
use crate::wallet_task::{WalletCommand, WalletState};

/// Which quote states to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuoteFilter {
    All,
    Paid,
    Unpaid,
    Issued,
}

impl QuoteFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Paid => "PAID",
            Self::Unpaid => "UNPAID",
            Self::Issued => "ISSUED",
        }
    }

    fn matches(self, state: &str) -> bool {
        match self {
            Self::All => true,
            Self::Paid => state.eq_ignore_ascii_case("PAID"),
            Self::Unpaid => state.eq_ignore_ascii_case("UNPAID"),
            Self::Issued => state.eq_ignore_ascii_case("ISSUED"),
        }
    }
}

/// Render the mint (quote redemption) view. Returns true if a command was dispatched.
pub fn render(
    ui: &mut egui::Ui,
    wallet_state: &WalletState,
    cmd_tx: &tokio_mpsc::UnboundedSender<WalletCommand>,
) -> bool {
    let mut fired = false;
    ui.heading("Mint Tokens");
    ui.add_space(8.0);
    ui.label("Redeem PAID mining share quotes for ecash tokens.");
    ui.add_space(12.0);

    // Filter selector (persisted in egui memory)
    let filter_id = egui::Id::new("mint_quote_filter");
    let mut filter = ui.data_mut(|d| d.get_temp::<QuoteFilter>(filter_id).unwrap_or(QuoteFilter::Paid));
    ui.horizontal(|ui| {
        ui.label("Show:");
        egui::ComboBox::from_id_salt("quote_filter")
            .selected_text(filter.label())
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut filter, QuoteFilter::All, "All");
                ui.selectable_value(&mut filter, QuoteFilter::Paid, "PAID");
                ui.selectable_value(&mut filter, QuoteFilter::Unpaid, "UNPAID");
                ui.selectable_value(&mut filter, QuoteFilter::Issued, "ISSUED");
            });
    });
    ui.data_mut(|d| d.insert_temp(filter_id, filter));
    ui.add_space(8.0);

    let filtered: Vec<_> = wallet_state
        .pending_quotes
        .iter()
        .filter(|q| filter.matches(&q.state))
        .collect();

    if filtered.is_empty() {
        ui.colored_label(theme::MUTED, "No quotes matching this filter.");
        return false;
    }

    // Mint All button (only for PAID quotes)
    let paid_quotes: Vec<_> = filtered.iter().filter(|q| q.state.eq_ignore_ascii_case("PAID")).collect();
    if !paid_quotes.is_empty() {
        let total_amount: u64 = paid_quotes.iter().map(|q| q.amount).sum();
        let mint_all_label = format!(
            "Mint All ({} PAID, {} ehash)",
            paid_quotes.len(),
            total_amount
        );
        if ui.button(mint_all_label).clicked() {
            let _ = cmd_tx.send(WalletCommand::MintAllQuotes);
            fired = true;
        }
        ui.add_space(8.0);
    }

    ui.separator();
    ui.add_space(8.0);

    // Quote table
    egui::Grid::new("pending_quotes_grid")
        .num_columns(4)
        .spacing([16.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            ui.strong("Quote ID");
            ui.strong("Amount");
            ui.strong("State");
            ui.strong("");
            ui.end_row();

            for quote in &filtered {
                let short_id = truncate_id(&quote.quote_id);
                ui.monospace(&short_id);
                ui.label(format!("{} ehash", quote.amount));
                ui.label(&quote.state);
                if quote.state.eq_ignore_ascii_case("PAID") {
                    if ui.small_button("Mint").clicked() {
                        let _ = cmd_tx.send(WalletCommand::MintQuote {
                            quote_id: quote.quote_id.clone(),
                        });
                        fired = true;
                    }
                } else {
                    ui.label("");
                }
                ui.end_row();
            }
        });

    fired
}

fn truncate_id(id: &str) -> String {
    if id.len() > 16 {
        format!("{}...{}", &id[..8], &id[id.len() - 4..])
    } else {
        id.to_string()
    }
}
