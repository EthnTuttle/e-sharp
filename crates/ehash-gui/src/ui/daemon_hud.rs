use std::time::Instant;

use eframe::egui;

use crate::app::EhashGui;
use crate::types::{ServiceId, ServiceState};
use crate::ui::log_viewer::LogBuffer;

#[derive(Debug, Clone, Default)]
pub struct DaemonMetrics {
    pub block_height: Option<u64>,
    pub peers: Option<u32>,
    pub hashrate: Option<String>,
    pub shares_accepted: Option<u64>,
    pub shares_rejected: Option<u64>,
    pub connected_miners: Option<u32>,
    pub upstream_connected: Option<bool>,
    pub active_keysets: Option<u32>,
    pub connections: Option<u32>,
    pub difficulty: Option<String>,
    pub iroh_node_id: Option<String>,
    pub ldk_node_id: Option<String>,
    pub ldk_listen_addr: Option<String>,
    pub bolt12_offer: Option<String>,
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
                ServiceId::Pool => Self::parse_pool_line(&mut metrics, line),
                ServiceId::Translator => Self::parse_translator_line(&mut metrics, line),
                ServiceId::EhashMint => Self::parse_mint_line(&mut metrics, line),
                ServiceId::Mujina => Self::parse_mujina_line(&mut metrics, line),
                ServiceId::Jdc => Self::parse_jdc_line(&mut metrics, line),
                ServiceId::Jds => Self::parse_jds_line(&mut metrics, line),
                ServiceId::Lnd => Self::parse_lnd_line(&mut metrics, line),
                ServiceId::Cln => Self::parse_cln_line(&mut metrics, line),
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
                // "UpdateTip: new best=... height=123"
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

    fn parse_pool_line(m: &mut Self, line: &str) {
        if m.connected_miners.is_none() {
            if let Some(n) = extract_after(line, "connected_miners=")
                .or_else(|| extract_after(line, "miners: "))
            {
                if let Ok(v) = n.parse::<u32>() {
                    m.connected_miners = Some(v);
                }
            }
        }
        if m.shares_accepted.is_none() {
            if let Some(n) = extract_after(line, "accepted_shares=")
                .or_else(|| extract_after(line, "shares accepted: "))
            {
                if let Ok(v) = n.parse::<u64>() {
                    m.shares_accepted = Some(v);
                }
            }
        }
        if m.upstream_connected.is_none() {
            if line.contains("upstream connected")
                || line.contains("Upstream: connected")
                || line.contains("TP connection established")
            {
                m.upstream_connected = Some(true);
            } else if line.contains("upstream disconnected")
                || line.contains("upstream connection lost")
            {
                m.upstream_connected = Some(false);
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

    fn parse_mujina_line(m: &mut Self, line: &str) {
        if m.hashrate.is_none() {
            if let Some(h) = extract_after(line, "hashrate: ")
                .or_else(|| extract_after(line, "hashrate="))
                .or_else(|| extract_after(line, "H/s: "))
            {
                m.hashrate = Some(h.to_string());
            }
        }
        if m.shares_accepted.is_none() {
            if let Some(n) = extract_after(line, "accepted: ")
                .or_else(|| extract_after(line, "shares_accepted="))
            {
                if let Ok(v) = n.parse::<u64>() {
                    m.shares_accepted = Some(v);
                }
            }
        }
        if m.shares_rejected.is_none() {
            if let Some(n) = extract_after(line, "rejected: ")
                .or_else(|| extract_after(line, "shares_rejected="))
            {
                if let Ok(v) = n.parse::<u64>() {
                    m.shares_rejected = Some(v);
                }
            }
        }
        if m.difficulty.is_none() {
            if let Some(d) = extract_after(line, "difficulty: ")
                .or_else(|| extract_after(line, "diff="))
            {
                m.difficulty = Some(d.to_string());
            }
        }
    }

    fn parse_jdc_line(m: &mut Self, line: &str) {
        if m.upstream_connected.is_none() {
            if line.contains("Connected to JDS")
                || line.contains("upstream")
                || line.contains("connection established")
            {
                m.upstream_connected = Some(true);
            } else if line.contains("disconnected") || line.contains("connection lost") {
                m.upstream_connected = Some(false);
            }
        }
    }

    fn parse_jds_line(m: &mut Self, line: &str) {
        if m.connections.is_none() {
            if let Some(n) = extract_after(line, "connections: ")
                .or_else(|| extract_after(line, "clients="))
            {
                if let Ok(v) = n.parse::<u32>() {
                    m.connections = Some(v);
                }
            }
        }
    }

    fn parse_lnd_line(m: &mut Self, line: &str) {
        if m.block_height.is_none() {
            if let Some(h) = extract_after(line, "block_height=")
                .or_else(|| extract_after(line, "New block: height="))
            {
                if let Ok(n) = h.parse::<u64>() {
                    m.block_height = Some(n);
                }
            }
        }
        if m.peers.is_none() {
            if let Some(p) = extract_after(line, "peers=")
                .or_else(|| extract_after(line, "num_peers="))
            {
                if let Ok(n) = p.parse::<u32>() {
                    m.peers = Some(n);
                }
            }
        }
    }

    fn parse_cln_line(m: &mut Self, line: &str) {
        if m.block_height.is_none() {
            if let Some(h) = extract_after(line, "blockheight ")
                .or_else(|| extract_after(line, "height "))
            {
                if let Ok(n) = h.parse::<u64>() {
                    m.block_height = Some(n);
                }
            }
        }
        if m.peers.is_none() {
            if let Some(p) = extract_after(line, "peers: ")
                .or_else(|| extract_after(line, "num_peers="))
            {
                if let Ok(n) = p.parse::<u32>() {
                    m.peers = Some(n);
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
                // Count isn't perfect from logs, but shows activity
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

impl EhashGui {
    pub fn render_daemon_hud(&self, ui: &mut egui::Ui, service: ServiceId) {
        let state = self
            .service_states
            .get(&(self.active_slot, service))
            .cloned()
            .unwrap_or(ServiceState::Stopped);
        let stats = self.resource_stats.get(&(self.active_slot, service));
        let metrics = DaemonMetrics::parse_from_logs(service, &self.log_buffer);

        egui::Frame::new()
            .fill(ui.visuals().faint_bg_color)
            .inner_margin(12.0)
            .corner_radius(6.0)
            .show(ui, |ui| {
                // Header row: service name + state badge
                ui.horizontal(|ui| {
                    ui.heading(service.display_name());
                    ui.add_space(8.0);
                    let (color, label) = state_badge(&state);
                    ui.colored_label(color, label);
                });

                ui.add_space(8.0);

                // Resource stats row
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

                // Uptime display (only when Running)
                if state == ServiceState::Running {
                    if let Some(started) = self.service_started_at.get(&(self.active_slot, service)) {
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

                // Service-specific metrics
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
                    ("RPC Port", Some(format!("{}", self.port_base_for_slot() ))),
                ]);
            }
            ServiceId::Pool => {
                metrics_grid(ui, "pool_hud", &[
                    ("Connected Miners", metrics.connected_miners.map(|n| format!("{}", n))),
                    ("Shares Accepted", metrics.shares_accepted.map(|n| format!("{}", n))),
                    ("Upstream", metrics.upstream_connected.map(|c| if c { "Connected".into() } else { "Disconnected".into() })),
                    ("Listen Port", Some(format!("{}", self.port_base_for_slot() + 5))),
                ]);
            }
            ServiceId::Translator => {
                metrics_grid(ui, "translator_hud", &[
                    ("Downstream Miners", metrics.connected_miners.map(|n| format!("{}", n))),
                    ("Shares Submitted", metrics.shares_accepted.map(|n| format!("{}", n))),
                    ("Upstream", metrics.upstream_connected.map(|c| if c { "Connected".into() } else { "Disconnected".into() })),
                    ("Listen Port", Some(format!("{}", self.port_base_for_slot() + 8))),
                ]);
            }
            ServiceId::EhashMint => {
                metrics_grid(ui, "mint_hud", &[
                    ("Active Keysets", metrics.active_keysets.map(|n| format!("{}", n))),
                    ("Shares Minted", metrics.shares_accepted.map(|n| format!("{}", n))),
                    ("HTTP Port", Some(format!("{}", self.port_base_for_slot() + 10))),
                    ("SV2 Port", Some(format!("{}", self.port_base_for_slot() + 9))),
                    ("Iroh NodeId", metrics.iroh_node_id.clone()),
                    ("LDK NodeId", metrics.ldk_node_id.clone()),
                    ("LDK P2P", metrics.ldk_listen_addr.clone()),
                    ("BOLT12 Offer", metrics.bolt12_offer.clone()),
                ]);
            }
            ServiceId::Mujina => {
                metrics_grid(ui, "mujina_hud", &[
                    ("Hashrate", metrics.hashrate.clone()),
                    ("Accepted", metrics.shares_accepted.map(|n| format!("{}", n))),
                    ("Rejected", metrics.shares_rejected.map(|n| format!("{}", n))),
                    ("Difficulty", metrics.difficulty.clone()),
                ]);
            }
            ServiceId::Jdc => {
                metrics_grid(ui, "jdc_hud", &[
                    ("Upstream", metrics.upstream_connected.map(|c| if c { "Connected".into() } else { "Disconnected".into() })),
                    ("Listen Port", Some(format!("{}", self.port_base_for_slot() + 7))),
                ]);
            }
            ServiceId::Jds => {
                metrics_grid(ui, "jds_hud", &[
                    ("Connections", metrics.connections.map(|n| format!("{}", n))),
                    ("Listen Port", Some(format!("{}", self.port_base_for_slot() + 6))),
                ]);
            }
            ServiceId::Lnd => {
                metrics_grid(ui, "lnd_hud", &[
                    ("Block Height", metrics.block_height.map(|h| format!("{}", h))),
                    ("Peers", metrics.peers.map(|p| format!("{}", p))),
                    ("RPC Port", Some(format!("{}", self.port_base_for_slot() + 14))),
                ]);
            }
            ServiceId::Cln => {
                metrics_grid(ui, "cln_hud", &[
                    ("Block Height", metrics.block_height.map(|h| format!("{}", h))),
                    ("Peers", metrics.peers.map(|p| format!("{}", p))),
                    ("Listen Port", Some(format!("{}", self.port_base_for_slot() + 16))),
                ]);
            }
            ServiceId::IrohTunnel => {
                let remote_id = self.config.slots.get(self.active_slot)
                    .and_then(|s| s.iroh_remote_node_id.as_ref())
                    .map(|id| if id.len() > 16 {
                        format!("{}...{}", &id[..8], &id[id.len()-8..])
                    } else {
                        id.clone()
                    });
                let remote_uptime = self.remote_metrics.translator_uptime_secs.map(|secs| {
                    let h = secs / 3600;
                    let m = (secs % 3600) / 60;
                    let s = secs % 60;
                    format!("{:02}:{:02}:{:02}", h, m, s)
                });
                metrics_grid(ui, "iroh_tunnel_hud", &[
                    ("Remote Node", remote_id),
                    ("Remote Connected", metrics.upstream_connected.map(|c| if c { "Yes".into() } else { "No".into() })),
                    ("Remote Miners", self.remote_metrics.translator_miners.map(|n| format!("{}", n))),
                    ("Remote Uptime", remote_uptime),
                    ("Listen Port", Some(format!("{}", self.port_base_for_slot() + 2))),
                ]);
            }
        }
    }

    fn port_base_for_slot(&self) -> u16 {
        self.port_base + (self.active_slot as u16 * 17)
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
                            egui::RichText::new("—")
                                .weak()
                                .italics(),
                        );
                    }
                }
                ui.end_row();
            }
        });
}
