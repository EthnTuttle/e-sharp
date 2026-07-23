use std::path::PathBuf;
use std::time::Instant;

use eframe::egui;
use rand::Rng;

use crate::app::EhashGui;
use crate::types::ServiceId;
use crate::ui::daemon_hud::DaemonMetrics;

const PAIR_TOKEN_TTL_SECS: u64 = 600;

/// State for the Connections view.
#[derive(Debug, Clone)]
pub struct ConnectionsState {
    /// The JDC's Iroh Node ID (parsed from logs/metrics).
    pub jdc_node_id: Option<String>,
    /// The authority public key (from JDC config or mint NodeInfo).
    pub authority_pubkey: Option<String>,
    /// Generated invitation URI.
    pub invitation_uri: Option<String>,
    /// QR code texture handle (not Clone-able, managed separately).
    pub qr_texture_name: Option<String>,
    /// Connected/paired peer node IDs.
    pub paired_peers: Vec<String>,
    /// Status message to display.
    pub status_message: Option<String>,
    /// Cached miner stratum connect address (from translator config).
    pub miner_connect_address: Option<String>,
    /// When the current invitation token was generated.
    pub generated_at: Option<Instant>,
}

impl Default for ConnectionsState {
    fn default() -> Self {
        Self {
            jdc_node_id: None,
            authority_pubkey: None,
            invitation_uri: None,
            qr_texture_name: None,
            paired_peers: Vec::new(),
            status_message: None,
            miner_connect_address: None,
            generated_at: None,
        }
    }
}

impl EhashGui {
    pub fn render_connections_view(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Connections");
            ui.add_space(4.0);
            ui.label("Manage Iroh peer connections for remote mining.");
            ui.add_space(16.0);

            // Gather metrics for JDC and Mint to find node IDs
            let mut jdc_metrics = DaemonMetrics::parse_from_logs(ServiceId::Jdc, &self.log_buffer);
            let mut mint_metrics = DaemonMetrics::parse_from_logs(ServiceId::EhashMint, &self.log_buffer);
            if let Some(structured) = self.structured_metrics.get(&ServiceId::Jdc) {
                jdc_metrics.merge_structured(structured);
            }
            if let Some(structured) = self.structured_metrics.get(&ServiceId::EhashMint) {
                mint_metrics.merge_structured(structured);
            }

            // Prefer Mint iroh_node_id (from API), fall back to JDC's
            let node_id = mint_metrics
                .iroh_node_id
                .or(jdc_metrics.iroh_node_id)
                .or_else(|| self.connections_state.jdc_node_id.clone());

            // Read miner connect address from translator config if not cached.
            // Remote-aware: when the translator is managed on the remote host, the
            // miner-facing address lives on the REMOTE box, so we must advertise the
            // remote host (config.remote_host), never the local hostname.
            if self.connections_state.miner_connect_address.is_none() {
                let translator_remote = self.config.is_remote(ServiceId::Translator);
                let remote_host = self.config.remote_host.clone();
                self.connections_state.miner_connect_address =
                    read_translator_downstream_address(translator_remote, remote_host.as_deref());
            }

            // Authority pubkey: ONLY the JDC's SV2 authority key (base58, from
            // jdc-config.toml, surfaced via structured metrics), falling back to a
            // previously-cached JDC key. It must NEVER fall back to the mint's ecash
            // pubkey (wallet_state.node_info.authority_pubkey) — that is a secp256k1
            // ecash mint key (hex, 33 bytes), cryptographically unrelated to the SV2
            // authority key, and embedding it in a pairing invitation is wrong. When
            // the JDC key is unavailable (JDC not running locally / managed remotely),
            // this stays None so no invitation is generated with a bogus key.
            let authority_pubkey = self
                .structured_metrics
                .get(&ServiceId::Jdc)
                .and_then(|m| m.authority_pubkey.clone())
                .or_else(|| self.connections_state.authority_pubkey.clone());

            // Update cached state
            if node_id.is_some() {
                self.connections_state.jdc_node_id = node_id.clone();
            }
            if authority_pubkey.is_some() {
                self.connections_state.authority_pubkey = authority_pubkey.clone();
            }

            // --- Section: Quick Connect Info ---
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .inner_margin(12.0)
                .corner_radius(6.0)
                .show(ui, |ui| {
                    ui.heading("Quick Connect");
                    ui.add_space(4.0);
                    ui.label("Share these with new users to connect.");
                    ui.add_space(12.0);

                    // Mint Node ID
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Mint ID:").strong());
                        match &node_id {
                            Some(id) => {
                                let truncated = if id.len() > 24 {
                                    format!("{}...{}", &id[..12], &id[id.len() - 12..])
                                } else {
                                    id.clone()
                                };
                                ui.monospace(&truncated).on_hover_text(id);
                                if ui.small_button("Copy").clicked() {
                                    ui.ctx().copy_text(id.clone());
                                }
                            }
                            None => {
                                ui.colored_label(
                                    egui::Color32::from_rgb(158, 158, 158),
                                    "Waiting for Mint to start...",
                                );
                            }
                        }
                    });

                    ui.add_space(6.0);

                    // Miner Connect Address
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Miner Connect:").strong());
                        match &self.connections_state.miner_connect_address {
                            Some(addr) => {
                                ui.monospace(addr);
                                if ui.small_button("Copy").clicked() {
                                    ui.ctx().copy_text(addr.clone());
                                }
                            }
                            None => {
                                ui.colored_label(
                                    egui::Color32::from_rgb(158, 158, 158),
                                    "No translator config found",
                                );
                            }
                        }
                    });
                });

            ui.add_space(16.0);
            ui.separator();
            ui.add_space(12.0);

            // --- Section: JDC Iroh Node ID ---
            ui.heading("JDC Iroh Node ID");
            ui.add_space(4.0);

            match &node_id {
                Some(id) => {
                    ui.horizontal(|ui| {
                        ui.label("Node ID:");
                        let truncated = if id.len() > 24 {
                            format!("{}...{}", &id[..12], &id[id.len() - 12..])
                        } else {
                            id.clone()
                        };
                        ui.monospace(&truncated).on_hover_text(id);
                        if ui.small_button("Copy").clicked() {
                            ui.ctx().copy_text(id.clone());
                        }
                    });
                }
                None => {
                    ui.colored_label(
                        egui::Color32::from_rgb(158, 158, 158),
                        "Not available - start JDC or Mint with Iroh enabled",
                    );
                }
            }

            ui.add_space(12.0);

            // --- Section: Authority Public Key ---
            ui.heading("Authority Public Key");
            ui.add_space(4.0);

            match &authority_pubkey {
                Some(pubkey) => {
                    ui.horizontal(|ui| {
                        ui.label("Pubkey:");
                        let truncated = if pubkey.len() > 24 {
                            format!("{}...{}", &pubkey[..12], &pubkey[pubkey.len() - 12..])
                        } else {
                            pubkey.clone()
                        };
                        ui.monospace(&truncated).on_hover_text(pubkey);
                        if ui.small_button("Copy").clicked() {
                            ui.ctx().copy_text(pubkey.clone());
                        }
                    });
                }
                None => {
                    ui.colored_label(
                        egui::Color32::from_rgb(158, 158, 158),
                        "JDC authority key unavailable (JDC not running locally / \
                         managed remotely). The SV2 authority key comes only from a \
                         locally-running JDC; the mint ecash pubkey is not usable here.",
                    );
                }
            }

            ui.add_space(16.0);
            ui.separator();
            ui.add_space(12.0);

            // --- Section: Generate Invitation ---
            ui.heading("Generate Pair Invitation");
            ui.add_space(4.0);

            let can_generate = node_id.is_some() && authority_pubkey.is_some();

            if !can_generate {
                ui.colored_label(
                    egui::Color32::from_rgb(200, 150, 50),
                    "Requires both Node ID and Authority Pubkey to generate an invitation.",
                );
                ui.add_space(4.0);
            }

            ui.add_enabled_ui(can_generate, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Generate Invitation URI").clicked() {
                        if let (Some(nid), Some(pk)) = (&node_id, &authority_pubkey) {
                            let token = generate_pair_token();
                            let uri = format!("ehash://connect?ticket={}&pair={}&pubkey={}", nid, token, pk);
                            self.connections_state.invitation_uri = Some(uri);
                            self.connections_state.generated_at = Some(Instant::now());
                            self.connections_state.status_message = Some(
                                "Invitation generated. Note: token must be registered with the \
                                 running JDC for pairing to succeed."
                                    .to_string(),
                            );
                            // Clear any old QR texture so it regenerates
                            self.connections_state.qr_texture_name = None;
                        }
                    }

                    if let Some(generated_at) = self.connections_state.generated_at {
                        let elapsed = generated_at.elapsed().as_secs();
                        if elapsed >= PAIR_TOKEN_TTL_SECS {
                            ui.colored_label(egui::Color32::from_rgb(255, 80, 80), "⏱ Expired");
                        } else {
                            let remaining = PAIR_TOKEN_TTL_SECS - elapsed;
                            let mins = remaining / 60;
                            let secs = remaining % 60;
                            let color = if remaining <= 60 {
                                egui::Color32::from_rgb(255, 150, 50)
                            } else {
                                egui::Color32::from_rgb(100, 200, 100)
                            };
                            ui.colored_label(color, format!("⏱ {}:{:02}", mins, secs));
                        }
                        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
                    }
                });
            });

            ui.add_space(8.0);

            // Show generated invitation
            if let Some(ref uri) = self.connections_state.invitation_uri.clone() {
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .inner_margin(12.0)
                    .corner_radius(4.0)
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("Invitation URI").strong());
                        ui.add_space(4.0);

                        // Copyable text field
                        ui.horizontal(|ui| {
                            let truncated = if uri.len() > 60 {
                                format!("{}...{}", &uri[..30], &uri[uri.len() - 20..])
                            } else {
                                uri.clone()
                            };
                            ui.monospace(&truncated).on_hover_text(uri);
                            if ui.small_button("Copy URI").clicked() {
                                ui.ctx().copy_text(uri.clone());
                            }
                        });

                        ui.add_space(12.0);

                        // QR Code
                        render_qr_code(ui, uri);
                    });
            }

            // Status message
            if let Some(ref msg) = self.connections_state.status_message {
                ui.add_space(8.0);
                ui.colored_label(egui::Color32::from_rgb(200, 180, 50), msg);
            }

            ui.add_space(16.0);
            ui.separator();
            ui.add_space(12.0);

            // --- Section: Connected Miners ---
            ui.heading("Connected Miners");
            ui.add_space(4.0);

            // Pull connected miners count from JDC or Translator metrics
            let jdc_connected = self
                .structured_metrics
                .get(&ServiceId::Jdc)
                .and_then(|m| m.connected_miners);
            let translator_connected = self
                .structured_metrics
                .get(&ServiceId::Translator)
                .and_then(|m| m.connected_miners);

            let connected_count = jdc_connected.or(translator_connected);

            match connected_count {
                Some(n) => {
                    ui.label(format!("{} downstream miner(s) connected", n));
                }
                None => {
                    ui.colored_label(
                        egui::Color32::from_rgb(158, 158, 158),
                        "No connection data available. Start JDC or Translator to see miners.",
                    );
                }
            }

            if !self.connections_state.paired_peers.is_empty() {
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Paired Peers").strong());
                ui.add_space(4.0);

                for peer in &self.connections_state.paired_peers {
                    ui.horizontal(|ui| {
                        ui.label("\u{2022}");
                        let truncated = if peer.len() > 24 {
                            format!("{}...{}", &peer[..12], &peer[peer.len() - 12..])
                        } else {
                            peer.clone()
                        };
                        ui.monospace(&truncated).on_hover_text(peer);
                        if ui.small_button("Copy").clicked() {
                            ui.ctx().copy_text(peer.clone());
                        }
                    });
                }
            }
        });
    }
}

/// Parse the translator's downstream stratum config (`downstream_address` and
/// `downstream_port`) from `~/.local/share/ehash-translator/tproxy-config.toml`.
///
/// Returns `None` if the config file is missing or unreadable; otherwise
/// `Some((address, port))` where either field may be `None` if that key is
/// absent. NOTE: this file is LOCAL, so it only describes a locally-running
/// translator.
fn read_translator_downstream_config() -> Option<(Option<String>, Option<u16>)> {
    let home = std::env::var("HOME").ok()?;
    let config_path = PathBuf::from(&home).join(".local/share/ehash-translator/tproxy-config.toml");
    let contents = std::fs::read_to_string(&config_path).ok()?;

    let mut address: Option<String> = None;
    let mut port: Option<u16> = None;

    for line in contents.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("downstream_address") {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('=') {
                let val = rest.trim().trim_matches('"').trim_matches('\'');
                if !val.is_empty() {
                    address = Some(val.to_string());
                }
            }
        }
        if let Some(rest) = line.strip_prefix("downstream_port") {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('=') {
                let val = rest.trim().trim_matches('"').trim_matches('\'');
                port = val.parse().ok();
            }
        }
    }

    Some((address, port))
}

/// Extract the host portion of an SSH destination like `user@host` or `host`,
/// stripping any `user@` prefix so it can be used as a stratum host.
fn ssh_host_only(remote_host: &str) -> &str {
    remote_host.rsplit('@').next().unwrap_or(remote_host)
}

/// Build the miner-facing stratum connect address, aware of whether the
/// translator is managed on the remote host.
///
/// - Local translator: use the local config's `downstream_address`/port, falling
///   back to the local hostname when bound to `0.0.0.0`.
/// - Remote translator: the miner-facing endpoint is on the REMOTE box, so the
///   HOST must be `config.remote_host` (never the local hostname). The port comes
///   from the translator config if that config happens to be known locally,
///   otherwise the default `3333`.
fn read_translator_downstream_address(
    translator_remote: bool,
    remote_host: Option<&str>,
) -> Option<String> {
    if translator_remote {
        // The downstream config file is local-only; for a remote translator we
        // cannot trust a local hostname. Advertise the remote host address.
        let port = read_translator_downstream_config()
            .and_then(|(_addr, port)| port)
            .unwrap_or(3333);
        return match remote_host {
            Some(host) => Some(format!(
                "stratum+tcp://{}:{} (remote translator — connect to remote host)",
                ssh_host_only(host),
                port
            )),
            None => Some(
                "Translator is managed remotely, but no remote host is configured. \
                 Set config.remote_host to advertise the miner-connect address."
                    .to_string(),
            ),
        };
    }

    // No local config file at all ⇒ nothing to advertise for a local translator.
    let (address, port) = read_translator_downstream_config()?;

    let host = address.unwrap_or_else(|| "0.0.0.0".to_string());
    let port = port.unwrap_or(3333);

    // Use the machine's hostname for display when bound to all interfaces
    let display_host = if host == "0.0.0.0" {
        std::fs::read_to_string("/etc/hostname")
            .ok()
            .map(|h| h.trim().to_string())
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| "localhost".to_string())
    } else {
        host
    };

    Some(format!("stratum+tcp://{}:{}", display_host, port))
}

/// Generate a random 32-byte hex pair token.
fn generate_pair_token() -> String {
    let mut rng = rand::thread_rng();
    let bytes: [u8; 32] = rng.gen();
    hex::encode(bytes)
}

/// Render a QR code for the given data string as an egui image.
fn render_qr_code(ui: &mut egui::Ui, data: &str) {
    use qrcode::QrCode;

    let code = match QrCode::new(data.as_bytes()) {
        Ok(c) => c,
        Err(_) => {
            ui.colored_label(
                egui::Color32::from_rgb(255, 80, 80),
                "Failed to generate QR code",
            );
            return;
        }
    };

    let module_count = code.width();
    let colors = code.to_colors();

    // 4-module quiet zone per QR spec
    let quiet_zone = 4;
    let total_modules = module_count + quiet_zone * 2;

    // Scale: each module is scale x scale pixels
    let scale = 4usize;
    let img_size = total_modules * scale;

    let mut pixels = vec![egui::Color32::WHITE; img_size * img_size];

    for row_idx in 0..module_count {
        for col_idx in 0..module_count {
            let color = colors[row_idx * module_count + col_idx];
            let pixel_color = match color {
                qrcode::Color::Dark => egui::Color32::BLACK,
                qrcode::Color::Light => egui::Color32::WHITE,
            };

            let base_y = (row_idx + quiet_zone) * scale;
            let base_x = (col_idx + quiet_zone) * scale;

            for dy in 0..scale {
                for dx in 0..scale {
                    let py = base_y + dy;
                    let px = base_x + dx;
                    if py < img_size && px < img_size {
                        pixels[py * img_size + px] = pixel_color;
                    }
                }
            }
        }
    }

    let color_image = egui::ColorImage {
        size: [img_size, img_size],
        pixels,
    };

    let texture_id = format!("qr_code_{}", &data[..data.len().min(32)]);
    let texture = ui.ctx().load_texture(
        &texture_id,
        color_image,
        egui::TextureOptions::NEAREST,
    );

    let size = egui::vec2(200.0, 200.0);
    let image = egui::Image::from_texture(&texture).fit_to_exact_size(size);
    ui.add(image);
}
