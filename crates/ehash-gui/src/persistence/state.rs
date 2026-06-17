use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::types::{ServiceId, ServiceState};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuntimeState {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub services: HashMap<ServiceId, ServiceRuntimeState>,
    pub last_shutdown: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceRuntimeState {
    pub pid: u32,
    pub unit_name: String,
    pub state: ServiceState,
    pub started_at: Option<DateTime<Utc>>,
}

fn default_version() -> u32 {
    1
}
