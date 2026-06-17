use std::collections::HashMap;

use tracing::{info, warn};

use crate::persistence::state::{RuntimeState, ServiceRuntimeState};
use crate::persistence::Persistence;
use crate::supervisor::process::{is_pid_alive, validate_pid};
use crate::types::{ServiceId, ServiceState};

/// Result of recovery: reconciled state plus a map of services that are still running.
pub struct RecoveryResult {
    pub state: RuntimeState,
    /// Services confirmed to still be alive from a previous session.
    pub alive_services: HashMap<ServiceId, ServiceRuntimeState>,
}

/// Recover runtime state from disk, validating that previously-running processes are still alive.
///
/// For each service marked as Running in the persisted state:
/// - Checks if the PID is still alive via kill(pid, 0)
/// - Validates via /proc/{pid}/cmdline that it's the expected binary
/// - If alive and valid: keeps in state
/// - If dead or wrong binary: marks as Stopped, logs warning
///
/// Returns the reconciled state and a map of services that are truly running.
pub fn recover_state(persistence: &Persistence) -> RecoveryResult {
    let mut state = match persistence.load_state() {
        Ok(s) => s,
        Err(e) => {
            warn!("Failed to load runtime state, starting fresh: {}", e);
            return RecoveryResult {
                state: RuntimeState::default(),
                alive_services: HashMap::new(),
            };
        }
    };

    let mut alive_services: HashMap<ServiceId, ServiceRuntimeState> = HashMap::new();

    for (service_id, svc_state) in state.services.iter_mut() {
        if svc_state.state != ServiceState::Running {
            continue;
        }

        let pid = svc_state.pid;
        let expected_binary = service_id.name();

        if !is_pid_alive(pid) {
            warn!(
                "Recovery: {} (PID {}) is no longer alive, marking stopped",
                service_id.display_name(),
                pid,
            );
            svc_state.state = ServiceState::Stopped;
            continue;
        }

        if !validate_pid(pid, expected_binary) {
            warn!(
                "Recovery: PID {} is alive but not {}, marking stopped",
                pid,
                service_id.display_name()
            );
            svc_state.state = ServiceState::Stopped;
            continue;
        }

        info!(
            "Recovery: {} (PID {}) is still running, reconnecting",
            service_id.display_name(),
            pid,
        );
        alive_services.insert(*service_id, svc_state.clone());
    }

    let alive_count = alive_services.len();
    if alive_count > 0 {
        info!(
            "Recovery: found {} services still running from previous session",
            alive_count
        );
    } else {
        info!("Recovery: no surviving services from previous session");
    }

    RecoveryResult {
        state,
        alive_services,
    }
}
