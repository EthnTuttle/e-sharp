use std::time::Instant;

use eframe::egui;

use crate::app::EhashGui;
use crate::supervisor::metrics_poller::ServiceMetrics;
use crate::types::{ServiceId, ServiceState};
use crate::ui::log_viewer::LogBuffer;

#[derive(Debug, Clone, Default)]
pub struct DaemonMetrics {
    pub block_height: Option<u64>,
    pub peers: Option<u32>,
    pub shares_accepted: Option<u64>,
    pub connected_miners: Option<u32>,
    pub upstream_connected: Option<bool>,
    pub active_keysets: Option<u32>,
    pub iroh_node_id: Option<String>,
    pub ldk_node_id: Option<String>,
    pub ldk_listen_addr: Option<String>,
    pub bolt12_offer: Option<String>,
    pub connections: Option<u32>,
}

impl DaemonMetrics {
    pub fn parse_from_logs(service: ServiceId, buffer: &LogBuffer) -> Self {
        let mut metrics = Self::default();
        let Some(lines) = buffer.get(service) else {
            return metrics;
        };

        for line in lines.iter().rev() {
            match service {
                ServiceId::Bitcoind => Self::parse_bitcoind_line(&mut metrics, line),
                ServiceId::EhashMint => Self::parse_mint_line(&mut metrics, line),
                ServiceId::Jdc => Self::parse_jdc_line(&mut metrics, line),
                ServiceId::Translator => Self::parse_translator_line(&mut metrics, line),
                ServiceId::IrohTunnel => Self::parse_iroh_tunnel_line(&mut metrics, line),
            }
        }

        metrics
    }

    fn parse_bitcoind_line(m: &mut Self, line: &str) {
        if m.block_height.is_none() {
            if let Some(h) = extract_after(line, "height=") {
                if let Ok(n) = h.parse::<u64>() {
                    m.block_height = Some(n);
                }
            } else if let Some(h) = extract_after(line, "new best=") {
                if let Some(height_str) = extract_after(line, "height=") {
                    if let Ok(n) = height_str.parse::<u64>() {
                        m.block_height = Some(n);
                    }
                }
                let _ = h;
            }
        }
        if m.peers.is_none() {
            if let Some(p) = extract_after(line, "peers=") {
                if let Ok(n) = p.parse::<u32>() {
                    m.peers = Some(n);
                }
            }
        }
    }

    fn parse_mint_line(m: &mut Self, line: &str) {
        if m.active_keysets.is_none() {
            if let Some(n) = extract_after(line, "active_keysets=")
                .or_else(|| extract_after(line, "Active keysets: "))
            {
                if let Ok(v) = n.parse::<u32>() {
                    m.active_keysets = Some(v);
                }
            }
        }
        if m.shares_accepted.is_none() {
            if let Some(n) = extract_after(line, "shares_minted=")
                .or_else(|| extract_after(line, "total shares minted: "))
            {
                if let Ok(v) = n.parse::<u64>() {
                    m.shares_accepted = Some(v);
                }
            }
        }
        if m.iroh_node_id.is_none() {
            if line.contains("Iroh endpoint bound") || line.contains("Iroh RPC endpoint started") {
                if let Some(id) = extract_after(line, "node_id=") {
                    m.iroh_node_id = Some(id.to_string());
                }
            }
        }
        if m.ldk_node_id.is_none() {
            if line.contains("LDK node started") {
                if let Some(id) = extract_after(line, "node_id=") {
                    m.ldk_node_id = Some(id.to_string());
                }
            }
        }
        if m.ldk_listen_addr.is_none() {
            if line.contains("Initializing LDK Lightning node") {
                if let Some(addr) = extract_after(line, "listen_addr=") {
                    m.ldk_listen_addr = Some(addr.to_string());
                }
            }
        }
        if m.bolt12_offer.is_none() {
            if line.contains("BOLT12 offer created") {
                if let Some(offer) = extract_after(line, "offer=") {
                    m.bolt12_offer = Some(offer.to_string());
                }
            }
        }
    }

    fn parse_translator_line(m: &mut Self, line: &str) {
        if m.upstream_connected.is_none() {
            if line.contains("Connected to upstream")
                || line.contains("upstream pool")
                || line.contains("Upstream connected")
            {
                m.upstream_connected = Some(true);
            } else if line.contains("connection lost") || line.contains("disconnected") {
                m.upstream_connected = Some(false);
            }
        }
        if m.connected_miners.is_none() {
            if let Some(n) = extract_after(line, "downstream connections: ")
                .or_else(|| extract_after(line, "miners connected: "))
            {
                if let Ok(v) = n.parse::<u32>() {
                    m.connected_miners = Some(v);
                }
            }
        }
        if m.shares_accepted.is_none() {
            if let Some(n) = extract_after(line, "shares_submitted=")
                .or_else(|| extract_after(line, "accepted: "))
            {
                if let Ok(v) = n.parse::<u64>() {
                    m.shares_accepted = Some(v);
                }
            }
        }
    }

    fn parse_jdc_line(m: &mut Self, line: &str) {
        if m.upstream_connected.is_none() {
            if line.contains("Connected to upstream") || line.contains("Pool connection established") {
                m.upstream_connected = Some(true);
            } else if line.contains("upstream connection failed") || line.contains("fallback triggered") {
                m.upstream_connected = Some(false);
            }
        }
        if m.connected_miners.is_none() {
            if line.contains("New downstream connection") {
                m.connected_miners = Some(1);
            }
        }
        if m.iroh_node_id.is_none() {
            if line.contains("Iroh endpoint bound") || line.contains("Iroh RPC endpoint started") || line.contains("iroh node_id") {
                if let Some(id) = extract_after(line, "node_id=") {
                    m.iroh_node_id = Some(id.to_string());
                }
            }
        }
    }

    fn parse_iroh_tunnel_line(m: &mut Self, line: &str) {
        if m.upstream_connected.is_none() {
            if line.contains("Iroh connection established")
                || line.contains("bidirectional stream")
            {
                m.upstream_connected = Some(true);
            } else if line.contains("Tunnel session error")
                || line.contains("connecting to remote")
            {
                m.upstream_connected = Some(false);
            }
        }
        if m.connections.is_none() {
            if line.contains("Accepted TCP connection") {
                m.connections = Some(1);
            }
        }
    }
}

fn extract_after<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    let idx = line.find(marker)?;
    let start = idx + marker.len();
    let rest = &line[start..];
    let end = rest
        .find(|c: char| !c.is_alphanumeric() && c != '.' && c != '/' && c != ':' && c != '-')
        .unwrap_or(rest.len());
    if end == 0 {
        None
    } else {
        Some(&rest[..end])
    }
}

impl DaemonMetrics {
    /// Overlay structured API metrics on top of log-parsed metrics.
    /// Structured values take precedence when available.
    pub fn merge_structured(&mut self, structured: &ServiceMetrics) {
        if let Some(v) = structured.block_height {
            self.block_height = Some(v);
        }
        if let Some(v) = structured.peers {
            self.peers = Some(v);
        }
        if let Some(v) = structured.shares_accepted {
            self.shares_accepted = Some(v);
        }
        if let Some(v) = structured.connected_miners {
            self.connected_miners = Some(v);
        }
        if let Some(v) = structured.upstream_connected {
            self.upstream_connected = Some(v);
        }
        if let Some(v) = structured.active_keysets {
            self.active_keysets = Some(v);
        }
        if let Some(ref v) = structured.iroh_node_id {
            self.iroh_node_id = Some(v.clone());
        }
    }
}

impl EhashGui {
    pub fn render_daemon_hud(&self, ui: &mut egui::Ui, service: ServiceId) {
        let state = self
            .service_states
            .get(&service)
            .cloned()
            .unwrap_or(ServiceState::Stopped);
        let stats = self.resource_stats.get(&service);

        // Start with log-parsed metrics as fallback, then overlay structured API data.
        //
        // For a REMOTE service whose host is currently unreachable, the log buffer
        // holds stale lines tailed over SSH before the outage (and the cleared
        // structured metrics — all None — cannot overwrite them). Showing those as
        // if live would violate the blank-not-stale invariant, so we start from a
        // blank slate and let only the (cleared) structured metrics populate it.
        let remote_down =
            self.config.is_remote(service) && self.remote_host_reachable == Some(false);
        let mut metrics = if remote_down {
            DaemonMetrics::default()
        } else {
            DaemonMetrics::parse_from_logs(service, &self.log_buffer)
        };
        if let Some(structured) = self.structured_metrics.get(&service) {
            metrics.merge_structured(structured);
        }

        egui::Frame::new()
            .fill(ui.visuals().faint_bg_color)
            .inner_margin(12.0)
            .corner_radius(6.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(service.display_name());
                    if let Some(host) = self.config.service_location(service) {
                        // e.g. "JDC (Job Declarator) · bigdeal"
                        ui.label(egui::RichText::new(format!("\u{00B7} {}", host)).weak());
                    }
                    ui.add_space(8.0);
                    let (color, label) = state_badge(&state);
                    ui.colored_label(color, label);
                });

                ui.add_space(8.0);

                if let Some(s) = stats {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("CPU {:.1}%", s.cpu_percent)).small(),
                        );
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("RSS {:.1} MB", s.rss_mb)).small(),
                        );
                    });
                    ui.add_space(4.0);
                }

                if state == ServiceState::Running {
                    if let Some(started) = self.service_started_at.get(&service) {
                        let elapsed = Instant::now().duration_since(*started);
                        let total_secs = elapsed.as_secs();
                        let uptime_str = if total_secs >= 3600 {
                            let h = total_secs / 3600;
                            let m = (total_secs % 3600) / 60;
                            format!("Up {}h {:02}m", h, m)
                        } else {
                            let m = total_secs / 60;
                            let s = total_secs % 60;
                            format!("Up {}m {:02}s", m, s)
                        };
                        ui.label(egui::RichText::new(uptime_str).small().weak());
                        ui.add_space(4.0);
                    }
                }

                self.render_service_metrics(ui, service, &metrics);
            });
    }

    fn render_service_metrics(
        &self,
        ui: &mut egui::Ui,
        service: ServiceId,
        metrics: &DaemonMetrics,
    ) {
        match service {
            ServiceId::Bitcoind => {
                metrics_grid(ui, "bitcoind_hud", &[
                    ("Block Height", metrics.block_height.map(|h| format!("{}", h))),
                    ("Peers", metrics.peers.map(|p| format!("{}", p))),
                ]);
            }
            ServiceId::EhashMint => {
                metrics_grid(ui, "mint_hud", &[
                    ("Active Keysets", metrics.active_keysets.map(|n| format!("{}", n))),
                    ("Shares Minted", metrics.shares_accepted.map(|n| format!("{}", n))),
                    ("Iroh NodeId", metrics.iroh_node_id.clone()),
                    ("LDK NodeId", metrics.ldk_node_id.clone()),
                    ("LDK P2P", metrics.ldk_listen_addr.clone()),
                    ("BOLT12 Offer", metrics.bolt12_offer.clone()),
                ]);
            }
            ServiceId::Translator => {
                metrics_grid(ui, "translator_hud", &[
                    ("Downstream Miners", metrics.connected_miners.map(|n| format!("{}", n))),
                    ("Shares Submitted", metrics.shares_accepted.map(|n| format!("{}", n))),
                    ("Upstream", metrics.upstream_connected.map(|c| if c { "Connected".into() } else { "Disconnected".into() })),
                ]);
            }
            ServiceId::Jdc => {
                metrics_grid(ui, "jdc_hud", &[
                    ("Downstream Miners", metrics.connected_miners.map(|n| format!("{}", n))),
                    ("Shares Submitted", metrics.shares_accepted.map(|n| format!("{}", n))),
                    ("Upstream", metrics.upstream_connected.map(|c| if c { "Connected".into() } else { "Disconnected".into() })),
                ]);
            }
            ServiceId::IrohTunnel => {
                metrics_grid(ui, "iroh_tunnel_hud", &[
                    ("Connected", metrics.upstream_connected.map(|c| if c { "Yes".into() } else { "No".into() })),
                    ("TCP Connections", metrics.connections.map(|n| format!("{}", n))),
                ]);
            }
        }
    }
}

fn state_badge(state: &ServiceState) -> (egui::Color32, &'static str) {
    match state {
        ServiceState::Running => (egui::Color32::from_rgb(80, 200, 120), "RUNNING"),
        ServiceState::Stopped => (egui::Color32::from_rgb(158, 158, 158), "STOPPED"),
        ServiceState::Starting => (egui::Color32::from_rgb(255, 200, 50), "STARTING"),
        ServiceState::Stopping => (egui::Color32::from_rgb(255, 200, 50), "STOPPING"),
        ServiceState::Building => (egui::Color32::from_rgb(100, 180, 255), "BUILDING"),
        ServiceState::Failed(_) => (egui::Color32::from_rgb(255, 80, 80), "FAILED"),
        ServiceState::Unreachable => (egui::Color32::from_rgb(120, 120, 120), "UNREACHABLE"),
    }
}

fn metrics_grid(ui: &mut egui::Ui, id: &str, items: &[(&str, Option<String>)]) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            for (label, value) in items {
                ui.label(egui::RichText::new(*label).strong().small());
                match value {
                    Some(v) => {
                        ui.label(egui::RichText::new(v).monospace());
                    }
                    None => {
                        ui.label(
                            egui::RichText::new("\u{2014}")
                                .weak()
                                .italics(),
                        );
                    }
                }
                ui.end_row();
            }
        });
}
