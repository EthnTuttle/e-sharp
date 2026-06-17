use std::path::PathBuf;

use eframe::egui;

use crate::supervisor::discovery::{BinaryInfo, DiscoverySource};
use crate::supervisor::rpc_check::BitcoindStatus;
use crate::supervisor::systemd::UnitFileState;

/// Actions emitted by the wizard that the app dispatches as commands.
#[derive(Debug, Clone)]
pub enum WizardAction {
    DiscoverBinaries(Vec<String>),
    DetectCookiePath,
    TestBitcoindRpc { url: String, cookie_path: Option<PathBuf> },
    TestIrohConnection { node_id: String, relay_url: String },
    WriteAndLaunch {
        role: Role,
        operator_config: Option<crate::channels::OperatorMintConfig>,
        translator_binary: PathBuf,
        tunnel_binary: Option<PathBuf>,
        remote_node_id: String,
    },
    Complete,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Role {
    Miner,
    Operator,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WizardStep {
    Welcome,
    Binaries,
    Connection,
    Config,
    Launch,
}

impl WizardStep {
    pub fn index(&self) -> usize {
        match self {
            WizardStep::Welcome => 0,
            WizardStep::Binaries => 1,
            WizardStep::Connection => 2,
            WizardStep::Config => 3,
            WizardStep::Launch => 4,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            WizardStep::Welcome => "Welcome",
            WizardStep::Binaries => "Binaries",
            WizardStep::Connection => "Connection",
            WizardStep::Config => "Config",
            WizardStep::Launch => "Launch",
        }
    }

    pub const ALL: &[WizardStep] = &[
        WizardStep::Welcome,
        WizardStep::Binaries,
        WizardStep::Connection,
        WizardStep::Config,
        WizardStep::Launch,
    ];
}


/// Async operation status for UI display.
#[derive(Debug, Clone)]
pub enum AsyncStatus<T> {
    Idle,
    InProgress,
    Success(T),
    Failed(String),
}

impl<T> AsyncStatus<T> {
    pub fn is_success(&self) -> bool {
        matches!(self, AsyncStatus::Success(_))
    }

    pub fn is_idle(&self) -> bool {
        matches!(self, AsyncStatus::Idle)
    }
}

pub struct SetupWizard {
    pub step: WizardStep,
    pub role: Option<Role>,

    // Actions to be drained by the app
    pub actions: Vec<WizardAction>,

    // Step 2: Binary discovery
    pub mint_binary: AsyncStatus<BinaryInfo>,
    pub translator_binary: AsyncStatus<BinaryInfo>,
    pub tunnel_binary: AsyncStatus<BinaryInfo>,
    pub is_nixos: bool,
    pub manual_mint_path: String,
    pub manual_translator_path: String,
    pub manual_tunnel_path: String,

    // Step 3: Connection
    // Operator:
    pub bitcoind_rpc_url: String,
    pub bitcoind_cookie_path: String,
    pub bitcoind_status: AsyncStatus<BitcoindStatus>,
    // Miner:
    pub remote_node_id: String,
    pub remote_relay_url: String,
    pub remote_connection_status: AsyncStatus<()>,

    // Step 4: Configuration
    // SV2
    pub sv2_listen_host: String,
    pub sv2_listen_port: String,
    pub sv2_authority_secret_key: String,
    pub sv2_authority_public_key: String,
    pub sv2_max_connections: String,
    // Mint HTTP
    pub mint_listen_host: String,
    pub mint_listen_port: String,
    pub mint_name: String,
    pub mint_description: String,
    pub mint_base_reward: String,
    pub mint_block_bonus_multiplier: String,
    // Database
    pub db_path: String,

    // Step 5: Launch
    pub launch_status: Vec<(String, AsyncStatus<()>)>,

    // Detection info passed in
    pub mint_unit_state: UnitFileState,
    pub translator_unit_state: UnitFileState,
}

impl SetupWizard {
    pub fn new(mint_unit: UnitFileState, translator_unit: UnitFileState) -> Self {
        Self {
            step: WizardStep::Welcome,
            role: None,
            actions: Vec::new(),

            mint_binary: AsyncStatus::Idle,
            translator_binary: AsyncStatus::Idle,
            tunnel_binary: AsyncStatus::Idle,
            is_nixos: crate::supervisor::discovery::is_nixos(),
            manual_mint_path: String::new(),
            manual_translator_path: String::new(),
            manual_tunnel_path: String::new(),

            bitcoind_rpc_url: "http://127.0.0.1:8332".to_string(),
            bitcoind_cookie_path: String::new(),
            bitcoind_status: AsyncStatus::Idle,

            remote_node_id: String::new(),
            remote_relay_url: String::new(),
            remote_connection_status: AsyncStatus::Idle,

            sv2_listen_host: "0.0.0.0".to_string(),
            sv2_listen_port: "34266".to_string(),
            sv2_authority_secret_key: String::new(),
            sv2_authority_public_key: String::new(),
            sv2_max_connections: "4096".to_string(),
            mint_listen_host: "127.0.0.1".to_string(),
            mint_listen_port: "8092".to_string(),
            mint_name: "Ehash Mint".to_string(),
            mint_description: "Mining share ecash - proof of work, proof of payment".to_string(),
            mint_base_reward: "1000000".to_string(),
            mint_block_bonus_multiplier: "100".to_string(),
            db_path: "~/.local/share/ehash-mint/ehash-mint.db".to_string(),

            launch_status: Vec::new(),

            mint_unit_state: mint_unit,
            translator_unit_state: translator_unit,
        }
    }

    pub fn render(&mut self, ui: &mut egui::Ui) {
        ui.add_space(16.0);
        self.render_stepper(ui);
        ui.add_space(16.0);
        ui.separator();
        ui.add_space(12.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            match self.step {
                WizardStep::Welcome => self.render_welcome(ui),
                WizardStep::Binaries => self.render_binaries(ui),
                WizardStep::Connection => self.render_connection(ui),
                WizardStep::Config => self.render_config(ui),
                WizardStep::Launch => self.render_launch(ui),
            }

            ui.add_space(24.0);
            ui.separator();
            ui.add_space(8.0);
            self.render_navigation(ui);
            ui.add_space(16.0);
        });
    }

    pub fn render_stepper(&self, ui: &mut egui::Ui) {
        let current_idx = self.step.index();

        ui.horizontal(|ui| {
            ui.add_space(16.0);
            for (i, step) in WizardStep::ALL.iter().enumerate() {
                let is_current = i == current_idx;
                let is_done = i < current_idx;

                let label = format!("{} {}", i + 1, step.label());

                let text = if is_current {
                    egui::RichText::new(&label).strong().size(14.0)
                } else if is_done {
                    egui::RichText::new(&label)
                        .size(14.0)
                        .color(egui::Color32::from_rgb(100, 200, 100))
                } else {
                    egui::RichText::new(&label)
                        .size(14.0)
                        .color(egui::Color32::GRAY)
                };

                ui.label(text);

                if i < WizardStep::ALL.len() - 1 {
                    ui.label(
                        egui::RichText::new(" --- ")
                            .color(egui::Color32::DARK_GRAY)
                            .size(14.0),
                    );
                }
            }
        });
    }

    fn render_welcome(&mut self, ui: &mut egui::Ui) {
        ui.heading("Welcome to ehash Setup");
        ui.add_space(8.0);
        ui.label("This wizard will help you configure and launch the ehash service stack.");
        ui.add_space(16.0);

        // Detection summary
        ui.group(|ui| {
            ui.strong("Detection Summary");
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                let (icon, color) = unit_state_indicator(&self.mint_unit_state);
                ui.colored_label(color, icon);
                ui.label(format!("ehash-mint unit: {}", unit_state_text(&self.mint_unit_state)));
            });

            ui.horizontal(|ui| {
                let (icon, color) = unit_state_indicator(&self.translator_unit_state);
                ui.colored_label(color, icon);
                ui.label(format!(
                    "translator unit: {}",
                    unit_state_text(&self.translator_unit_state)
                ));
            });

            if self.is_nixos {
                ui.add_space(4.0);
                ui.colored_label(
                    egui::Color32::from_rgb(100, 180, 255),
                    "NixOS detected — binary paths may differ from standard Linux.",
                );
            }
        });

        ui.add_space(24.0);

        // Role selection
        ui.heading("Select your role");
        ui.add_space(8.0);
        ui.label("How will you use ehash?");
        ui.add_space(12.0);

        ui.horizontal(|ui| {
            // Miner card
            let miner_selected = self.role == Some(Role::Miner);
            let miner_frame = egui::Frame::new()
                .inner_margin(16.0)
                .corner_radius(8.0)
                .fill(if miner_selected {
                    egui::Color32::from_rgb(30, 50, 30)
                } else {
                    egui::Color32::from_rgb(30, 30, 35)
                })
                .stroke(if miner_selected {
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(100, 200, 100))
                } else {
                    egui::Stroke::new(1.0, egui::Color32::DARK_GRAY)
                });

            let miner_resp = miner_frame
                .show(ui, |ui| {
                    ui.set_min_width(200.0);
                    ui.strong(egui::RichText::new("Miner").size(16.0));
                    ui.add_space(8.0);
                    ui.label("Connect to a remote pool operator.");
                    ui.label("Runs: translator + iroh-tunnel");
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Best for: solo miners joining a pool")
                            .color(egui::Color32::GRAY),
                    );
                })
                .response;

            if miner_resp.interact(egui::Sense::click()).clicked() {
                self.role = Some(Role::Miner);
            }

            ui.add_space(16.0);

            // Operator card
            let op_selected = self.role == Some(Role::Operator);
            let op_frame = egui::Frame::new()
                .inner_margin(16.0)
                .corner_radius(8.0)
                .fill(if op_selected {
                    egui::Color32::from_rgb(30, 50, 30)
                } else {
                    egui::Color32::from_rgb(30, 30, 35)
                })
                .stroke(if op_selected {
                    egui::Stroke::new(2.0, egui::Color32::from_rgb(100, 200, 100))
                } else {
                    egui::Stroke::new(1.0, egui::Color32::DARK_GRAY)
                });

            let op_resp = op_frame
                .show(ui, |ui| {
                    ui.set_min_width(200.0);
                    ui.strong(egui::RichText::new("Operator").size(16.0));
                    ui.add_space(8.0);
                    ui.label("Run the full ehash mint and pool.");
                    ui.label("Runs: bitcoind + ehash-mint");
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Best for: pool operators with a Bitcoin node")
                            .color(egui::Color32::GRAY),
                    );
                })
                .response;

            if op_resp.interact(egui::Sense::click()).clicked() {
                self.role = Some(Role::Operator);
            }
        });
    }

    fn render_binaries(&mut self, ui: &mut egui::Ui) {
        ui.heading("Binary Discovery");
        ui.add_space(8.0);
        ui.label("Locating required binaries on your system.");
        ui.add_space(16.0);

        if self.is_nixos {
            ui.group(|ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(100, 180, 255),
                    "NixOS detected",
                );
                ui.label(
                    "Binaries are resolved from /run/current-system/sw/bin or nix-profile. \
                     If auto-detection fails, provide the path from your nix store.",
                );
            });
            ui.add_space(12.0);
        }

        // ehash-mint binary (both roles need it)
        self.render_binary_row(ui, "ehash-mint", BinarySlot::Mint);
        ui.add_space(8.0);

        // Miner-only binaries
        if self.role == Some(Role::Miner) {
            self.render_binary_row(ui, "ehash-translator", BinarySlot::Translator);
            ui.add_space(8.0);
            self.render_binary_row(ui, "iroh-tunnel", BinarySlot::Tunnel);
        }
    }

    fn render_binary_row(&mut self, ui: &mut egui::Ui, name: &str, slot: BinarySlot) {
        let is_success = match slot {
            BinarySlot::Mint => self.mint_binary.is_success(),
            BinarySlot::Translator => self.translator_binary.is_success(),
            BinarySlot::Tunnel => self.tunnel_binary.is_success(),
        };

        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.strong(name);
                ui.add_space(12.0);

                match slot {
                    BinarySlot::Mint => match &self.mint_binary {
                        AsyncStatus::Idle => {
                            ui.colored_label(egui::Color32::GRAY, "Not searched yet");
                        }
                        AsyncStatus::InProgress => {
                            ui.spinner();
                            ui.label("Searching...");
                        }
                        AsyncStatus::Success(info) => {
                            render_binary_found(ui, info);
                        }
                        AsyncStatus::Failed(err) => {
                            render_binary_not_found(ui, err);
                        }
                    },
                    BinarySlot::Translator => match &self.translator_binary {
                        AsyncStatus::Idle => {
                            ui.colored_label(egui::Color32::GRAY, "Not searched yet");
                        }
                        AsyncStatus::InProgress => {
                            ui.spinner();
                            ui.label("Searching...");
                        }
                        AsyncStatus::Success(info) => {
                            render_binary_found(ui, info);
                        }
                        AsyncStatus::Failed(err) => {
                            render_binary_not_found(ui, err);
                        }
                    },
                    BinarySlot::Tunnel => match &self.tunnel_binary {
                        AsyncStatus::Idle => {
                            ui.colored_label(egui::Color32::GRAY, "Not searched yet");
                        }
                        AsyncStatus::InProgress => {
                            ui.spinner();
                            ui.label("Searching...");
                        }
                        AsyncStatus::Success(info) => {
                            render_binary_found(ui, info);
                        }
                        AsyncStatus::Failed(err) => {
                            render_binary_not_found(ui, err);
                        }
                    },
                }
            });

            // Manual path override
            if !is_success {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Manual path:");
                    let manual_path = match slot {
                        BinarySlot::Mint => &mut self.manual_mint_path,
                        BinarySlot::Translator => &mut self.manual_translator_path,
                        BinarySlot::Tunnel => &mut self.manual_tunnel_path,
                    };
                    ui.text_edit_singleline(manual_path);
                });
            }
        });
    }

    fn render_connection(&mut self, ui: &mut egui::Ui) {
        match &self.role {
            Some(Role::Operator) => self.render_operator_connection(ui),
            Some(Role::Miner) => self.render_miner_connection(ui),
            None => {
                ui.label("No role selected. Go back to the Welcome step.");
            }
        }
    }

    fn render_operator_connection(&mut self, ui: &mut egui::Ui) {
        ui.heading("Bitcoind Connection");
        ui.add_space(8.0);
        ui.label("Configure the connection to your Bitcoin Core node.");
        ui.add_space(16.0);

        egui::Grid::new("bitcoind_form")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label("RPC URL:");
                ui.text_edit_singleline(&mut self.bitcoind_rpc_url);
                ui.end_row();

                ui.label("Cookie path:");
                ui.text_edit_singleline(&mut self.bitcoind_cookie_path);
                ui.end_row();
            });

        ui.add_space(8.0);

        ui.horizontal(|ui| {
            if ui.button("Test Connection").clicked() {
                self.bitcoind_status = AsyncStatus::InProgress;
                let cookie = if self.bitcoind_cookie_path.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(&self.bitcoind_cookie_path))
                };
                self.actions.push(WizardAction::TestBitcoindRpc {
                    url: self.bitcoind_rpc_url.clone(),
                    cookie_path: cookie,
                });
            }

            match &self.bitcoind_status {
                AsyncStatus::Idle => {}
                AsyncStatus::InProgress => {
                    ui.spinner();
                    ui.label("Connecting...");
                }
                AsyncStatus::Success(status) => {
                    ui.colored_label(
                        egui::Color32::from_rgb(100, 200, 100),
                        format!(
                            "Connected: chain={}, blocks={}, headers={}",
                            status.chain, status.blocks, status.headers
                        ),
                    );
                    if status.initial_block_download {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 200, 50),
                            format!(
                                "IBD in progress ({:.1}%)",
                                status.verification_progress * 100.0
                            ),
                        );
                    }
                }
                AsyncStatus::Failed(err) => {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 100, 100),
                        format!("Failed: {}", err),
                    );
                }
            }
        });

    }

    fn render_miner_connection(&mut self, ui: &mut egui::Ui) {
        ui.heading("Remote Pool Connection");
        ui.add_space(8.0);
        ui.label("Enter the connection details provided by your pool operator.");
        ui.add_space(16.0);

        egui::Grid::new("miner_conn_form")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label("Node ID:");
                ui.text_edit_singleline(&mut self.remote_node_id);
                ui.end_row();

                ui.label("Relay URL (optional):");
                ui.add(
                    egui::TextEdit::singleline(&mut self.remote_relay_url)
                        .hint_text("(optional — uses default relays if empty)"),
                );
                ui.end_row();
            });

        ui.add_space(8.0);

        ui.horizontal(|ui| {
            if ui.button("Test Connection").clicked() {
                self.remote_connection_status = AsyncStatus::InProgress;
                self.actions.push(WizardAction::TestIrohConnection {
                    node_id: self.remote_node_id.clone(),
                    relay_url: self.remote_relay_url.clone(),
                });
            }

            match &self.remote_connection_status {
                AsyncStatus::Idle => {}
                AsyncStatus::InProgress => {
                    ui.spinner();
                    ui.label("Connecting...");
                }
                AsyncStatus::Success(()) => {
                    ui.colored_label(
                        egui::Color32::from_rgb(100, 200, 100),
                        "Connected to pool",
                    );
                }
                AsyncStatus::Failed(err) => {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 100, 100),
                        format!("Failed: {}", err),
                    );
                }
            }
        });

        ui.add_space(12.0);
        ui.colored_label(
            egui::Color32::GRAY,
            "Connectivity: Iroh tunnel (NAT traversal)",
        );
    }

    fn render_config(&mut self, ui: &mut egui::Ui) {
        ui.heading("Mint Configuration");
        ui.add_space(8.0);
        ui.label("Configure ehash-mint settings. Defaults are pre-filled.");
        ui.add_space(16.0);

        // --- Authority Keys ---
        egui::CollapsingHeader::new("Authority Keys (SV2 Noise)")
            .default_open(true)
            .show(ui, |ui| {
                ui.add_space(4.0);
                if self.sv2_authority_secret_key.is_empty() {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 200, 50),
                        "No keys generated yet — click below to create a new keypair.",
                    );
                    ui.add_space(4.0);
                }

                if ui.button("Generate New Keypair").clicked() {
                    let (secret, public) = generate_noise_keypair();
                    self.sv2_authority_secret_key = secret;
                    self.sv2_authority_public_key = public;
                }

                ui.add_space(8.0);
                egui::Grid::new("keys_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Secret key:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.sv2_authority_secret_key)
                                .desired_width(450.0)
                                .password(true),
                        );
                        ui.end_row();

                        ui.label("Public key:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.sv2_authority_public_key)
                                .desired_width(450.0),
                        );
                        ui.end_row();
                    });
            });

        ui.add_space(12.0);

        // --- SV2 Listener ---
        egui::CollapsingHeader::new("SV2 Listener")
            .default_open(true)
            .show(ui, |ui| {
                egui::Grid::new("sv2_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Listen host:");
                        ui.text_edit_singleline(&mut self.sv2_listen_host);
                        ui.end_row();

                        ui.label("Listen port:");
                        ui.text_edit_singleline(&mut self.sv2_listen_port);
                        ui.end_row();

                        ui.label("Max connections:");
                        ui.text_edit_singleline(&mut self.sv2_max_connections);
                        ui.end_row();
                    });
            });

        ui.add_space(12.0);

        // --- Mint HTTP ---
        egui::CollapsingHeader::new("Mint HTTP API")
            .default_open(true)
            .show(ui, |ui| {
                egui::Grid::new("mint_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Listen host:");
                        ui.text_edit_singleline(&mut self.mint_listen_host);
                        ui.end_row();

                        ui.label("Listen port:");
                        ui.text_edit_singleline(&mut self.mint_listen_port);
                        ui.end_row();

                        ui.label("Name:");
                        ui.text_edit_singleline(&mut self.mint_name);
                        ui.end_row();

                        ui.label("Description:");
                        ui.text_edit_singleline(&mut self.mint_description);
                        ui.end_row();

                        ui.label("Base reward:");
                        ui.text_edit_singleline(&mut self.mint_base_reward);
                        ui.end_row();

                        ui.label("Block bonus multiplier:");
                        ui.text_edit_singleline(&mut self.mint_block_bonus_multiplier);
                        ui.end_row();
                    });
            });

        ui.add_space(12.0);

        // --- Database ---
        egui::CollapsingHeader::new("Database")
            .default_open(false)
            .show(ui, |ui| {
                egui::Grid::new("db_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Path:");
                        ui.text_edit_singleline(&mut self.db_path);
                        ui.end_row();
                    });
            });
    }

    fn render_launch(&mut self, ui: &mut egui::Ui) {
        ui.heading("Launch Services");
        ui.add_space(8.0);
        ui.label("Starting ehash services via systemd user units.");
        ui.add_space(16.0);

        if self.launch_status.is_empty() {
            ui.label("Press the button below to start all configured services.");
            ui.add_space(12.0);
            if ui.button("Launch Stack").clicked() {
                // Populate launch_status based on role
                let services = match &self.role {
                    Some(Role::Operator) => {
                        vec!["ehash-mint.service".to_string()]
                    }
                    Some(Role::Miner) => {
                        vec![
                            "iroh-tunnel.service".to_string(),
                            "ehash-translator.service".to_string(),
                        ]
                    }
                    None => vec![],
                };
                self.launch_status = services
                    .into_iter()
                    .map(|s| (s, AsyncStatus::InProgress))
                    .collect();

                // Build config based on role
                let mint_path = match &self.mint_binary {
                    AsyncStatus::Success(info) => info.path.clone(),
                    _ => PathBuf::from(&self.manual_mint_path),
                };
                let translator_path = match &self.translator_binary {
                    AsyncStatus::Success(info) => info.path.clone(),
                    _ => PathBuf::from(&self.manual_translator_path),
                };
                let tunnel_path = match &self.tunnel_binary {
                    AsyncStatus::Success(info) => Some(info.path.clone()),
                    _ if !self.manual_tunnel_path.is_empty() => {
                        Some(PathBuf::from(&self.manual_tunnel_path))
                    }
                    _ => None,
                };

                let operator_config = if self.role == Some(Role::Operator) {
                    let cookie = if self.bitcoind_cookie_path.is_empty() {
                        None
                    } else {
                        Some(PathBuf::from(&self.bitcoind_cookie_path))
                    };
                    Some(crate::channels::OperatorMintConfig {
                        mint_binary: mint_path,
                        bitcoind_rpc_url: self.bitcoind_rpc_url.clone(),
                        cookie_path: cookie,
                        sv2_listen_host: self.sv2_listen_host.clone(),
                        sv2_listen_port: self.sv2_listen_port.parse().unwrap_or(34266),
                        sv2_authority_secret_key: self.sv2_authority_secret_key.clone(),
                        sv2_authority_public_key: self.sv2_authority_public_key.clone(),
                        sv2_max_connections: self.sv2_max_connections.parse().unwrap_or(4096),
                        mint_listen_host: self.mint_listen_host.clone(),
                        mint_listen_port: self.mint_listen_port.parse().unwrap_or(8092),
                        mint_name: self.mint_name.clone(),
                        mint_description: self.mint_description.clone(),
                        mint_base_reward: self.mint_base_reward.parse().unwrap_or(1_000_000),
                        mint_block_bonus_multiplier: self
                            .mint_block_bonus_multiplier
                            .parse()
                            .unwrap_or(100),
                        db_path: self.db_path.clone(),
                    })
                } else {
                    None
                };

                self.actions.push(WizardAction::WriteAndLaunch {
                    role: self.role.clone().unwrap_or(Role::Operator),
                    operator_config,
                    translator_binary: translator_path,
                    tunnel_binary: tunnel_path,
                    remote_node_id: self.remote_node_id.clone(),
                });
            }
        } else {
            for (service_name, status) in &self.launch_status {
                ui.horizontal(|ui| {
                    match status {
                        AsyncStatus::Idle => {
                            ui.colored_label(egui::Color32::GRAY, "[ ]");
                        }
                        AsyncStatus::InProgress => {
                            ui.spinner();
                        }
                        AsyncStatus::Success(()) => {
                            ui.colored_label(
                                egui::Color32::from_rgb(100, 200, 100),
                                "[OK]",
                            );
                        }
                        AsyncStatus::Failed(err) => {
                            ui.colored_label(
                                egui::Color32::from_rgb(255, 100, 100),
                                "[FAIL]",
                            );
                            ui.label(err);
                        }
                    }
                    ui.label(service_name);
                });
            }

            // Check if all done
            let all_done = self.launch_status.iter().all(|(_, s)| {
                matches!(s, AsyncStatus::Success(_) | AsyncStatus::Failed(_))
            });
            if all_done {
                ui.add_space(12.0);
                let all_ok = self.launch_status.iter().all(|(_, s)| s.is_success());
                if all_ok {
                    ui.colored_label(
                        egui::Color32::from_rgb(100, 200, 100),
                        "All services started successfully!",
                    );
                    ui.add_space(8.0);
                    if ui.button("Finish Setup").clicked() {
                        self.actions.push(WizardAction::Complete);
                    }
                } else {
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 200, 50),
                        "Some services failed to start. Check logs for details.",
                    );
                    ui.add_space(8.0);
                    if ui.button("Finish Anyway").clicked() {
                        self.actions.push(WizardAction::Complete);
                    }
                }
            }
        }
    }

    fn render_navigation(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Back button
            if self.step != WizardStep::Welcome {
                let prev_label = match self.step {
                    WizardStep::Binaries => "Back to Welcome",
                    WizardStep::Connection => "Back to Binaries",
                    WizardStep::Config => "Back to Connection",
                    WizardStep::Launch => "Back to Config",
                    WizardStep::Welcome => unreachable!(),
                };
                if ui.button(format!("<- {}", prev_label)).clicked() {
                    self.go_back();
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Forward button
                if self.step != WizardStep::Launch {
                    let next_label = match self.step {
                        WizardStep::Welcome => "Continue to Binaries",
                        WizardStep::Binaries => "Continue to Connection",
                        WizardStep::Connection => "Continue to Config",
                        WizardStep::Config => "Continue to Launch",
                        WizardStep::Launch => unreachable!(),
                    };

                    let can_go = self.can_advance();
                    let button = egui::Button::new(format!("{} ->", next_label));
                    if ui.add_enabled(can_go, button).clicked() {
                        self.advance();
                    }

                    if !can_go {
                        ui.colored_label(egui::Color32::GRAY, self.advance_hint());
                    }
                }
            });
        });
    }

    pub fn can_advance(&self) -> bool {
        match self.step {
            WizardStep::Welcome => self.role.is_some(),
            WizardStep::Binaries => {
                let mint_ok = self.mint_binary.is_success() || !self.manual_mint_path.is_empty();
                if self.role == Some(Role::Miner) {
                    let translator_ok = self.translator_binary.is_success()
                        || !self.manual_translator_path.is_empty();
                    let tunnel_ok =
                        self.tunnel_binary.is_success() || !self.manual_tunnel_path.is_empty();
                    mint_ok && translator_ok && tunnel_ok
                } else {
                    mint_ok
                }
            }
            WizardStep::Connection => match &self.role {
                Some(Role::Operator) => self.bitcoind_status.is_success(),
                Some(Role::Miner) => {
                    !self.remote_node_id.is_empty()
                }
                None => false,
            },
            WizardStep::Config => self.validate_config().is_none(),
            WizardStep::Launch => false, // Terminal step
        }
    }

    fn advance_hint(&self) -> String {
        match self.step {
            WizardStep::Welcome => "Select a role to continue".to_string(),
            WizardStep::Binaries => "All required binaries must be located".to_string(),
            WizardStep::Connection => "Test your connection before continuing".to_string(),
            WizardStep::Config => {
                self.validate_config().unwrap_or_default()
            }
            WizardStep::Launch => String::new(),
        }
    }

    pub fn advance(&mut self) {
        let next = match self.step {
            WizardStep::Welcome => WizardStep::Binaries,
            WizardStep::Binaries => WizardStep::Connection,
            WizardStep::Connection => WizardStep::Config,
            WizardStep::Config => WizardStep::Launch,
            WizardStep::Launch => WizardStep::Launch,
        };

        // Trigger actions on step transitions
        if next == WizardStep::Binaries && self.step != WizardStep::Binaries {
            // Auto-trigger binary discovery based on role
            let names = match &self.role {
                Some(Role::Operator) => vec![
                    "ehash-mint".to_string(),
                ],
                Some(Role::Miner) => vec![
                    "ehash-mint".to_string(),
                    "ehash-translator".to_string(),
                    "iroh-tunnel".to_string(),
                ],
                None => vec![],
            };
            if !names.is_empty() {
                self.mint_binary = AsyncStatus::InProgress;
                if self.role == Some(Role::Miner) {
                    self.translator_binary = AsyncStatus::InProgress;
                    self.tunnel_binary = AsyncStatus::InProgress;
                }
                self.actions.push(WizardAction::DiscoverBinaries(names));
            }
        }

        if next == WizardStep::Connection && self.step != WizardStep::Connection {
            if self.role == Some(Role::Operator) && self.bitcoind_cookie_path.is_empty() {
                self.actions.push(WizardAction::DetectCookiePath);
            }
        }

        self.step = next;
    }

    pub fn go_back(&mut self) {
        self.step = match self.step {
            WizardStep::Welcome => WizardStep::Welcome,
            WizardStep::Binaries => WizardStep::Welcome,
            WizardStep::Connection => WizardStep::Binaries,
            WizardStep::Config => WizardStep::Connection,
            WizardStep::Launch => WizardStep::Config,
        };
    }

    /// Validate config fields. Returns None if valid, Some(error_message) if not.
    fn validate_config(&self) -> Option<String> {
        if self.role != Some(Role::Operator) {
            return None;
        }

        // Authority keys
        if self.sv2_authority_secret_key.is_empty() {
            return Some("Generate or provide authority keys".to_string());
        }
        if self.sv2_authority_secret_key.len() != 64
            || hex::decode(&self.sv2_authority_secret_key).is_err()
        {
            return Some("Secret key must be 64 hex characters (32 bytes)".to_string());
        }
        if self.sv2_authority_public_key.len() != 64
            || hex::decode(&self.sv2_authority_public_key).is_err()
        {
            return Some("Public key must be 64 hex characters (32 bytes)".to_string());
        }

        // SV2 port
        if self.sv2_listen_port.parse::<u16>().is_err() {
            return Some("SV2 port must be 1-65535".to_string());
        }

        // Max connections
        if self
            .sv2_max_connections
            .parse::<u32>()
            .map_or(true, |v| v == 0)
        {
            return Some("Max connections must be a positive number".to_string());
        }

        // Mint port
        if self.mint_listen_port.parse::<u16>().is_err() {
            return Some("Mint HTTP port must be 1-65535".to_string());
        }

        // Name
        if self.mint_name.trim().is_empty() {
            return Some("Mint name cannot be empty".to_string());
        }

        // Base reward
        if self
            .mint_base_reward
            .parse::<u64>()
            .map_or(true, |v| v == 0)
        {
            return Some("Base reward must be a positive number".to_string());
        }

        // Block bonus
        if self
            .mint_block_bonus_multiplier
            .parse::<u64>()
            .map_or(true, |v| v == 0)
        {
            return Some("Block bonus multiplier must be a positive number".to_string());
        }

        // DB path
        if self.db_path.trim().is_empty() {
            return Some("Database path cannot be empty".to_string());
        }

        None
    }
}

// --- Helpers ---

/// Generate a secp256k1 keypair for SV2 Noise authority.
/// Returns (secret_key_hex, public_key_hex) where public is x-only (32 bytes).
fn generate_noise_keypair() -> (String, String) {
    use secp256k1::{Secp256k1, SecretKey, XOnlyPublicKey};
    use std::io::Read;

    let secp = Secp256k1::new();

    let mut buf = [0u8; 32];
    let mut f = std::fs::File::open("/dev/urandom").expect("open /dev/urandom");
    f.read_exact(&mut buf).expect("read /dev/urandom");

    let sk = SecretKey::from_slice(&buf).expect("valid secret key");
    let keypair = secp256k1::Keypair::from_secret_key(&secp, &sk);
    let (xonly, _parity) = XOnlyPublicKey::from_keypair(&keypair);

    let secret_hex = hex::encode(sk.secret_bytes());
    let public_hex = hex::encode(xonly.serialize());

    (secret_hex, public_hex)
}

fn render_binary_found(ui: &mut egui::Ui, info: &BinaryInfo) {
    ui.colored_label(egui::Color32::from_rgb(100, 200, 100), "Found");
    ui.label(info.path.display().to_string());
    if let Some(ref ver) = info.version {
        ui.colored_label(egui::Color32::GRAY, format!("({})", ver));
    }
    ui.colored_label(
        egui::Color32::GRAY,
        format!("[{}]", discovery_source_label(&info.source)),
    );
}

fn render_binary_not_found(ui: &mut egui::Ui, err: &str) {
    ui.colored_label(egui::Color32::from_rgb(255, 100, 100), "Not found");
    ui.label(err);
}

enum BinarySlot {
    Mint,
    Translator,
    Tunnel,
}

fn unit_state_indicator(state: &UnitFileState) -> (&'static str, egui::Color32) {
    match state {
        UnitFileState::Enabled => ("[OK]", egui::Color32::from_rgb(100, 200, 100)),
        UnitFileState::Disabled => ("[--]", egui::Color32::from_rgb(255, 200, 50)),
        UnitFileState::NotFound => ("[??]", egui::Color32::from_rgb(255, 100, 100)),
        UnitFileState::Error(_) => ("[!!]", egui::Color32::from_rgb(255, 100, 100)),
    }
}

fn unit_state_text(state: &UnitFileState) -> &str {
    match state {
        UnitFileState::Enabled => "enabled",
        UnitFileState::Disabled => "disabled (installed but not enabled)",
        UnitFileState::NotFound => "not found",
        UnitFileState::Error(e) => e.as_str(),
    }
}

fn discovery_source_label(source: &DiscoverySource) -> &'static str {
    match source {
        DiscoverySource::Path => "PATH",
        DiscoverySource::NixProfile => "nix-profile",
        DiscoverySource::NixSystem => "NixOS system",
        DiscoverySource::CargoBin => "cargo",
        DiscoverySource::LocalBuild => "local build",
        DiscoverySource::Manual => "manual",
    }
}
