//! Translator view — monitor ehash-translator.service status and logs,
//! and manage JDC pairing via `ehash://connect` invitation URIs.

use eframe::egui;

use crate::translator::TranslatorStatus;
use crate::ui::theme;

/// Mutable state for the translator pairing form.
#[derive(Debug, Clone, Default)]
pub struct TranslatorForm {
    /// Text field contents for pasting an invitation URI.
    pub invitation_uri: String,
    /// Parsed JDC node ID extracted from the last successful pair action.
    pub paired_node_id: Option<String>,
    /// Status message after a pair attempt.
    pub status_message: Option<(String, bool)>,
}

/// Render the translator service monitor view.
pub fn render(
    ui: &mut egui::Ui,
    status: &TranslatorStatus,
    wallet_hpub: Option<&str>,
    form: &mut TranslatorForm,
) {
    ui.heading("Translator Monitor");
    ui.add_space(8.0);

    // Display wallet HPub
    match wallet_hpub {
        Some(hpub) => {
            ui.horizontal(|ui| {
                ui.strong("Your HPub:");
                ui.monospace(hpub);
            });
        }
        None => {
            ui.colored_label(theme::WARNING, "Your HPub: (wallet not loaded)");
        }
    }
    ui.add_space(8.0);

    // Service status indicator
    ui.horizontal(|ui| {
        let (color, label) = if status.active {
            (theme::SUCCESS, "RUNNING")
        } else if status.state == "unknown" {
            (theme::MUTED, "UNKNOWN")
        } else {
            (theme::ERROR, "STOPPED")
        };

        let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(12.0, 12.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 6.0, color);

        ui.strong(label);
        ui.label(format!("({})", status.state));
    });

    ui.add_space(8.0);

    // Share count
    if let Some(count) = status.share_count {
        ui.label(format!("Shares submitted: {}", count));
        ui.add_space(4.0);
    }

    // Error display
    if let Some(ref err) = status.error {
        ui.colored_label(theme::ERROR, format!("Error: {}", err));
        ui.add_space(8.0);
    }

    ui.separator();
    ui.add_space(8.0);

    // --- JDC Pairing Section ---
    ui.strong("JDC Pairing");
    ui.add_space(4.0);

    // Show currently paired node ID if available
    if let Some(ref node_id) = form.paired_node_id {
        ui.horizontal(|ui| {
            ui.label("Connected JDC:");
            ui.monospace(node_id);
        });
        ui.add_space(4.0);
    }

    ui.label("Paste an invitation URI from the JDC operator:");
    ui.add_space(2.0);

    let mut pair_clicked = false;
    ui.horizontal(|ui| {
        let text_edit = egui::TextEdit::singleline(&mut form.invitation_uri)
            .hint_text("ehash://connect?ticket=<node_id>&pair=<token>&pubkey=<pubkey>")
            .desired_width(ui.available_width() - 60.0);
        ui.add(text_edit);
        pair_clicked = ui.button("Pair").clicked();
    });
    if pair_clicked {
        handle_pair_action(form);
    }

    // Status message from pair attempt
    if let Some((ref msg, success)) = form.status_message {
        ui.add_space(4.0);
        let color = if success { theme::SUCCESS } else { theme::ERROR };
        ui.colored_label(color, msg);
    }

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(4.0);

    // Recent logs
    ui.strong("Recent Logs");
    ui.add_space(4.0);

    if status.recent_logs.is_empty() {
        ui.label("No log output available.");
    } else {
        egui::ScrollArea::vertical()
            .max_height(400.0)
            .show(ui, |ui| {
                for line in &status.recent_logs {
                    ui.monospace(line);
                }
            });
    }
}

/// Validate and store the parsed invitation URI.
///
/// For now this only validates the URI format and stores the node ID.
/// Full async pairing (sending the token to the translator daemon) will
/// be added in a follow-up.
fn handle_pair_action(form: &mut TranslatorForm) {
    let uri = form.invitation_uri.trim();
    if uri.is_empty() {
        form.status_message = Some(("Paste an invitation URI first.".to_string(), false));
        return;
    }

    match parse_invitation_uri(uri) {
        Ok((node_id, _token, _pubkey)) => {
            form.paired_node_id = Some(node_id.clone());
            form.status_message = Some((
                format!("Paired with JDC node: {}...", &node_id[..node_id.len().min(16)]),
                true,
            ));
            form.invitation_uri.clear();
        }
        Err(e) => {
            form.status_message = Some((format!("Invalid URI: {}", e), false));
        }
    }
}

/// Parse an `ehash://connect` invitation URI into (node_id, pair_token, authority_pubkey).
///
/// Accepts the standard format: `ehash://connect?ticket=<node_id>&pair=<token>&pubkey=<pubkey>`
/// Also accepts the legacy `ehash-pair://<node_id>/<token>/<pubkey>` format as a fallback.
///
/// Mirrors the logic from the translator config and JDC iroh_admin modules.
fn parse_invitation_uri(uri: &str) -> Result<(String, String, String), String> {
    // Try standard ehash://connect format first
    if uri.starts_with("ehash://connect") {
        return parse_standard_uri(uri);
    }

    // Legacy fallback: ehash-pair://<node_id>/<token>/<pubkey>
    if uri.starts_with("ehash-pair://") {
        return parse_legacy_uri(uri);
    }

    Err("URI must start with ehash://connect or ehash-pair://".to_string())
}

/// Parse the standard `ehash://connect?ticket=...&pair=...&pubkey=...` format.
fn parse_standard_uri(uri: &str) -> Result<(String, String, String), String> {
    let query_start = uri.find('?').ok_or_else(|| {
        "ehash://connect URI missing query parameters".to_string()
    })?;
    let query = &uri[query_start + 1..];

    let mut ticket = None;
    let mut pair = None;
    let mut pubkey = None;

    for param in query.split('&') {
        if let Some((key, value)) = param.split_once('=') {
            match key {
                "ticket" => ticket = Some(value.to_string()),
                "pair" => pair = Some(value.to_string()),
                "pubkey" => pubkey = Some(value.to_string()),
                _ => {}
            }
        }
    }

    let node_id = ticket.ok_or_else(|| "missing 'ticket' query parameter".to_string())?;
    let pair_token = pair.ok_or_else(|| "missing 'pair' query parameter".to_string())?;
    let authority_pubkey = pubkey.ok_or_else(|| "missing 'pubkey' query parameter".to_string())?;

    validate_parsed_fields(&node_id, &pair_token, &authority_pubkey)?;
    Ok((node_id, pair_token, authority_pubkey))
}

/// Parse the legacy `ehash-pair://<node_id>/<token>/<pubkey>` format.
fn parse_legacy_uri(uri: &str) -> Result<(String, String, String), String> {
    let stripped = uri
        .strip_prefix("ehash-pair://")
        .ok_or_else(|| "URI must start with ehash-pair://".to_string())?;

    let parts: Vec<&str> = stripped.split('/').collect();
    if parts.len() != 3 {
        return Err(format!(
            "expected 3 path segments (node_id/token/pubkey), got {}",
            parts.len()
        ));
    }

    let node_id = parts[0].to_string();
    let pair_token = parts[1].to_string();
    let authority_pubkey = parts[2].to_string();

    validate_parsed_fields(&node_id, &pair_token, &authority_pubkey)?;
    Ok((node_id, pair_token, authority_pubkey))
}

/// Validate the parsed node_id, pair_token, and authority_pubkey fields.
fn validate_parsed_fields(
    node_id: &str,
    pair_token: &str,
    authority_pubkey: &str,
) -> Result<(), String> {
    if node_id.is_empty() {
        return Err("node_id cannot be empty".to_string());
    }
    if pair_token.len() != 64 {
        return Err(format!(
            "pair token must be 64 hex chars, got {}",
            pair_token.len()
        ));
    }
    if authority_pubkey.is_empty() {
        return Err("authority_pubkey cannot be empty".to_string());
    }
    Ok(())
}
