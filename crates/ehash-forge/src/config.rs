//! Forge configuration — persisted to ~/.config/ehash-forge/config.json.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Forge configuration stored on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForgeConfig {
    /// Hash public key for share attribution in the SV2 translator.
    pub hpub: String,
    /// Iroh NodeId of the mint (required for connecting to the mint).
    #[serde(default)]
    pub mint_node_id: String,
    /// Direct socket address of the mint (e.g., "192.168.1.105:44560").
    /// Used as an Iroh connection hint when relay/mDNS discovery is unavailable (e.g., behind VPN).
    #[serde(default)]
    pub mint_host: String,
    /// Transport to use for the mint connection: "iroh" (default) or "http".
    #[serde(default = "default_mint_transport")]
    pub mint_transport: String,
    /// Base URL of the mint's HTTP API (e.g., "http://192.168.1.105:8092").
    /// Only used when `mint_transport` is "http".
    #[serde(default)]
    pub mint_http_url: String,
    /// Minimum balance (in ehash) to keep in reserve and not harvest.
    #[serde(default)]
    pub harvest_reserve: u64,
}

/// Default transport when unspecified in the config file.
fn default_mint_transport() -> String {
    "iroh".to_string()
}

impl Default for ForgeConfig {
    fn default() -> Self {
        Self {
            hpub: String::new(),
            mint_node_id: String::new(),
            mint_host: String::new(),
            mint_transport: default_mint_transport(),
            mint_http_url: String::new(),
            harvest_reserve: 0,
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
