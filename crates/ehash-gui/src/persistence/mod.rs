pub mod config;
pub mod watcher;

use std::path::PathBuf;

use anyhow::{Context, Result};
use directories::ProjectDirs;
use tempfile::NamedTempFile;

use self::config::AppConfig;

pub struct Persistence {
    config_dir: PathBuf,
}

impl Persistence {
    pub fn new() -> Result<Self> {
        let dirs = ProjectDirs::from("com", "pioneerhash", "hashboard")
            .context("Failed to determine project directories")?;

        let config_dir = dirs.config_dir().to_path_buf();

        std::fs::create_dir_all(&config_dir)?;

        Ok(Self {
            config_dir,
        })
    }

    pub fn config_path(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }

    pub fn load_config(&self) -> Result<AppConfig> {
        let path = self.config_path();
        if path.exists() {
            let content = std::fs::read_to_string(&path)?;
            Ok(serde_json::from_str(&content)?)
        } else {
            Ok(AppConfig::default())
        }
    }

    pub fn save_config(&self, config: &AppConfig) -> Result<()> {
        atomic_write(&self.config_path(), config)
    }
}

fn atomic_write<T: serde::Serialize>(path: &PathBuf, value: &T) -> Result<()> {
    let dir = path.parent().context("Path has no parent directory")?;
    let tmp = NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&tmp, value)?;
    tmp.persist(path)?;
    Ok(())
}
