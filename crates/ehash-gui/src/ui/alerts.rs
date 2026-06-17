use std::time::Instant;

use crate::types::ServiceId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlertLevel {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone)]
pub struct Alert {
    pub timestamp: Instant,
    pub service: ServiceId,
    pub level: AlertLevel,
    pub message: String,
}

/// A fixed-capacity ring buffer of alerts (max 50).
#[derive(Debug, Clone)]
pub struct AlertRing {
    alerts: Vec<Alert>,
}

impl AlertRing {
    pub fn new() -> Self {
        Self {
            alerts: Vec::with_capacity(50),
        }
    }

    pub fn push(&mut self, alert: Alert) {
        if self.alerts.len() >= 50 {
            self.alerts.remove(0);
        }
        self.alerts.push(alert);
    }

    pub fn latest(&self) -> Option<&Alert> {
        self.alerts.last()
    }

    /// Returns the most recent alert within the given duration.
    pub fn latest_within(&self, duration: std::time::Duration) -> Option<&Alert> {
        let now = Instant::now();
        self.alerts
            .iter()
            .rev()
            .find(|a| now.duration_since(a.timestamp) <= duration)
    }

    /// Returns the most critical recent alert within the given duration.
    /// Priority: Critical > Warning > Info
    pub fn most_critical_within(&self, duration: std::time::Duration) -> Option<&Alert> {
        let now = Instant::now();
        let recent: Vec<&Alert> = self
            .alerts
            .iter()
            .rev()
            .filter(|a| now.duration_since(a.timestamp) <= duration)
            .collect();

        recent
            .iter()
            .find(|a| a.level == AlertLevel::Critical)
            .or_else(|| recent.iter().find(|a| a.level == AlertLevel::Warning))
            .or_else(|| recent.first())
            .copied()
    }
}

impl Default for AlertRing {
    fn default() -> Self {
        Self::new()
    }
}
