pub mod channels;
pub mod liquidity;
pub mod lnurl;
pub mod overview;
pub mod payments;

use eframe::egui;

use crate::app::EhashGui;
use crate::channels::LnTab;

impl EhashGui {
    pub fn render_lightning_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.ln_view.active_tab, LnTab::Overview, "Overview");
            ui.selectable_value(&mut self.ln_view.active_tab, LnTab::Channels, "Channels");
            ui.selectable_value(&mut self.ln_view.active_tab, LnTab::Payments, "Payments");
            ui.selectable_value(&mut self.ln_view.active_tab, LnTab::Liquidity, "Liquidity");
            ui.selectable_value(&mut self.ln_view.active_tab, LnTab::Lnurl, "LNURL");
        });

        ui.separator();
        ui.add_space(8.0);

        match self.ln_view.active_tab {
            LnTab::Overview => self.render_ln_overview(ui),
            LnTab::Channels => self.render_ln_channels(ui),
            LnTab::Payments => {
                payments::render_payments(
                    ui,
                    &mut self.ln_view.payments_state,
                    &self.wallet_cmd_tx,
                );
            }
            LnTab::Liquidity => {
                let node_info = self.wallet_state.node_info.as_ref();
                let liquidity = self.ln_view.liquidity_summary.as_ref();
                liquidity::render_liquidity(
                    ui,
                    node_info,
                    liquidity,
                    &mut self.ln_form,
                    &self.wallet_cmd_tx,
                    &mut self.boltz_view,
                );
            }
            LnTab::Lnurl => {
                let bolt12 = self
                    .wallet_state
                    .node_info
                    .as_ref()
                    .and_then(|ni| ni.bolt12_offer.as_deref());
                lnurl::render_lnurl(
                    ui,
                    &mut self.ln_view.lnurl_state,
                    bolt12,
                    &self.wallet_cmd_tx,
                );
            }
        }
    }
}
