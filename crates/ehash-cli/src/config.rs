//! Configuration management for ehash-cli.
//!
//! Stores default settings like mint URL in ~/.ehash/config.toml.

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::wallet::config_dir;

/// Default mint URL for development.
pub const DEFAULT_MINT_URL: &str = "http://127.0.0.1:3338";

/// CLI configuration stored on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Default mint URL.
    #[serde(default = "default_mint_url")]
    pub mint_url: String,
}

fn default_mint_url() -> String {
    DEFAULT_MINT_URL.to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mint_url: DEFAULT_MINT_URL.to_string(),
        }
    }
}

/// Returns the config file path (~/.ehash/config.toml).
pub fn config_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("config.toml"))
}

/// Checks if a config file exists.
#[allow(dead_code)]
pub fn config_exists() -> Result<bool> {
    Ok(config_path()?.exists())
}

/// Saves config to disk.
pub fn save_config(config: &Config) -> Result<()> {
    let dir = config_dir()?;
    fs::create_dir_all(&dir).context("Failed to create config directory")?;

    let path = config_path()?;
    let toml = toml::to_string_pretty(config)?;
    fs::write(&path, toml)?;

    Ok(())
}

/// Loads config from disk, returning defaults if not found.
pub fn load_config() -> Result<Config> {
    let path = config_path()?;

    if !path.exists() {
        return Ok(Config::default());
    }

    let toml_str = fs::read_to_string(&path).context("Failed to read config file")?;
    let config: Config = toml::from_str(&toml_str).context("Invalid config file format")?;
    Ok(config)
}

/// Gets the mint URL with the following priority:
/// 1. CLI --mint flag (override_url)
/// 2. EHASH_MINT_URL environment variable
/// 3. Config file (~/.ehash/config.toml)
/// 4. Default (http://127.0.0.1:3338)
pub fn get_mint_url(override_url: Option<&str>) -> Result<String> {
    // 1. CLI flag takes precedence
    if let Some(url) = override_url {
        return Ok(url.to_string());
    }

    // 2. Environment variable
    if let Ok(env_url) = std::env::var("EHASH_MINT_URL") {
        return Ok(env_url);
    }

    // 3. Config file or default
    let config = load_config()?;
    Ok(config.mint_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.mint_url, DEFAULT_MINT_URL);
    }

    #[test]
    fn test_config_serialization() {
        let config = Config::default();
        let toml = toml::to_string(&config).unwrap();
        let restored: Config = toml::from_str(&toml).unwrap();
        assert_eq!(config.mint_url, restored.mint_url);
    }
}
