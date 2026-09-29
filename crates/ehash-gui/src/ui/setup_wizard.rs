use std::path::{Path, PathBuf};

use eframe::egui;

use crate::channels::{BitcoinIpcDiagnosis, JdcConfig, JdcMode, JdcTpType, JdcUpstream, MinerTranslatorConfig, TrancheEntry, TranchePreset, TranslatorUpstream};
use crate::supervisor::discovery::{BinaryInfo, DiscoverySource};
use crate::supervisor::rpc_check::BitcoindStatus;
use crate::supervisor::systemd::UnitFileState;

// ---------------------------------------------------------------------------
// Preflight validation types
// ---------------------------------------------------------------------------

/// Result of a single preflight check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreflightStatus {
    Pass,
    Warn,
    Fail,
}

/// A single preflight check result with a human-readable message.
#[derive(Debug, Clone)]
pub struct PreflightResult {
    pub status: PreflightStatus,
    pub message: String,
}

/// Actions emitted by the wizard that the app dispatches as commands.
#[derive(Debug, Clone)]
pub enum WizardAction {
    DiscoverBinaries(Vec<String>),
    DetectCookiePath,
    TestBitcoindRpc { url: String, cookie_path: Option<PathBuf> },
    TestIrohConnection { node_id: String, relay_url: String },
    TestTpConnection { address: String },
    TestTpIpc { network: String, data_dir: String },
    CheckBitcoinIpc { network: String, data_dir: String },
    EnableBitcoinIpc { service_path: PathBuf, bitcoin_node_bin: PathBuf },
    RestartBitcoinNode,
    WriteAndLaunch {
        role: Role,
        operator_config: Option<crate::channels::OperatorMintConfig>,
        jdc_config: Option<JdcConfig>,
        translator_config: Option<MinerTranslatorConfig>,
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

/// Editable tranche entry for the wizard form (all strings for text editing).
#[derive(Debug, Clone)]
pub struct TrancheEntryForm {
    pub floor: String,
    pub ceiling: String,
    pub base_reward: String,
    pub weight: String,
}

impl TrancheEntryForm {
    pub fn to_entry(&self) -> Option<TrancheEntry> {
        Some(TrancheEntry {
            floor: self.floor.parse().ok()?,
            ceiling: self.ceiling.parse().ok()?,
            base_reward: self.base_reward.parse().ok()?,
            weight: self.weight.parse().ok()?,
        })
    }
}

pub struct SetupWizard {
    pub step: WizardStep,
    pub role: Option<Role>,

    // Actions to be drained by the app
    pub actions: Vec<WizardAction>,

    // Step 2: Binary discovery
    pub mint_binary: AsyncStatus<BinaryInfo>,
    pub jdc_binary: AsyncStatus<BinaryInfo>,
    pub translator_binary: AsyncStatus<BinaryInfo>,
    pub tunnel_binary: AsyncStatus<BinaryInfo>,
    pub is_nixos: bool,
    pub manual_mint_path: String,
    pub manual_jdc_path: String,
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

    // Step 4: Configuration (Miner)
    pub miner_upstream_selection: u8, // 0 = local JDC, 1 = remote tunnel
    pub miner_jdc_port: String,
    pub miner_jdc_authority_pubkey: String,
    pub miner_upstream_authority_pubkey: String,
    pub miner_hpub: String,
    pub miner_downstream_port: String,
    pub miner_wallet_status: AsyncStatus<String>,

    // Step 4: Configuration (Operator)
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

    // Tranche configuration
    pub tranche_preset: TranchePreset,
    pub tranche_entries: Vec<TrancheEntryForm>,

    // JDC Configuration (Operator only)
    pub tp_connection_status: AsyncStatus<()>,
    pub ipc_diagnosis: Option<BitcoinIpcDiagnosis>,
    pub ipc_enable_status: AsyncStatus<()>,
    pub jdc_listen_port: String,
    pub jdc_authority_secret_key: String,
    pub jdc_authority_public_key: String,
    pub jdc_mode: JdcMode,
    pub jdc_tp_address: String,
    pub jdc_tp_type_selection: u8, // 0 = Sv2Tp, 1 = BitcoinCoreIpc
    pub jdc_tp_network: String,
    pub jdc_tp_data_dir: String,
    pub jdc_upstreams: Vec<JdcUpstreamEntry>,

    // Step 5: Launch
    pub launch_status: Vec<(String, AsyncStatus<()>)>,

    // Detection info passed in
    pub mint_unit_state: UnitFileState,
    pub translator_unit_state: UnitFileState,
}

impl SetupWizard {
    pub fn new(mint_unit: UnitFileState, translator_unit: UnitFileState) -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        let mint_config_path = PathBuf::from(&home).join(".local/share/ehash-mint/config.toml");
        let jdc_config_path = PathBuf::from(&home).join(".local/share/ehash-jdc/jdc-config.toml");

        let mint_keys = detect_keys_from_config(&mint_config_path);
        let jdc_keys = detect_keys_from_config(&jdc_config_path);

        let (sv2_secret, sv2_public) = match mint_keys {
            Some(k) => (k.secret, k.public),
            None => (String::new(), String::new()),
        };
        let (jdc_secret, jdc_public) = match jdc_keys {
            Some(k) => (k.secret, k.public),
            None => (String::new(), String::new()),
        };

        let detected_upstreams = detect_upstreams_from_config(&jdc_config_path);
        let detected_mode = detect_jdc_mode_from_config(&jdc_config_path);

        Self {
            step: WizardStep::Welcome,
            role: None,
            actions: Vec::new(),

            mint_binary: AsyncStatus::Idle,
            jdc_binary: AsyncStatus::Idle,
            translator_binary: AsyncStatus::Idle,
            tunnel_binary: AsyncStatus::Idle,
            is_nixos: crate::supervisor::discovery::is_nixos(),
            manual_mint_path: String::new(),
            manual_jdc_path: String::new(),
            manual_translator_path: String::new(),
            manual_tunnel_path: String::new(),

            bitcoind_rpc_url: "http://127.0.0.1:8332".to_string(),
            bitcoind_cookie_path: String::new(),
            bitcoind_status: AsyncStatus::Idle,

            remote_node_id: String::new(),
            remote_relay_url: String::new(),
            remote_connection_status: AsyncStatus::Idle,

            miner_upstream_selection: detect_miner_upstream_default(),
            miner_jdc_port: "34265".to_string(),
            miner_jdc_authority_pubkey: detect_jdc_authority_pubkey().unwrap_or_default(),
            miner_upstream_authority_pubkey: String::new(),
            miner_hpub: detect_wallet_hpub().unwrap_or_default(),
            miner_downstream_port: "3333".to_string(),
            miner_wallet_status: match detect_wallet_hpub() {
                Some(hpub) => AsyncStatus::Success(hpub),
                None => AsyncStatus::Idle,
            },

            sv2_listen_host: "0.0.0.0".to_string(),
            sv2_listen_port: "34266".to_string(),
            sv2_authority_secret_key: sv2_secret,
            sv2_authority_public_key: sv2_public,
            sv2_max_connections: "4096".to_string(),
            mint_listen_host: "127.0.0.1".to_string(),
            mint_listen_port: "8092".to_string(),
            mint_name: "Ehash Mint".to_string(),
            mint_description: "Mining share ecash - proof of work, proof of payment".to_string(),
            mint_base_reward: "1000".to_string(),
            mint_block_bonus_multiplier: "100".to_string(),
            db_path: "~/.local/share/ehash-mint/ehash-mint.db".to_string(),

            tranche_preset: TranchePreset::Mainnet5Tier,
            tranche_entries: mainnet_5tier_forms(),

            tp_connection_status: AsyncStatus::Idle,
            ipc_diagnosis: None,
            ipc_enable_status: AsyncStatus::Idle,
            jdc_listen_port: "34265".to_string(),
            jdc_authority_secret_key: jdc_secret,
            jdc_authority_public_key: jdc_public,
            jdc_mode: detected_mode.unwrap_or(JdcMode::FullTemplate),
            jdc_tp_address: "127.0.0.1:8442".to_string(),
            jdc_tp_type_selection: 1,
            jdc_tp_network: "mainnet".to_string(),
            jdc_tp_data_dir: "~/.local/share/bitcoin".to_string(),
            jdc_upstreams: if detected_upstreams.is_empty() {
                vec![JdcUpstreamEntry::default()]
            } else {
                detected_upstreams
            },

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
                ui.set_min_width(400.0);
                ui.strong(egui::RichText::new("Miner").size(16.0));
                ui.add_space(8.0);
                ui.label(
                    "Point your hashrate at an ehash pool operator over an encrypted \
                     Stratum V2 tunnel. The translator converts your miner's work into SV2 \
                     messages, and iroh-tunnel punches through NATs so you can connect to \
                     any operator without port forwarding.",
                );
                ui.add_space(8.0);
                ui.label("Runs: ehash-translator + iroh-tunnel");
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Best for: miners who want to earn ecash shares from a remote pool"
                    )
                    .color(egui::Color32::GRAY),
                );
            })
            .response;

        if miner_resp.interact(egui::Sense::click()).clicked() {
            self.role = Some(Role::Miner);
        }

        ui.add_space(12.0);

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
                ui.set_min_width(400.0);
                ui.strong(egui::RichText::new("Operator").size(16.0));
                ui.add_space(8.0);
                ui.label(
                    "Run your own ehash mint backed by a Bitcoin Core node. The mint issues \
                     ecash tokens to connected miners proportional to their submitted shares, \
                     and the JDC (Job Declarator Client) manages template distribution and \
                     upstream pool connections using the full Stratum V2 protocol.",
                );
                ui.add_space(8.0);
                ui.label("Runs: bitcoind + ehash-mint + ehash-jdc");
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Best for: pool operators who want to run an ecash-native mining pool"
                    )
                    .color(egui::Color32::GRAY),
                );
            })
            .response;

        if op_resp.interact(egui::Sense::click()).clicked() {
            self.role = Some(Role::Operator);
        }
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

        // Operator: also needs JDC
        if self.role == Some(Role::Operator) {
            self.render_binary_row(ui, "ehash-jdc", BinarySlot::Jdc);
            ui.add_space(8.0);
        }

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
            BinarySlot::Jdc => self.jdc_binary.is_success(),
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
                    BinarySlot::Jdc => match &self.jdc_binary {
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
                        BinarySlot::Jdc => &mut self.manual_jdc_path,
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
        ui.heading("Upstream Connection");
        ui.add_space(8.0);
        ui.label("Choose how the translator connects to the pool.");
        ui.add_space(16.0);

        // --- Upstream type selection ---
        ui.radio_value(
            &mut self.miner_upstream_selection,
            0,
            "Local JDC (ehash-jdc running on this machine)",
        );
        ui.radio_value(
            &mut self.miner_upstream_selection,
            1,
            "Remote pool via Iroh tunnel",
        );

        ui.add_space(16.0);

        if self.miner_upstream_selection == 0 {
            // --- Local JDC ---
            ui.group(|ui| {
                ui.strong("Local JDC Connection");
                ui.add_space(8.0);
                egui::Grid::new("miner_jdc_conn_form")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("JDC port:");
                        ui.text_edit_singleline(&mut self.miner_jdc_port);
                        ui.end_row();

                        ui.label("Authority pubkey:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.miner_jdc_authority_pubkey)
                                .desired_width(450.0)
                                .hint_text("(from JDC config)"),
                        );
                        ui.end_row();
                    });

                ui.add_space(8.0);
                ui.colored_label(
                    egui::Color32::GRAY,
                    format!("Will connect to 127.0.0.1:{}", self.miner_jdc_port),
                );
            });
        } else {
            // --- Remote tunnel ---
            ui.group(|ui| {
                ui.strong("Remote Pool via Iroh Tunnel");
                ui.add_space(8.0);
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

                        ui.label("Pool authority pubkey:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.miner_upstream_authority_pubkey)
                                .desired_width(450.0)
                                .hint_text("(from pool operator)"),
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

                ui.add_space(4.0);
                ui.colored_label(
                    egui::Color32::GRAY,
                    "Connectivity: Iroh tunnel (NAT traversal)",
                );
            });
        }
    }

    fn render_config(&mut self, ui: &mut egui::Ui) {
        if self.role == Some(Role::Miner) {
            self.render_miner_config(ui);
            return;
        }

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
                        "No keys found — click below to create a new keypair.",
                    );
                    ui.add_space(4.0);
                } else {
                    ui.colored_label(
                        egui::Color32::from_rgb(100, 200, 100),
                        "Keys loaded from previous install.",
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

        ui.add_space(12.0);

        // --- Difficulty Tranches ---
        egui::CollapsingHeader::new("Difficulty Tranches")
            .default_open(true)
            .show(ui, |ui| {
                ui.label("Configure difficulty bands for share classification and token issuance.");
                ui.add_space(8.0);

                // Preset selector
                ui.horizontal(|ui| {
                    ui.label("Preset:");
                    ui.radio_value(&mut self.tranche_preset, TranchePreset::Mainnet5Tier, "Balanced (5-tier)");
                    ui.radio_value(&mut self.tranche_preset, TranchePreset::AggressiveLuck, "Aggressive luck");
                    ui.radio_value(&mut self.tranche_preset, TranchePreset::FlatIssuance, "Flat issuance");
                    ui.radio_value(&mut self.tranche_preset, TranchePreset::Simple3Tier, "Simple (3-tier)");
                });
                ui.horizontal(|ui| {
                    ui.add_space(48.0);
                    ui.radio_value(&mut self.tranche_preset, TranchePreset::SingleCatchAll, "Single (dev)");
                    ui.radio_value(&mut self.tranche_preset, TranchePreset::Custom, "Custom");
                });

                {
                    let new_entries = match &self.tranche_preset {
                        TranchePreset::Mainnet5Tier => Some(mainnet_5tier_forms()),
                        TranchePreset::AggressiveLuck => Some(aggressive_luck_forms()),
                        TranchePreset::FlatIssuance => Some(flat_issuance_forms()),
                        TranchePreset::Simple3Tier => Some(simple_3tier_forms()),
                        TranchePreset::SingleCatchAll => Some(single_catchall_forms()),
                        TranchePreset::Custom => None,
                    };
                    if let Some(entries) = new_entries {
                        if entries.len() != self.tranche_entries.len()
                            || entries.iter().zip(self.tranche_entries.iter()).any(|(a, b)| {
                                a.floor != b.floor || a.ceiling != b.ceiling
                                    || a.base_reward != b.base_reward || a.weight != b.weight
                            })
                        {
                            self.tranche_entries = entries;
                        }
                    }
                }

                ui.add_space(8.0);

                // Tranche table
                egui::Grid::new("tranche_grid")
                    .num_columns(5)
                    .spacing([8.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("Floor");
                        ui.strong("Ceiling");
                        ui.strong("Base Reward");
                        ui.strong("Weight");
                        ui.strong("");
                        ui.end_row();

                        let is_custom = self.tranche_preset == TranchePreset::Custom;
                        let mut remove_idx = None;

                        for (i, entry) in self.tranche_entries.iter_mut().enumerate() {
                            if is_custom {
                                ui.add(egui::TextEdit::singleline(&mut entry.floor).desired_width(60.0));
                                ui.add(egui::TextEdit::singleline(&mut entry.ceiling).desired_width(60.0));
                                ui.add(egui::TextEdit::singleline(&mut entry.base_reward).desired_width(80.0));
                                ui.add(egui::TextEdit::singleline(&mut entry.weight).desired_width(50.0));
                                if ui.small_button("X").clicked() {
                                    remove_idx = Some(i);
                                }
                            } else {
                                ui.label(&entry.floor);
                                ui.label(&entry.ceiling);
                                ui.label(&entry.base_reward);
                                ui.label(&entry.weight);
                                ui.label("");
                            }
                            ui.end_row();
                        }

                        if let Some(idx) = remove_idx {
                            self.tranche_entries.remove(idx);
                        }
                    });

                if self.tranche_preset == TranchePreset::Custom {
                    ui.add_space(4.0);
                    if ui.button("+ Add Tranche").clicked() {
                        let last_ceiling = self.tranche_entries.last()
                            .map(|e| e.ceiling.clone())
                            .unwrap_or_else(|| "0.0".to_string());
                        self.tranche_entries.push(TrancheEntryForm {
                            floor: last_ceiling,
                            ceiling: "100.0".into(),
                            base_reward: "1000".into(),
                            weight: "1".into(),
                        });
                    }
                }

                ui.add_space(4.0);
                ui.colored_label(
                    egui::Color32::GRAY,
                    "Ratio = share_difficulty / assigned_share_target. Observed range: 0 to 50+.",
                );
            });

        if self.role == Some(Role::Operator) {
            ui.add_space(24.0);
            ui.separator();
            ui.add_space(12.0);
            ui.heading("JDC Configuration");
            ui.add_space(8.0);
            ui.label("Configure the Job Declarator Client that connects miners to this mint.");
            ui.add_space(16.0);

            // --- JDC Mode ---
            egui::CollapsingHeader::new("JDC Mode")
                .default_open(true)
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    for mode in &[JdcMode::FullTemplate, JdcMode::CoinbaseOnly, JdcMode::SoloMining, JdcMode::PoolMining] {
                        ui.radio_value(&mut self.jdc_mode, mode.clone(), mode.description());
                    }
                });

            ui.add_space(12.0);

            // --- JDC Keys ---
            egui::CollapsingHeader::new("JDC Authority Keys")
                .default_open(true)
                .show(ui, |ui| {
                    ui.add_space(4.0);
                    if self.jdc_authority_secret_key.is_empty() {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 200, 50),
                            "No JDC keys found — click below to create a new keypair.",
                        );
                        ui.add_space(4.0);
                    } else {
                        ui.colored_label(
                            egui::Color32::from_rgb(100, 200, 100),
                            "JDC keys loaded from previous install.",
                        );
                        ui.add_space(4.0);
                    }

                    if ui.button("Generate JDC Keypair").clicked() {
                        let (secret, public) = generate_noise_keypair();
                        self.jdc_authority_secret_key = secret;
                        self.jdc_authority_public_key = public;
                    }

                    ui.add_space(8.0);
                    egui::Grid::new("jdc_keys_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Listen port:");
                            ui.text_edit_singleline(&mut self.jdc_listen_port);
                            ui.end_row();

                            ui.label("Secret key:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.jdc_authority_secret_key)
                                    .desired_width(450.0)
                                    .password(true),
                            );
                            ui.end_row();

                            ui.label("Public key:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.jdc_authority_public_key)
                                    .desired_width(450.0),
                            );
                            ui.end_row();
                        });
                });

            ui.add_space(12.0);

            // --- Template Provider ---
            egui::CollapsingHeader::new("Template Provider")
                .default_open(true)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.jdc_tp_type_selection, 0, "SV2 Template Provider");
                        ui.radio_value(&mut self.jdc_tp_type_selection, 1, "Bitcoin Core IPC");
                    });
                    ui.add_space(8.0);
                    egui::Grid::new("jdc_tp_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            if self.jdc_tp_type_selection == 0 {
                                ui.label("TP address:");
                                ui.text_edit_singleline(&mut self.jdc_tp_address);
                                ui.end_row();
                            } else {
                                ui.label("Network:");
                                ui.text_edit_singleline(&mut self.jdc_tp_network);
                                ui.end_row();

                                ui.label("Data dir:");
                                ui.text_edit_singleline(&mut self.jdc_tp_data_dir);
                                ui.end_row();
                            }
                        });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let label = if self.jdc_tp_type_selection == 0 {
                            "Test SV2 Connection"
                        } else {
                            "Test IPC Socket"
                        };
                        if ui.button(label).clicked() {
                            self.tp_connection_status = AsyncStatus::InProgress;
                            if self.jdc_tp_type_selection == 0 {
                                self.actions.push(WizardAction::TestTpConnection {
                                    address: self.jdc_tp_address.clone(),
                                });
                            } else {
                                self.actions.push(WizardAction::TestTpIpc {
                                    network: self.jdc_tp_network.clone(),
                                    data_dir: self.jdc_tp_data_dir.clone(),
                                });
                                self.actions.push(WizardAction::CheckBitcoinIpc {
                                    network: self.jdc_tp_network.clone(),
                                    data_dir: self.jdc_tp_data_dir.clone(),
                                });
                            }
                        }

                        match &self.tp_connection_status {
                            AsyncStatus::Idle => {}
                            AsyncStatus::InProgress => {
                                ui.spinner();
                                ui.label("Connecting...");
                            }
                            AsyncStatus::Success(()) => {
                                ui.colored_label(
                                    egui::Color32::from_rgb(100, 200, 100),
                                    "Template provider reachable",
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

                    // IPC diagnosis and fix prompt
                    if self.jdc_tp_type_selection == 1 {
                        if let Some(ref diagnosis) = self.ipc_diagnosis {
                            ui.add_space(8.0);
                            match diagnosis {
                                BitcoinIpcDiagnosis::SocketReady => {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(100, 200, 100),
                                        "IPC socket detected.",
                                    );
                                }
                                BitcoinIpcDiagnosis::NeedsSwitch { service_path: _, bitcoin_node_bin } => {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(255, 200, 50),
                                        "bitcoind.service found but not using bitcoin-node (IPC requires bitcoin-node).",
                                    );
                                    ui.label(format!(
                                        "bitcoin-node available at: {}",
                                        bitcoin_node_bin.display()
                                    ));
                                    ui.add_space(4.0);
                                    match &self.ipc_enable_status {
                                        AsyncStatus::Idle => {
                                            if let BitcoinIpcDiagnosis::NeedsSwitch { service_path, bitcoin_node_bin } = diagnosis.clone() {
                                                if ui.button("Update service to use bitcoin-node").clicked() {
                                                    self.ipc_enable_status = AsyncStatus::InProgress;
                                                    self.actions.push(WizardAction::EnableBitcoinIpc {
                                                        service_path,
                                                        bitcoin_node_bin,
                                                    });
                                                }
                                            }
                                        }
                                        AsyncStatus::InProgress => {
                                            ui.spinner();
                                            ui.label("Updating service...");
                                        }
                                        AsyncStatus::Success(()) => {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(100, 200, 100),
                                                "Service updated.",
                                            );
                                            if ui.button("Restart bitcoin-node").clicked() {
                                                self.actions.push(WizardAction::RestartBitcoinNode);
                                            }
                                        }
                                        AsyncStatus::Failed(err) => {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(255, 100, 100),
                                                format!("Failed to update: {}", err),
                                            );
                                        }
                                    }
                                }
                                BitcoinIpcDiagnosis::NoServiceFound => {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(255, 200, 50),
                                        "No bitcoind.service or bitcoin-node.service found.",
                                    );
                                }
                                BitcoinIpcDiagnosis::NotIpcCapable { service_path } => {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(255, 100, 100),
                                        format!(
                                            "Service at {} does not include an IPC-capable bitcoin-node binary.",
                                            service_path.display()
                                        ),
                                    );
                                }
                            }
                        }
                    }
                });

            ui.add_space(12.0);

            // --- Upstreams ---
            if self.jdc_mode != JdcMode::SoloMining {
                egui::CollapsingHeader::new("Upstream Pools")
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.label("Configure pool/JDS servers the JDC connects to for mining work.");
                        if self.jdc_upstreams.iter().any(|u| !u.authority_pubkey.is_empty()) {
                            ui.colored_label(
                                egui::Color32::from_rgb(100, 200, 100),
                                "Upstreams loaded from previous config.",
                            );
                        }
                        ui.add_space(8.0);

                        let mut remove_idx = None;
                        for (i, upstream) in self.jdc_upstreams.iter_mut().enumerate() {
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.strong(format!("Upstream #{}", i + 1));
                                    if ui.small_button("Remove").clicked() {
                                        remove_idx = Some(i);
                                    }
                                });
                                egui::Grid::new(format!("jdc_upstream_{}", i))
                                    .num_columns(2)
                                    .spacing([12.0, 4.0])
                                    .show(ui, |ui| {
                                        ui.label("Pool address:");
                                        ui.text_edit_singleline(&mut upstream.pool_address);
                                        ui.end_row();

                                        ui.label("Pool port:");
                                        ui.text_edit_singleline(&mut upstream.pool_port);
                                        ui.end_row();

                                        ui.label("JDS address:");
                                        ui.text_edit_singleline(&mut upstream.jds_address);
                                        ui.end_row();

                                        ui.label("JDS port:");
                                        ui.text_edit_singleline(&mut upstream.jds_port);
                                        ui.end_row();

                                        ui.label("Authority pubkey:");
                                        ui.text_edit_singleline(&mut upstream.authority_pubkey);
                                        ui.end_row();

                                        ui.label("User identity:");
                                        ui.text_edit_singleline(&mut upstream.user_identity);
                                        ui.end_row();
                                    });
                            });
                            ui.add_space(4.0);
                        }
                        if let Some(idx) = remove_idx {
                            self.jdc_upstreams.remove(idx);
                        }

                        if ui.button("+ Add Upstream").clicked() {
                            self.jdc_upstreams.push(JdcUpstreamEntry::default());
                        }
                    });

                ui.add_space(12.0);
            }

            // --- ehash-mint connection (derived) ---
            egui::CollapsingHeader::new("ehash-mint Connection (auto-derived)")
                .default_open(false)
                .show(ui, |ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(100, 180, 255),
                        "These values are derived from the mint configuration above.",
                    );
                    ui.add_space(4.0);
                    egui::Grid::new("jdc_mint_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Mint address:");
                            ui.label(&self.sv2_listen_host);
                            ui.end_row();

                            ui.label("Mint port:");
                            ui.label(&self.sv2_listen_port);
                            ui.end_row();

                            ui.label("Mint authority pubkey:");
                            let pk_display = if self.sv2_authority_public_key.len() > 16 {
                                format!(
                                    "{}...{}",
                                    &self.sv2_authority_public_key[..8],
                                    &self.sv2_authority_public_key[self.sv2_authority_public_key.len()-8..]
                                )
                            } else {
                                self.sv2_authority_public_key.clone()
                            };
                            ui.label(pk_display);
                            ui.end_row();
                        });
                });
        }
    }

    fn render_miner_config(&mut self, ui: &mut egui::Ui) {
        ui.heading("Translator Configuration");
        ui.add_space(8.0);
        ui.label("Configure the SV1→SV2 translator that connects your miner to the pool.");
        ui.add_space(16.0);

        // --- Wallet / hpub ---
        egui::CollapsingHeader::new("Miner Identity (hpub)")
            .default_open(true)
            .show(ui, |ui| {
                ui.add_space(4.0);
                match &self.miner_wallet_status {
                    AsyncStatus::Success(hpub) => {
                        ui.colored_label(
                            egui::Color32::from_rgb(100, 200, 100),
                            "Wallet found — hpub loaded automatically.",
                        );
                        ui.add_space(4.0);
                        ui.monospace(hpub);
                    }
                    _ => {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 200, 50),
                            "No wallet found at ~/.ehash/wallet.json",
                        );
                        ui.add_space(8.0);
                        if ui.button("Create Wallet").clicked() {
                            match create_wallet() {
                                Ok(hpub) => {
                                    self.miner_hpub = hpub.clone();
                                    self.miner_wallet_status = AsyncStatus::Success(hpub);
                                }
                                Err(e) => {
                                    self.miner_wallet_status = AsyncStatus::Failed(e);
                                }
                            }
                        }
                    }
                }
                ui.add_space(8.0);
                egui::Grid::new("miner_hpub_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("hpub (user_identity):");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.miner_hpub)
                                .desired_width(450.0)
                                .hint_text("hpub1q..."),
                        );
                        ui.end_row();
                    });
            });

        ui.add_space(12.0);

        // --- Downstream (miner-facing) ---
        egui::CollapsingHeader::new("Downstream (Miner-Facing)")
            .default_open(false)
            .show(ui, |ui| {
                egui::Grid::new("miner_downstream_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Listen port:");
                        ui.text_edit_singleline(&mut self.miner_downstream_port);
                        ui.end_row();
                    });
                ui.add_space(4.0);
                ui.colored_label(
                    egui::Color32::GRAY,
                    "Point your SV1 miner at this port (default: 3333).",
                );
            });
    }

    fn render_launch(&mut self, ui: &mut egui::Ui) {
        ui.heading("Launch Services");
        ui.add_space(8.0);
        ui.label("Starting ehash services via systemd user units.");
        ui.add_space(16.0);

        // --- Preflight checklist ---
        let preflight_results = self.run_preflight_checks();
        let has_failures = preflight_results
            .iter()
            .any(|r| r.status == PreflightStatus::Fail);

        ui.group(|ui| {
            ui.strong("Preflight Checks");
            ui.add_space(4.0);
            for result in &preflight_results {
                ui.horizontal(|ui| {
                    let (icon, color) = match result.status {
                        PreflightStatus::Pass => {
                            ("[PASS]", egui::Color32::from_rgb(100, 200, 100))
                        }
                        PreflightStatus::Warn => {
                            ("[WARN]", egui::Color32::from_rgb(255, 200, 50))
                        }
                        PreflightStatus::Fail => {
                            ("[FAIL]", egui::Color32::from_rgb(255, 100, 100))
                        }
                    };
                    ui.colored_label(color, icon);
                    ui.label(&result.message);
                });
            }
        });

        ui.add_space(12.0);

        if has_failures {
            ui.colored_label(
                egui::Color32::from_rgb(255, 100, 100),
                "Fix the failing checks above before launching.",
            );
            ui.add_space(8.0);
        }

        if self.launch_status.is_empty() {
            let button = egui::Button::new("Launch Stack");
            if ui.add_enabled(!has_failures, button).clicked() {
                // Populate launch_status based on role
                let services = match &self.role {
                    Some(Role::Operator) => {
                        vec![
                            "ehash-mint.service".to_string(),
                            "ehash-jdc.service".to_string(),
                        ]
                    }
                    Some(Role::Miner) => {
                        let mut svcs = Vec::new();
                        if self.miner_upstream_selection == 1 {
                            svcs.push("iroh-tunnel.service".to_string());
                        }
                        svcs.push("ehash-translator.service".to_string());
                        svcs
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
                        mint_base_reward: self.mint_base_reward.parse().unwrap_or(1_000),
                        mint_block_bonus_multiplier: self
                            .mint_block_bonus_multiplier
                            .parse()
                            .unwrap_or(100),
                        db_path: self.db_path.clone(),
                        tranche_preset: self.tranche_preset.clone(),
                        tranches: self.tranche_entries.iter()
                            .filter_map(|e| e.to_entry())
                            .collect(),
                    })
                } else {
                    None
                };

                let jdc_config = if self.role == Some(Role::Operator) {
                    let jdc_path = match &self.jdc_binary {
                        AsyncStatus::Success(info) => info.path.clone(),
                        _ => PathBuf::from(&self.manual_jdc_path),
                    };
                    let tp_type = if self.jdc_tp_type_selection == 0 {
                        JdcTpType::Sv2Tp { address: self.jdc_tp_address.clone() }
                    } else {
                        JdcTpType::BitcoinCoreIpc {
                            version: crate::channels::DEFAULT_BITCOIN_CORE_IPC_VERSION,
                            network: self.jdc_tp_network.clone(),
                            data_dir: self.jdc_tp_data_dir.clone(),
                        }
                    };
                    let upstreams = self.jdc_upstreams.iter().map(|u| JdcUpstream {
                        authority_pubkey: u.authority_pubkey.clone(),
                        pool_address: u.pool_address.clone(),
                        pool_port: u.pool_port.parse().unwrap_or(3333),
                        jds_address: u.jds_address.clone(),
                        jds_port: u.jds_port.parse().unwrap_or(3334),
                        user_identity: u.user_identity.clone(),
                    }).collect();
                    // Derive mint connection from operator config
                    let mint_address = if self.sv2_listen_host == "0.0.0.0" {
                        "127.0.0.1".to_string()
                    } else {
                        self.sv2_listen_host.clone()
                    };
                    Some(JdcConfig {
                        jdc_binary: jdc_path,
                        listening_address: format!("0.0.0.0:{}", self.jdc_listen_port),
                        authority_public_key: self.jdc_authority_public_key.clone(),
                        authority_secret_key: self.jdc_authority_secret_key.clone(),
                        mode: self.jdc_mode.clone(),
                        tp_type,
                        mint_address,
                        mint_port: self.sv2_listen_port.parse().unwrap_or(34266),
                        mint_authority_pubkey: self.sv2_authority_public_key.clone(),
                        upstreams,
                    })
                } else {
                    None
                };

                let translator_config = if self.role == Some(Role::Miner) {
                    let upstream = if self.miner_upstream_selection == 0 {
                        TranslatorUpstream::LocalJdc {
                            port: self.miner_jdc_port.parse().unwrap_or(34265),
                            authority_pubkey: self.miner_jdc_authority_pubkey.clone(),
                        }
                    } else {
                        TranslatorUpstream::RemoteTunnel {
                            tunnel_port: 33333,
                            authority_pubkey: self.miner_upstream_authority_pubkey.clone(),
                        }
                    };
                    Some(MinerTranslatorConfig {
                        translator_binary: translator_path.clone(),
                        upstream,
                        user_identity: self.miner_hpub.clone(),
                        downstream_port: self.miner_downstream_port.parse().unwrap_or(3333),
                    })
                } else {
                    None
                };

                self.actions.push(WizardAction::WriteAndLaunch {
                    role: self.role.clone().unwrap_or(Role::Operator),
                    operator_config,
                    jdc_config,
                    translator_config,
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
                    let jdc_ok = self.jdc_binary.is_success() || !self.manual_jdc_path.is_empty();
                    mint_ok && jdc_ok
                }
            }
            WizardStep::Connection => match &self.role {
                Some(Role::Operator) => self.bitcoind_status.is_success(),
                Some(Role::Miner) => {
                    if self.miner_upstream_selection == 0 {
                        self.miner_jdc_port.parse::<u16>().is_ok()
                    } else {
                        !self.remote_node_id.is_empty()
                    }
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
                    "ehash-jdc".to_string(),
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
                if self.role == Some(Role::Operator) {
                    self.jdc_binary = AsyncStatus::InProgress;
                }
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
        if self.role == Some(Role::Miner) {
            if self.miner_hpub.trim().is_empty() {
                return Some("hpub (miner identity) is required".to_string());
            }
            if self.miner_downstream_port.parse::<u16>().is_err() {
                return Some("Downstream port must be 1-65535".to_string());
            }
            if self.miner_upstream_selection == 0 {
                if self.miner_jdc_port.parse::<u16>().is_err() {
                    return Some("JDC port must be 1-65535".to_string());
                }
            }
            return None;
        }

        if self.role != Some(Role::Operator) {
            return None;
        }

        // Authority keys
        if self.sv2_authority_secret_key.is_empty() {
            return Some("Generate or provide authority keys".to_string());
        }
        if bs58::decode(&self.sv2_authority_secret_key)
            .with_check(None)
            .into_vec()
            .map_or(true, |v| v.len() != 32)
        {
            return Some("Secret key must be a valid Base58Check-encoded 32-byte key".to_string());
        }
        if bs58::decode(&self.sv2_authority_public_key)
            .with_check(None)
            .into_vec()
            .map_or(true, |v| v.len() != 34)
        {
            return Some("Public key must be a valid Base58Check-encoded key".to_string());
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

    // ------------------------------------------------------------------
    // Preflight validation — runs before launch to catch known footguns
    // ------------------------------------------------------------------

    /// Run all preflight checks relevant to the currently selected role.
    /// Returns a list of results; a `Fail` means the launch button should be
    /// disabled.
    pub fn run_preflight_checks(&self) -> Vec<PreflightResult> {
        match &self.role {
            Some(Role::Operator) => self.preflight_operator(),
            Some(Role::Miner) => self.preflight_miner(),
            None => vec![PreflightResult {
                status: PreflightStatus::Fail,
                message: "No role selected".to_string(),
            }],
        }
    }

    fn preflight_operator(&self) -> Vec<PreflightResult> {
        let mut results = Vec::new();

        // 1. Mint authority keys must be valid Base58Check
        results.push(self.check_base58check_key(
            &self.sv2_authority_secret_key,
            "Mint authority secret key",
            32,
        ));
        results.push(self.check_base58check_key(
            &self.sv2_authority_public_key,
            "Mint authority public key",
            34,
        ));

        // 2. JDC authority keys (if non-empty)
        if !self.jdc_authority_secret_key.is_empty() {
            results.push(self.check_base58check_key(
                &self.jdc_authority_secret_key,
                "JDC authority secret key",
                32,
            ));
        }
        if !self.jdc_authority_public_key.is_empty() {
            results.push(self.check_base58check_key(
                &self.jdc_authority_public_key,
                "JDC authority public key",
                34,
            ));
        }

        // 3. Bitcoin RPC URL parses into valid host:port
        results.push(self.check_rpc_url(&self.bitcoind_rpc_url));

        // 4. Cookie file exists and is readable (if configured)
        if !self.bitcoind_cookie_path.is_empty() {
            results.push(self.check_cookie_file(&self.bitcoind_cookie_path));
        }

        // 5. IPC socket exists at expected path (if BitcoinCoreIpc selected)
        if self.jdc_tp_type_selection == 1 {
            results.push(self.check_ipc_socket(
                &self.jdc_tp_network,
                &self.jdc_tp_data_dir,
            ));
        }

        // 6. Upstream pool addresses don't have protocol prefixes
        for (i, upstream) in self.jdc_upstreams.iter().enumerate() {
            results.push(self.check_pool_address(&upstream.pool_address, i + 1));
        }

        results
    }

    fn preflight_miner(&self) -> Vec<PreflightResult> {
        let mut results = Vec::new();

        // 1. Upstream connection check
        if self.miner_upstream_selection == 0 {
            // Local JDC — just verify port is valid
            if self.miner_jdc_port.parse::<u16>().is_ok() {
                results.push(PreflightResult {
                    status: PreflightStatus::Pass,
                    message: format!("Local JDC upstream: 127.0.0.1:{}", self.miner_jdc_port),
                });
            } else {
                results.push(PreflightResult {
                    status: PreflightStatus::Fail,
                    message: "JDC port is invalid".to_string(),
                });
            }
        } else {
            // Remote tunnel — need node ID
            if self.remote_node_id.trim().is_empty() {
                results.push(PreflightResult {
                    status: PreflightStatus::Fail,
                    message: "Remote node ID is empty".to_string(),
                });
            } else {
                results.push(PreflightResult {
                    status: PreflightStatus::Pass,
                    message: "Remote node ID is set".to_string(),
                });
            }
        }

        // 2. Translator binary found
        let translator_found = self.translator_binary.is_success()
            || !self.manual_translator_path.is_empty();
        if translator_found {
            // If manual path, check it exists on disk
            if !self.translator_binary.is_success() && !self.manual_translator_path.is_empty() {
                let path = Path::new(&self.manual_translator_path);
                if path.exists() {
                    results.push(PreflightResult {
                        status: PreflightStatus::Pass,
                        message: format!("Translator binary found: {}", self.manual_translator_path),
                    });
                } else {
                    results.push(PreflightResult {
                        status: PreflightStatus::Fail,
                        message: format!(
                            "Translator binary path does not exist: {}",
                            self.manual_translator_path
                        ),
                    });
                }
            } else {
                results.push(PreflightResult {
                    status: PreflightStatus::Pass,
                    message: "Translator binary discovered".to_string(),
                });
            }
        } else {
            results.push(PreflightResult {
                status: PreflightStatus::Fail,
                message: "Translator binary not found".to_string(),
            });
        }

        results
    }

    /// Validate that a key string decodes as valid Base58Check with expected
    /// payload length.
    fn check_base58check_key(
        &self,
        key: &str,
        label: &str,
        expected_len: usize,
    ) -> PreflightResult {
        if key.is_empty() {
            return PreflightResult {
                status: PreflightStatus::Fail,
                message: format!("{} is empty", label),
            };
        }

        match bs58::decode(key).with_check(None).into_vec() {
            Ok(decoded) if decoded.len() == expected_len => PreflightResult {
                status: PreflightStatus::Pass,
                message: format!("{} is valid Base58Check ({} bytes)", label, expected_len),
            },
            Ok(decoded) => PreflightResult {
                status: PreflightStatus::Fail,
                message: format!(
                    "{} decoded but wrong length: got {} bytes, expected {}",
                    label,
                    decoded.len(),
                    expected_len
                ),
            },
            Err(_) => PreflightResult {
                status: PreflightStatus::Fail,
                message: format!(
                    "{} is not valid Base58Check (hex keys will crash JDC — use Base58Check)",
                    label
                ),
            },
        }
    }

    /// Validate that the RPC URL can be decomposed into host:port.
    fn check_rpc_url(&self, url: &str) -> PreflightResult {
        // Expected format: http(s)://host:port or host:port
        let stripped = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .unwrap_or(url);

        // Remove trailing path segments
        let authority = stripped.split('/').next().unwrap_or(stripped);

        // Split host:port
        if let Some(colon_pos) = authority.rfind(':') {
            let host = &authority[..colon_pos];
            let port_str = &authority[colon_pos + 1..];
            if host.is_empty() {
                return PreflightResult {
                    status: PreflightStatus::Fail,
                    message: "RPC URL has no host component".to_string(),
                };
            }
            match port_str.parse::<u16>() {
                Ok(_) => PreflightResult {
                    status: PreflightStatus::Pass,
                    message: format!("RPC URL parses to host={}, port={}", host, port_str),
                },
                Err(_) => PreflightResult {
                    status: PreflightStatus::Fail,
                    message: format!(
                        "RPC URL port '{}' is not a valid port number (1-65535)",
                        port_str
                    ),
                },
            }
        } else {
            PreflightResult {
                status: PreflightStatus::Fail,
                message: "RPC URL missing port — expected format: http://host:port".to_string(),
            }
        }
    }

    /// Check that the cookie file exists and is readable.
    fn check_cookie_file(&self, path_str: &str) -> PreflightResult {
        let expanded = expand_tilde(path_str);
        let path = Path::new(&expanded);
        if !path.exists() {
            return PreflightResult {
                status: PreflightStatus::Fail,
                message: format!("Cookie file not found: {}", path_str),
            };
        }
        // Try reading a byte to confirm we have permission
        match std::fs::File::open(path) {
            Ok(_) => PreflightResult {
                status: PreflightStatus::Pass,
                message: format!("Cookie file readable: {}", path_str),
            },
            Err(e) => PreflightResult {
                status: PreflightStatus::Fail,
                message: format!("Cookie file not readable: {} ({})", path_str, e),
            },
        }
    }

    /// Check that the IPC socket `node.sock` exists at the expected path for
    /// the given network and data_dir.
    fn check_ipc_socket(&self, network: &str, data_dir: &str) -> PreflightResult {
        let expanded_dir = expand_tilde(data_dir);
        let network_subdir = match network {
            "mainnet" | "main" => "", // mainnet lives directly in data_dir
            other => other,
        };
        let sock_path = if network_subdir.is_empty() {
            PathBuf::from(&expanded_dir).join("node.sock")
        } else {
            PathBuf::from(&expanded_dir).join(network_subdir).join("node.sock")
        };

        if sock_path.exists() {
            PreflightResult {
                status: PreflightStatus::Pass,
                message: format!("IPC socket found: {}", sock_path.display()),
            }
        } else {
            PreflightResult {
                status: PreflightStatus::Warn,
                message: format!(
                    "IPC socket not found: {} — ensure bitcoin-node is running before launch",
                    sock_path.display()
                ),
            }
        }
    }

    /// Check that a pool address does not include a protocol prefix.
    fn check_pool_address(&self, address: &str, upstream_num: usize) -> PreflightResult {
        let protocols = [
            "stratum2+tcp://",
            "stratum+tcp://",
            "tcp://",
            "http://",
            "https://",
        ];
        for proto in &protocols {
            if address.to_lowercase().starts_with(proto) {
                return PreflightResult {
                    status: PreflightStatus::Warn,
                    message: format!(
                        "Upstream #{} pool address has protocol prefix '{}' — strip it \
                         (expected bare host or host:port)",
                        upstream_num, proto
                    ),
                };
            }
        }
        if address.trim().is_empty() {
            return PreflightResult {
                status: PreflightStatus::Fail,
                message: format!("Upstream #{} pool address is empty", upstream_num),
            };
        }
        PreflightResult {
            status: PreflightStatus::Pass,
            message: format!("Upstream #{} pool address OK", upstream_num),
        }
    }
}

/// Expand leading ~ to the user's home directory.
fn expand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return format!("{}/{}", home.to_string_lossy(), rest);
        }
    }
    path.to_string()
}

// --- Helpers ---

/// Detected keys from a previous install's config file.
struct DetectedKeys {
    secret: String,
    public: String,
}

/// Try to read SV2 authority keys from an existing TOML config file.
/// Looks for `authority_secret_key` and `authority_public_key` fields.
fn detect_keys_from_config(path: &Path) -> Option<DetectedKeys> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut secret = None;
    let mut public = None;
    for line in content.lines() {
        let line = line.trim();
        if let Some(val) = line.strip_prefix("authority_secret_key") {
            if let Some(val) = val.trim_start().strip_prefix('=') {
                let val = val.trim().trim_matches('"');
                if !val.is_empty() {
                    secret = Some(val.to_string());
                }
            }
        } else if let Some(val) = line.strip_prefix("authority_public_key") {
            if let Some(val) = val.trim_start().strip_prefix('=') {
                let val = val.trim().trim_matches('"');
                if !val.is_empty() {
                    public = Some(val.to_string());
                }
            }
        }
    }
    match (secret, public) {
        (Some(secret), Some(public)) => Some(DetectedKeys { secret, public }),
        _ => None,
    }
}

/// Generate a secp256k1 keypair for SV2 Noise authority.
/// Returns (secret_key_b58check, public_key_b58check) matching the stratum-apps key_utils format.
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

    let secret_b58 = bs58::encode(sk.secret_bytes()).with_check().into_string();

    let mut pub_with_version = [0u8; 34];
    pub_with_version[0] = 1; // version prefix (LE u16 = 1)
    pub_with_version[2..].copy_from_slice(&xonly.serialize());
    let public_b58 = bs58::encode(&pub_with_version).with_check().into_string();

    (secret_b58, public_b58)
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

/// Editable upstream entry for the JDC wizard form.
#[derive(Debug, Clone)]
pub struct JdcUpstreamEntry {
    pub authority_pubkey: String,
    pub pool_address: String,
    pub pool_port: String,
    pub jds_address: String,
    pub jds_port: String,
    pub user_identity: String,
}

impl Default for JdcUpstreamEntry {
    fn default() -> Self {
        Self {
            authority_pubkey: String::new(),
            pool_address: "127.0.0.1".to_string(),
            pool_port: "3333".to_string(),
            jds_address: "127.0.0.1".to_string(),
            jds_port: "3334".to_string(),
            user_identity: String::new(),
        }
    }
}

enum BinarySlot {
    Mint,
    Jdc,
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

/// Generate a new wallet keypair, save to ~/.ehash/wallet.json, and return the hpub.
fn create_wallet() -> Result<String, String> {
    let wallet = ehash_cli::wallet::Wallet::generate();
    let path = ehash_cli::wallet::wallet_path().map_err(|e| e.to_string())?;
    ehash_cli::wallet::save_wallet_to(&wallet, &path).map_err(|e| e.to_string())?;
    Ok(wallet.public_key_hpub())
}

/// Try to load hpub from the wallet file at ~/.ehash/wallet.json.
fn detect_wallet_hpub() -> Option<String> {
    let home = std::env::var("HOME").ok()?;
    let wallet_path = std::path::PathBuf::from(home).join(".ehash/wallet.json");
    let wallet = ehash_cli::wallet::load_wallet_from(&wallet_path).ok()?;
    Some(wallet.public_key_hpub())
}

/// Detect whether to default to local JDC or remote tunnel.
/// Returns 0 (local JDC) if the JDC config exists on disk, else 1 (remote tunnel).
fn detect_miner_upstream_default() -> u8 {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let jdc_config = std::path::PathBuf::from(&home).join(".local/share/ehash-jdc/jdc-config.toml");
    if jdc_config.exists() { 0 } else { 1 }
}

/// Try to read the JDC authority public key from the local JDC config.
fn detect_jdc_authority_pubkey() -> Option<String> {
    let home = std::env::var("HOME").ok()?;
    let jdc_config_path = std::path::PathBuf::from(home).join(".local/share/ehash-jdc/jdc-config.toml");
    let keys = detect_keys_from_config(&jdc_config_path)?;
    Some(keys.public)
}

/// Try to read `[[upstreams]]` entries from a previous JDC config TOML.
fn detect_upstreams_from_config(path: &Path) -> Vec<JdcUpstreamEntry> {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    let mut entries = Vec::new();
    let mut in_upstream_block = false;
    let mut current = JdcUpstreamEntry::default();

    for line in content.lines() {
        let trimmed = line.trim();

        if trimmed == "[[upstreams]]" {
            if in_upstream_block {
                entries.push(current.clone());
            }
            in_upstream_block = true;
            current = JdcUpstreamEntry::default();
            continue;
        }

        if in_upstream_block {
            if trimmed.starts_with('[') && trimmed != "[[upstreams]]" {
                entries.push(current.clone());
                in_upstream_block = false;
                continue;
            }

            if let Some((key, val)) = parse_toml_kv(trimmed) {
                match key {
                    "authority_pubkey" => current.authority_pubkey = val,
                    "pool_address" => current.pool_address = val,
                    "pool_port" => current.pool_port = val,
                    "jds_address" => current.jds_address = val,
                    "jds_port" => current.jds_port = val,
                    "user_identity" => current.user_identity = val,
                    _ => {}
                }
            }
        }
    }

    if in_upstream_block {
        entries.push(current);
    }

    entries
}

/// Try to detect the JDC mode from a previous config TOML.
fn detect_jdc_mode_from_config(path: &Path) -> Option<JdcMode> {
    let content = std::fs::read_to_string(path).ok()?;
    for line in content.lines() {
        if let Some((key, val)) = parse_toml_kv(line.trim()) {
            if key == "mode" {
                return match val.to_uppercase().as_str() {
                    "FULLTEMPLATE" => Some(JdcMode::FullTemplate),
                    "COINBASEONLY" => Some(JdcMode::CoinbaseOnly),
                    "SOLOMINING" => Some(JdcMode::SoloMining),
                    "POOLMINING" => Some(JdcMode::PoolMining),
                    _ => None,
                };
            }
        }
    }
    None
}

/// Parse a simple `key = "value"` or `key = value` TOML line.
fn parse_toml_kv(line: &str) -> Option<(&str, String)> {
    if line.starts_with('#') || line.is_empty() {
        return None;
    }
    let eq_pos = line.find('=')?;
    let key = line[..eq_pos].trim();
    let val = line[eq_pos + 1..].trim().trim_matches('"');
    if key.is_empty() || val.is_empty() {
        return None;
    }
    Some((key, val.to_string()))
}

/// Mainnet 5-tier tranche preset form entries.
/// Covers difficulty_ratio range 0 to 50+ (ratio = share_diff / assigned_target).
fn mainnet_5tier_forms() -> Vec<TrancheEntryForm> {
    vec![
        TrancheEntryForm { floor: "0.0".into(), ceiling: "1.0".into(), base_reward: "1000".into(), weight: "1".into() },
        TrancheEntryForm { floor: "1.0".into(), ceiling: "5.0".into(), base_reward: "200".into(), weight: "2".into() },
        TrancheEntryForm { floor: "5.0".into(), ceiling: "15.0".into(), base_reward: "40".into(), weight: "4".into() },
        TrancheEntryForm { floor: "15.0".into(), ceiling: "30.0".into(), base_reward: "8".into(), weight: "8".into() },
        TrancheEntryForm { floor: "30.0".into(), ceiling: "50.0".into(), base_reward: "2".into(), weight: "16".into() },
    ]
}

/// Aggressive luck — steep weight curve rewards rare lucky shares heavily.
/// Weight progression: 1/4/16/64/256 (4x per tier).
/// Narrower top bands so only truly exceptional shares reach the highest weights.
fn aggressive_luck_forms() -> Vec<TrancheEntryForm> {
    vec![
        TrancheEntryForm { floor: "0.0".into(), ceiling: "2.0".into(), base_reward: "1000".into(), weight: "1".into() },
        TrancheEntryForm { floor: "2.0".into(), ceiling: "8.0".into(), base_reward: "250".into(), weight: "4".into() },
        TrancheEntryForm { floor: "8.0".into(), ceiling: "20.0".into(), base_reward: "50".into(), weight: "16".into() },
        TrancheEntryForm { floor: "20.0".into(), ceiling: "35.0".into(), base_reward: "10".into(), weight: "64".into() },
        TrancheEntryForm { floor: "35.0".into(), ceiling: "50.0".into(), base_reward: "2".into(), weight: "256".into() },
    ]
}

/// Flat issuance — same base_reward everywhere, mild weight gradient.
/// Every unit of luck earns the same token count; weights give a gentle nod to rare shares.
/// Weight progression: 1/2/3/4/5 (linear, minimal).
fn flat_issuance_forms() -> Vec<TrancheEntryForm> {
    vec![
        TrancheEntryForm { floor: "0.0".into(), ceiling: "1.0".into(), base_reward: "1000".into(), weight: "1".into() },
        TrancheEntryForm { floor: "1.0".into(), ceiling: "5.0".into(), base_reward: "1000".into(), weight: "2".into() },
        TrancheEntryForm { floor: "5.0".into(), ceiling: "15.0".into(), base_reward: "1000".into(), weight: "3".into() },
        TrancheEntryForm { floor: "15.0".into(), ceiling: "30.0".into(), base_reward: "1000".into(), weight: "4".into() },
        TrancheEntryForm { floor: "30.0".into(), ceiling: "50.0".into(), base_reward: "1000".into(), weight: "5".into() },
    ]
}

/// Simple 3-tier — easy to reason about. Low/mid/high luck bands.
/// Good starting point for operators who want tranches but not complexity.
fn simple_3tier_forms() -> Vec<TrancheEntryForm> {
    vec![
        TrancheEntryForm { floor: "0.0".into(), ceiling: "3.0".into(), base_reward: "1000".into(), weight: "1".into() },
        TrancheEntryForm { floor: "3.0".into(), ceiling: "15.0".into(), base_reward: "200".into(), weight: "5".into() },
        TrancheEntryForm { floor: "15.0".into(), ceiling: "50.0".into(), base_reward: "40".into(), weight: "25".into() },
    ]
}

/// Single catch-all tranche for testnet/dev.
fn single_catchall_forms() -> Vec<TrancheEntryForm> {
    vec![
        TrancheEntryForm { floor: "0.0".into(), ceiling: "100.0".into(), base_reward: "1000".into(), weight: "1".into() },
    ]
}
