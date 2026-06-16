use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Defines how a service should be restarted after death.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RestartPolicy {
    /// Never auto-restart.
    Never,
    /// Always restart on any exit.
    Always { delay_ms: u64, max_retries: u32 },
    /// Only restart on non-zero exit (failure).
    OnFailure { delay_ms: u64, max_retries: u32 },
    /// Requires operator confirmation before restart. Used for wallet-bearing services.
    RequireConfirmation,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        RestartPolicy::Never
    }
}

/// Tracks restart attempts for a single service instance.
#[derive(Debug)]
pub struct RestartTracker {
    pub policy: RestartPolicy,
    pub consecutive_failures: u32,
    pub last_restart: Option<Instant>,
}

impl RestartTracker {
    pub fn new(policy: RestartPolicy) -> Self {
        Self {
            policy,
            consecutive_failures: 0,
            last_restart: None,
        }
    }

    /// Returns Some(delay) if the service should be restarted, None otherwise.
    pub fn should_restart(&self) -> Option<Duration> {
        match &self.policy {
            RestartPolicy::Never => None,
            RestartPolicy::RequireConfirmation => None,
            RestartPolicy::Always {
                delay_ms,
                max_retries,
            } => {
                if self.consecutive_failures >= *max_retries {
                    None
                } else {
                    Some(Duration::from_millis(*delay_ms))
                }
            }
            RestartPolicy::OnFailure {
                delay_ms,
                max_retries,
            } => {
                if self.consecutive_failures >= *max_retries {
                    None
                } else {
                    Some(Duration::from_millis(*delay_ms))
                }
            }
        }
    }

    /// Record a successful start (resets failure counter).
    pub fn record_success(&mut self) {
        self.consecutive_failures = 0;
        self.last_restart = Some(Instant::now());
    }

    /// Record a failure (process died).
    pub fn record_failure(&mut self) {
        self.consecutive_failures += 1;
        self.last_restart = Some(Instant::now());
    }

    /// Reset tracker state entirely.
    pub fn reset(&mut self) {
        self.consecutive_failures = 0;
        self.last_restart = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_never_policy() {
        let tracker = RestartTracker::new(RestartPolicy::Never);
        assert!(tracker.should_restart().is_none());
    }

    #[test]
    fn test_always_policy_under_max() {
        let tracker = RestartTracker::new(RestartPolicy::Always {
            delay_ms: 1000,
            max_retries: 3,
        });
        assert_eq!(
            tracker.should_restart(),
            Some(Duration::from_millis(1000))
        );
    }

    #[test]
    fn test_always_policy_at_max() {
        let mut tracker = RestartTracker::new(RestartPolicy::Always {
            delay_ms: 1000,
            max_retries: 3,
        });
        tracker.consecutive_failures = 3;
        assert!(tracker.should_restart().is_none());
    }

    #[test]
    fn test_on_failure_policy() {
        let mut tracker = RestartTracker::new(RestartPolicy::OnFailure {
            delay_ms: 2000,
            max_retries: 5,
        });
        tracker.record_failure();
        assert_eq!(
            tracker.should_restart(),
            Some(Duration::from_millis(2000))
        );
    }

    #[test]
    fn test_record_success_resets() {
        let mut tracker = RestartTracker::new(RestartPolicy::Always {
            delay_ms: 1000,
            max_retries: 3,
        });
        tracker.record_failure();
        tracker.record_failure();
        assert_eq!(tracker.consecutive_failures, 2);
        tracker.record_success();
        assert_eq!(tracker.consecutive_failures, 0);
    }
}
