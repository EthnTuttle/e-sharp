use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, SystemTime};

use tracing::{info, warn};

use crate::channels::SlotEvent;
use crate::persistence::config::GuiConfig;

/// A polling-based config file watcher.
/// Checks the config file's mtime every `poll_interval` and sends a
/// ConfigReloaded event when it changes.
pub struct ConfigWatcher {
    config_path: PathBuf,
    last_mtime: Option<SystemTime>,
    poll_interval: Duration,
}

impl ConfigWatcher {
    pub fn new(config_path: PathBuf) -> Self {
        let last_mtime = std::fs::metadata(&config_path)
            .and_then(|m| m.modified())
            .ok();

        Self {
            config_path,
            last_mtime,
            poll_interval: Duration::from_secs(10),
        }
    }

    /// Check if the config file has changed. Returns Some(config) if reloaded.
    pub fn poll(&mut self) -> Option<GuiConfig> {
        let current_mtime = match std::fs::metadata(&self.config_path) {
            Ok(m) => m.modified().ok(),
            Err(_) => return None,
        };

        let changed = match (self.last_mtime, current_mtime) {
            (Some(old), Some(new)) => new > old,
            (None, Some(_)) => true,
            _ => false,
        };

        if changed {
            self.last_mtime = current_mtime;
            match std::fs::read_to_string(&self.config_path) {
                Ok(content) => match serde_json::from_str::<GuiConfig>(&content) {
                    Ok(config) => {
                        info!("Config file changed, reloaded successfully");
                        Some(config)
                    }
                    Err(e) => {
                        warn!("Config file changed but failed to parse: {}", e);
                        None
                    }
                },
                Err(e) => {
                    warn!("Failed to read config file: {}", e);
                    None
                }
            }
        } else {
            None
        }
    }

    pub fn poll_interval(&self) -> Duration {
        self.poll_interval
    }
}

/// Background task that polls the config file and sends events on change.
pub async fn config_watcher_task(
    config_path: PathBuf,
    event_tx: Sender<SlotEvent>,
    ctx: eframe::egui::Context,
) {
    let mut watcher = ConfigWatcher::new(config_path);
    let interval = watcher.poll_interval();

    loop {
        tokio::time::sleep(interval).await;

        if let Some(config) = watcher.poll() {
            let _ = event_tx.send(SlotEvent::ConfigReloaded(config));
            ctx.request_repaint();
        }
    }
}
