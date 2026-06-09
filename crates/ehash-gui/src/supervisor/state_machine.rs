use crate::types::ServiceState;

impl ServiceState {
    pub fn can_start(&self) -> bool {
        matches!(self, ServiceState::Stopped | ServiceState::Failed(_))
    }

    pub fn can_stop(&self) -> bool {
        matches!(self, ServiceState::Running)
    }

    pub fn transition_to_starting(&self) -> Option<ServiceState> {
        if self.can_start() {
            Some(ServiceState::Starting)
        } else {
            None
        }
    }

    pub fn transition_to_running(&self) -> Option<ServiceState> {
        if matches!(self, ServiceState::Starting) {
            Some(ServiceState::Running)
        } else {
            None
        }
    }

    pub fn transition_to_stopping(&self) -> Option<ServiceState> {
        if self.can_stop() {
            Some(ServiceState::Stopping)
        } else {
            None
        }
    }

    pub fn transition_to_stopped(&self) -> Option<ServiceState> {
        if matches!(self, ServiceState::Stopping | ServiceState::Running) {
            Some(ServiceState::Stopped)
        } else {
            None
        }
    }

    pub fn transition_to_failed(&self, msg: String) -> ServiceState {
        ServiceState::Failed(msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_can_start_from_stopped() {
        assert!(ServiceState::Stopped.can_start());
    }

    #[test]
    fn test_can_start_from_failed() {
        assert!(ServiceState::Failed("err".into()).can_start());
    }

    #[test]
    fn test_cannot_start_from_running() {
        assert!(!ServiceState::Running.can_start());
    }

    #[test]
    fn test_state_transitions() {
        let state = ServiceState::Stopped;
        let state = state.transition_to_starting().unwrap();
        assert_eq!(state, ServiceState::Starting);
        let state = state.transition_to_running().unwrap();
        assert_eq!(state, ServiceState::Running);
        let state = state.transition_to_stopping().unwrap();
        assert_eq!(state, ServiceState::Stopping);
        let state = state.transition_to_stopped().unwrap();
        assert_eq!(state, ServiceState::Stopped);
    }
}
