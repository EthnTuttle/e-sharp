//! Pair Mobile view — generates and displays a QR code for mobile companion pairing.
//!
//! The QR encodes: `ehash://connect?ticket=<endpoint_id>&pair=<hex64>[&mint=<mint_node_id>]`

use eframe::egui;

use crate::ui::theme;

/// State for the pair mobile view.
#[cfg_attr(not(feature = "iroh-transport"), allow(dead_code))]
pub struct PairForm {
    /// The generated pairing URI string.
    pub qr_uri: Option<String>,
    /// The pair token (displayed for reference).
    pub pair_token: Option<String>,
    /// The node ticket / endpoint ID.
    pub node_ticket: Option<String>,
    /// Error message if generation failed.
    pub error: Option<String>,
    /// Cached QR texture handle (lazily created).
    texture: Option<egui::TextureHandle>,
    /// The URI that was rendered into the current texture (for cache invalidation).
    texture_uri: Option<String>,
}

impl Default for PairForm {
    fn default() -> Self {
        Self {
            qr_uri: None,
            pair_token: None,
            node_ticket: None,
            error: None,
            texture: None,
            texture_uri: None,
        }
    }
}

/// Generate a pair token via the admission policy (registered for validation),
/// or fall back to a random token if no service is available.
#[cfg(feature = "iroh-transport")]
fn generate_pair_token(pair_service: Option<&std::sync::Arc<crate::pair_service::PairServiceState>>) -> String {
    if let Some(service) = pair_service {
        // Use a blocking call since we're on the UI thread and this is fast (just RNG + insert)
        let rt = tokio::runtime::Handle::try_current();
        if let Ok(rt) = rt {
            return rt.block_on(service.generate_pair_token());
        }
    }
    // Fallback: generate unregistered token (won't validate but shows the UI)
    use rand::Rng;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill(&mut bytes);
    hex::encode(bytes)
}

/// Build the ehash connect URI.
#[cfg(feature = "iroh-transport")]
fn build_connect_uri(node_ticket: &str, pair_token: &str, mint_node_id: Option<&str>) -> String {
    let base = format!("ehash://connect?ticket={}&pair={}", node_ticket, pair_token);
    match mint_node_id {
        Some(mint) if !mint.is_empty() => format!("{}&mint={}", base, mint),
        _ => base,
    }
}

/// Generate a QR code as an egui ColorImage.
#[cfg(feature = "iroh-transport")]
fn qr_to_image(data: &str) -> Option<egui::ColorImage> {
    use qrcode::QrCode;

    let code = QrCode::new(data.as_bytes()).ok()?;
    let modules = code.to_colors();
    let width = code.width();

    // Scale factor: each QR module becomes scale x scale pixels
    let scale = 4usize;
    let img_size = width * scale;

    let mut pixels = Vec::with_capacity(img_size * img_size);
    for row in modules.chunks(width) {
        for _sy in 0..scale {
            for &module in row {
                let color = if module == qrcode::Color::Dark {
                    egui::Color32::BLACK
                } else {
                    egui::Color32::WHITE
                };
                for _sx in 0..scale {
                    pixels.push(color);
                }
            }
        }
    }

    Some(egui::ColorImage {
        size: [img_size, img_size],
        pixels,
    })
}

/// Generate pairing data using the live pair service (for registered tokens)
/// or falling back to key-file identity.
#[cfg(feature = "iroh-transport")]
fn generate_pairing(
    mint_node_id: Option<&str>,
    pair_service: Option<&std::sync::Arc<crate::pair_service::PairServiceState>>,
) -> Result<(String, String, String), String> {
    // Get the node ID from the running pair service (preferred) or from the key file
    let endpoint_id = if let Some(service) = pair_service {
        service.node_id.clone()
    } else {
        let config_dir = forge_iroh_config_dir();
        let key = ehash_iroh::load_or_generate_key(&config_dir)
            .map_err(|e| format!("Failed to load/generate Iroh identity: {}", e))?;
        key.public().to_string()
    };

    let pair_token = generate_pair_token(pair_service);
    let uri = build_connect_uri(&endpoint_id, &pair_token, mint_node_id);

    Ok((uri, pair_token, endpoint_id))
}

/// Get the config directory for forge's Iroh identity key.
#[cfg(feature = "iroh-transport")]
fn forge_iroh_config_dir() -> std::path::PathBuf {
    directories::BaseDirs::new()
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            std::path::PathBuf::from(home).join(".config")
        })
        .join("ehash-forge")
}

/// Render the pair mobile view.
///
/// `mint_node_id` is the optional mint Iroh node ID from forge's settings.
#[cfg(feature = "iroh-transport")]
pub fn render(
    ui: &mut egui::Ui,
    form: &mut PairForm,
    mint_node_id: Option<&str>,
    pair_service: Option<&std::sync::Arc<crate::pair_service::PairServiceState>>,
) {
    ui.heading("Pair Mobile");
    ui.add_space(8.0);
    ui.label("Scan this QR code with the ehash companion app to pair your mobile device.");
    ui.add_space(12.0);

    // Generate button (or regenerate)
    let label = if form.qr_uri.is_some() {
        "Regenerate QR"
    } else {
        "Generate Pairing QR"
    };

    if ui.button(label).clicked() {
        match generate_pairing(mint_node_id, pair_service) {
            Ok((uri, pair_token, node_ticket)) => {
                form.qr_uri = Some(uri);
                form.pair_token = Some(pair_token);
                form.node_ticket = Some(node_ticket);
                form.error = None;
                // Invalidate cached texture
                form.texture = None;
                form.texture_uri = None;
            }
            Err(e) => {
                form.error = Some(e);
                form.qr_uri = None;
                form.pair_token = None;
                form.node_ticket = None;
            }
        }
    }

    // Error display
    if let Some(ref err) = form.error {
        ui.add_space(8.0);
        ui.colored_label(theme::ERROR, err);
        return;
    }

    // QR display
    if let Some(ref uri) = form.qr_uri.clone() {
        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Render QR code as a texture
        let needs_render = form.texture.is_none()
            || form.texture_uri.as_deref() != Some(uri.as_str());

        if needs_render {
            if let Some(image) = qr_to_image(uri) {
                let texture = ui.ctx().load_texture(
                    "pair_qr",
                    image,
                    egui::TextureOptions::NEAREST,
                );
                form.texture = Some(texture);
                form.texture_uri = Some(uri.clone());
            }
        }

        if let Some(ref texture) = form.texture {
            let available = ui.available_width().min(ui.available_height()).min(300.0);
            let size = egui::Vec2::splat(available);
            ui.image(egui::load::SizedTexture::new(texture.id(), size));
        }

        ui.add_space(12.0);

        // Show the URI for manual copy
        ui.strong("Connect URI:");
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let short = if uri.len() > 80 {
                format!("{}...", &uri[..80])
            } else {
                uri.clone()
            };
            ui.monospace(short);
            theme::copy_button(ui, uri);
        });
        ui.add_space(8.0);

        // Show node ticket
        if let Some(ref ticket) = form.node_ticket {
            ui.strong("Node ID (ticket):");
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.monospace(ticket);
                theme::copy_button(ui, ticket);
            });
        }

        ui.add_space(4.0);

        // Show pair token
        if let Some(ref token) = form.pair_token {
            ui.strong("Pair Token:");
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.monospace(token);
                theme::copy_button(ui, token);
            });
        }

        ui.add_space(12.0);
        ui.weak("This token is single-use. Regenerate if pairing fails.");
    }
}

/// Fallback render when iroh-transport feature is not enabled.
#[cfg(not(feature = "iroh-transport"))]
pub fn render(ui: &mut egui::Ui, _form: &mut PairForm, _mint_node_id: Option<&str>) {
    ui.heading("Pair Mobile");
    ui.add_space(8.0);
    ui.colored_label(
        theme::WARNING,
        "Mobile pairing requires the 'iroh-transport' feature.\n\
         Rebuild with: cargo build --features iroh-transport",
    );
}
