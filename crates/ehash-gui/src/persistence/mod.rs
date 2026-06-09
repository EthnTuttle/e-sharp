pub mod config;
pub mod recovery;
pub mod state;
pub mod watcher;

use std::path::PathBuf;

use anyhow::{Context, Result};
use directories::ProjectDirs;
use tempfile::NamedTempFile;

use self::config::GuiConfig;
use self::state::RuntimeState;

pub struct Persistence {
    config_dir: PathBuf,
    state_dir: PathBuf,
}

impl Persistence {
    pub fn new() -> Result<Self> {
        let dirs = ProjectDirs::from("com", "pioneerhash", "hashboard")
            .context("Failed to determine project directories")?;

        let config_dir = dirs.config_dir().to_path_buf();
        let state_dir = dirs.data_local_dir().to_path_buf();

        std::fs::create_dir_all(&config_dir)?;
        std::fs::create_dir_all(&state_dir)?;

        Ok(Self {
            config_dir,
            state_dir,
        })
    }

    pub fn config_path(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }

    pub fn state_path(&self) -> PathBuf {
        self.state_dir.join("state.json")
    }

    pub fn slot_data_dir(&self, slot: usize) -> PathBuf {
        self.state_dir.join(format!("slot-{}", slot))
    }

    pub fn slot_logs_dir(&self, slot: usize) -> PathBuf {
        self.slot_data_dir(slot).join("logs")
    }

    pub fn load_config(&self) -> Result<GuiConfig> {
        let path = self.config_path();
        if path.exists() {
            let content = std::fs::read_to_string(&path)?;
            Ok(serde_json::from_str(&content)?)
        } else {
            Ok(GuiConfig::default())
        }
    }

    pub fn save_config(&self, config: &GuiConfig) -> Result<()> {
        atomic_write(&self.config_path(), config)
    }

    pub fn load_state(&self) -> Result<RuntimeState> {
        let path = self.state_path();
        if path.exists() {
            let content = std::fs::read_to_string(&path)?;
            Ok(serde_json::from_str(&content)?)
        } else {
            Ok(RuntimeState::default())
        }
    }

    pub fn save_state(&self, state: &RuntimeState) -> Result<()> {
        atomic_write(&self.state_path(), state)
    }

    pub fn ensure_slot_dirs(&self, slot: usize) -> Result<()> {
        let logs_dir = self.slot_logs_dir(slot);
        std::fs::create_dir_all(&logs_dir)?;
        Ok(())
    }
}

fn atomic_write<T: serde::Serialize>(path: &PathBuf, value: &T) -> Result<()> {
    let dir = path.parent().context("Path has no parent directory")?;
    let tmp = NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&tmp, value)?;
    tmp.persist(path)?;
    Ok(())
}
