use std::collections::HashMap;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::types::{ServiceId, ServiceState, SlotId};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuntimeState {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub slots: HashMap<SlotId, SlotRuntimeState>,
    #[serde(default)]
    pub last_active_slot: SlotId,
    pub last_shutdown: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SlotRuntimeState {
    pub port_base: u16,
    pub data_dir: PathBuf,
    #[serde(default)]
    pub services: HashMap<ServiceId, ServiceRuntimeState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceRuntimeState {
    pub pid: u32,
    pub port: Option<u16>,
    pub state: ServiceState,
    pub log_file: PathBuf,
    pub started_at: Option<DateTime<Utc>>,
    pub log_offset: u64,
}

fn default_version() -> u32 {
    1
}
