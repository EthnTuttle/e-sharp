//! Forge configuration — persisted to ~/.config/ehash-forge/config.json.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Transport mode for connecting to the mint.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MintTransport {
    /// HTTP REST (default, works for local or LAN mints).
    #[default]
    Http,
    /// Iroh QUIC (NAT-traversing, for remote mints).
    Iroh,
}

/// Forge configuration stored on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForgeConfig {
    /// Mint URL for the cashu wallet (used when transport = "http").
    pub mint_url: String,
    /// Hash public key for share attribution in the SV2 translator.
    pub hpub: String,
    /// Transport mode: "http" (default) or "iroh".
    #[serde(default)]
    pub transport: MintTransport,
    /// Iroh NodeId of the mint (required when transport = "iroh").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mint_node_id: Option<String>,
}

impl Default for ForgeConfig {
    fn default() -> Self {
        Self {
            mint_url: "http://127.0.0.1:8092".to_string(),
            hpub: String::new(),
            transport: MintTransport::default(),
            mint_node_id: None,
        }
    }
}

impl ForgeConfig {
    /// Path to the config file: ~/.config/ehash-forge/config.json
    pub fn path() -> PathBuf {
        let config_dir = dirs_config_dir().join("ehash-forge");
        config_dir.join("config.json")
    }

    /// Load config from disk, falling back to defaults if missing or invalid.
    pub fn load() -> Self {
        let path = Self::path();
        if !path.exists() {
            return Self::default();
        }

        match fs::read_to_string(&path) {
            Ok(contents) => serde_json::from_str(&contents).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    /// Save config to disk. Creates parent directories if needed.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create config directory: {}", e))?;
        }

        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize config: {}", e))?;

        fs::write(&path, json)
            .map_err(|e| format!("Failed to write config file: {}", e))?;

        Ok(())
    }
}

/// Get the platform config directory (~/.config on Linux).
fn dirs_config_dir() -> PathBuf {
    directories::BaseDirs::new()
        .map(|d| d.config_dir().to_path_buf())
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            PathBuf::from(home).join(".config")
        })
}
