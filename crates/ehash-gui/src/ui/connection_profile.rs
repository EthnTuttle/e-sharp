//! Connection profile management UI for SSH remote transport.
//!
//! Provides structs for storing connection profiles and egui widgets
//! for managing them (list, add, edit, remove, test).

use serde::{Deserialize, Serialize};

/// Authentication method for SSH connections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthMethod {
    /// Use the system SSH agent (default, no extra config needed).
    Agent,
    /// Use an SSH key file at the given path.
    KeyFile(String),
    /// Password stored in the system keyring (referenced by credential_id).
    Keyring,
}

impl Default for AuthMethod {
    fn default() -> Self {
        Self::Agent
    }
}

impl AuthMethod {
    pub fn display_name(&self) -> &'static str {
        match self {
            AuthMethod::Agent => "SSH Agent",
            AuthMethod::KeyFile(_) => "Key File",
            AuthMethod::Keyring => "Keyring Password",
        }
    }

    pub const ALL: &[&'static str] = &["SSH Agent", "Key File", "Keyring Password"];

    pub fn index(&self) -> usize {
        match self {
            AuthMethod::Agent => 0,
            AuthMethod::KeyFile(_) => 1,
            AuthMethod::Keyring => 2,
        }
    }
}

/// A saved SSH connection profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionProfile {
    /// Human-readable name for this profile.
    pub name: String,
    /// Remote hostname or IP.
    pub host: String,
    /// SSH port (default 22).
    #[serde(default = "default_ssh_port")]
    pub port: u16,
    /// Remote username.
    pub user: String,
    /// Authentication method.
    #[serde(default)]
    pub auth_method: AuthMethod,
    /// Optional credential identifier (for keyring lookups).
    #[serde(default)]
    pub credential_id: Option<String>,
}

fn default_ssh_port() -> u16 {
    22
}

impl Default for ConnectionProfile {
    fn default() -> Self {
        Self {
            name: String::new(),
            host: String::new(),
            port: 22,
            user: std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .unwrap_or_default(),
            auth_method: AuthMethod::Agent,
            credential_id: None,
        }
    }
}

/// Transient UI state for the connection profile editor.
pub struct ConnectionProfileUi {
    /// Which profile index is selected (None = none selected).
    pub selected: Option<usize>,
    /// Whether the editor form is showing.
    pub editing: bool,
    /// The profile currently being edited (work-in-progress).
    pub draft: ConnectionProfile,
    /// Auth method combo index (for the dropdown).
    pub auth_method_idx: usize,
    /// Key file path buffer (for KeyFile auth editing).
    pub key_file_buf: String,
    /// Status of the last connection test.
    pub test_status: TestStatus,
}

/// Result of a connection test attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestStatus {
    Idle,
    Testing,
    Success,
    Failed(String),
}

impl Default for ConnectionProfileUi {
    fn default() -> Self {
        Self {
            selected: None,
            editing: false,
            draft: ConnectionProfile::default(),
            auth_method_idx: 0,
            key_file_buf: String::new(),
            test_status: TestStatus::Idle,
        }
    }
}

impl ConnectionProfileUi {
    /// Render the connection profiles list panel.
    pub fn render_connection_profiles(
        &mut self,
        ui: &mut eframe::egui::Ui,
        profiles: &mut Vec<ConnectionProfile>,
    ) {
        ui.heading("Connection Profiles");
        ui.separator();

        let mut remove_idx: Option<usize> = None;

        for (idx, profile) in profiles.iter().enumerate() {
            let is_selected = self.selected == Some(idx);
            let label = format!("{} ({}@{}:{})", profile.name, profile.user, profile.host, profile.port);

            ui.horizontal(|ui| {
                if ui.selectable_label(is_selected, &label).clicked() {
                    self.selected = Some(idx);
                }
                if ui.small_button("Edit").clicked() {
                    self.selected = Some(idx);
                    self.begin_edit(profile);
                }
                if ui.small_button("Remove").clicked() {
                    remove_idx = Some(idx);
                }
            });
        }

        if let Some(idx) = remove_idx {
            profiles.remove(idx);
            if self.selected == Some(idx) {
                self.selected = None;
                self.editing = false;
            } else if let Some(sel) = self.selected {
                if sel > idx {
                    self.selected = Some(sel - 1);
                }
            }
        }

        ui.separator();

        if ui.button("+ Add Profile").clicked() {
            self.selected = None;
            self.draft = ConnectionProfile::default();
            self.auth_method_idx = 0;
            self.key_file_buf.clear();
            self.editing = true;
            self.test_status = TestStatus::Idle;
        }

        if self.editing {
            ui.separator();
            let action = self.render_connection_form(ui);
            match action {
                FormAction::None => {}
                FormAction::Save => {
                    let profile = self.finalize_draft();
                    if let Some(idx) = self.selected {
                        if idx < profiles.len() {
                            profiles[idx] = profile;
                        }
                    } else {
                        profiles.push(profile);
                        self.selected = Some(profiles.len() - 1);
                    }
                    self.editing = false;
                }
                FormAction::Cancel => {
                    self.editing = false;
                    self.test_status = TestStatus::Idle;
                }
                FormAction::TestConnection => {
                    self.test_status = TestStatus::Testing;
                    // The actual async test is triggered by the caller checking test_status.
                }
            }
        }
    }

    /// Render the connection profile edit form. Returns the user action.
    fn render_connection_form(&mut self, ui: &mut eframe::egui::Ui) -> FormAction {
        let mut action = FormAction::None;

        ui.heading("Edit Profile");

        eframe::egui::Grid::new("connection_profile_form")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label("Name:");
                ui.text_edit_singleline(&mut self.draft.name);
                ui.end_row();

                ui.label("Host:");
                ui.text_edit_singleline(&mut self.draft.host);
                ui.end_row();

                ui.label("Port:");
                let mut port_str = self.draft.port.to_string();
                if ui.text_edit_singleline(&mut port_str).changed() {
                    if let Ok(p) = port_str.parse::<u16>() {
                        self.draft.port = p;
                    }
                }
                ui.end_row();

                ui.label("User:");
                ui.text_edit_singleline(&mut self.draft.user);
                ui.end_row();

                ui.label("Auth:");
                eframe::egui::ComboBox::from_id_salt("auth_method")
                    .selected_text(AuthMethod::ALL[self.auth_method_idx])
                    .show_ui(ui, |ui| {
                        for (i, name) in AuthMethod::ALL.iter().enumerate() {
                            if ui.selectable_value(&mut self.auth_method_idx, i, *name).clicked() {
                                // Update auth method when selection changes
                            }
                        }
                    });
                ui.end_row();

                // Show key file path if KeyFile is selected
                if self.auth_method_idx == 1 {
                    ui.label("Key path:");
                    ui.text_edit_singleline(&mut self.key_file_buf);
                    ui.end_row();
                }

                // Show credential ID if Keyring is selected
                if self.auth_method_idx == 2 {
                    ui.label("Credential ID:");
                    let cred = self.draft.credential_id.get_or_insert_with(String::new);
                    ui.text_edit_singleline(cred);
                    ui.end_row();
                }
            });

        ui.separator();

        ui.horizontal(|ui| {
            if ui.button("Save").clicked() {
                action = FormAction::Save;
            }
            if ui.button("Cancel").clicked() {
                action = FormAction::Cancel;
            }
            if ui.button("Test Connection").clicked() {
                action = FormAction::TestConnection;
            }
        });

        // Show test status
        match &self.test_status {
            TestStatus::Idle => {}
            TestStatus::Testing => {
                ui.spinner();
                ui.label("Testing connection...");
            }
            TestStatus::Success => {
                ui.colored_label(eframe::egui::Color32::GREEN, "Connection successful");
            }
            TestStatus::Failed(msg) => {
                ui.colored_label(eframe::egui::Color32::RED, format!("Failed: {}", msg));
            }
        }

        action
    }

    /// Begin editing an existing profile.
    fn begin_edit(&mut self, profile: &ConnectionProfile) {
        self.draft = profile.clone();
        self.auth_method_idx = profile.auth_method.index();
        self.key_file_buf = match &profile.auth_method {
            AuthMethod::KeyFile(path) => path.clone(),
            _ => String::new(),
        };
        self.editing = true;
        self.test_status = TestStatus::Idle;
    }

    /// Finalize the draft into a ConnectionProfile with the correct auth method.
    fn finalize_draft(&self) -> ConnectionProfile {
        let mut profile = self.draft.clone();
        profile.auth_method = match self.auth_method_idx {
            0 => AuthMethod::Agent,
            1 => AuthMethod::KeyFile(self.key_file_buf.clone()),
            2 => AuthMethod::Keyring,
            _ => AuthMethod::Agent,
        };
        profile
    }

    /// Get the currently selected profile from the list.
    pub fn get_selected<'a>(&self, profiles: &'a [ConnectionProfile]) -> Option<&'a ConnectionProfile> {
        self.selected.and_then(|idx| profiles.get(idx))
    }

    /// Returns the draft profile for testing (host/user/port).
    pub fn test_target(&self) -> (String, String, u16) {
        let draft = self.finalize_draft();
        (draft.host, draft.user, draft.port)
    }
}

/// Actions that the form can request.
#[derive(Debug, Clone, PartialEq, Eq)]
enum FormAction {
    None,
    Save,
    Cancel,
    TestConnection,
}
