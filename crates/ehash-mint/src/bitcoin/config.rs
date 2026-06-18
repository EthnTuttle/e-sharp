//! Bitcoin RPC configuration.

use serde::{Deserialize, Serialize};

/// Configuration for connecting to Bitcoin Core RPC.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BitcoinRpcConfig {
    /// Bitcoin RPC server hostname or IP address.
    #[serde(default = "default_host")]
    pub host: String,

    /// Bitcoin RPC server port number.
    #[serde(default = "default_port")]
    pub port: u16,

    /// URL scheme: "http" or "https". Default: "http".
    #[serde(default = "default_scheme")]
    pub scheme: String,

    /// Username for Bitcoin RPC authentication.
    #[serde(default = "default_user")]
    pub user: String,

    /// Password for Bitcoin RPC authentication.
    #[serde(default = "default_password")]
    pub password: String,

    /// Path to .cookie file for cookie-based auth. Overrides user/password when set.
    #[serde(default)]
    pub cookie_file: Option<std::path::PathBuf>,
}

fn default_host() -> String {
    "127.0.0.1".to_string()
}

fn default_port() -> u16 {
    18443 // regtest default
}

fn default_scheme() -> String {
    "http".to_string()
}

fn default_user() -> String {
    "bitcoin".to_string()
}

fn default_password() -> String {
    "bitcoin".to_string()
}

impl Default for BitcoinRpcConfig {
    fn default() -> Self {
        Self {
            host: default_host(),
            port: default_port(),
            scheme: default_scheme(),
            user: default_user(),
            password: default_password(),
            cookie_file: None,
        }
    }
}

impl BitcoinRpcConfig {
    /// Create a new Bitcoin RPC configuration.
    pub fn new(
        host: impl Into<String>,
        port: u16,
        user: impl Into<String>,
        password: impl Into<String>,
    ) -> Self {
        Self {
            host: host.into(),
            port,
            scheme: default_scheme(),
            user: user.into(),
            password: password.into(),
            cookie_file: None,
        }
    }

    /// Returns (user, password) resolved from cookie_file if set, else the configured values.
    pub fn auth_credentials(&self) -> (String, String) {
        if let Some(ref path) = self.cookie_file {
            if let Ok(contents) = std::fs::read_to_string(path) {
                let contents = contents.trim();
                if let Some((u, p)) = contents.split_once(':') {
                    return (u.to_string(), p.to_string());
                }
            }
        }
        (self.user.clone(), self.password.clone())
    }

    /// Get the RPC URL.
    pub fn url(&self) -> String {
        format!("{}://{}:{}", self.scheme, self.host, self.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = BitcoinRpcConfig::default();
        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 18443);
        assert_eq!(config.user, "bitcoin");
        assert_eq!(config.password, "bitcoin");
    }

    #[test]
    fn test_url() {
        let config = BitcoinRpcConfig::new("localhost", 8332, "user", "pass");
        assert_eq!(config.url(), "http://localhost:8332");

        let https_config = BitcoinRpcConfig {
            scheme: "https".to_string(),
            host: "mynode.local".to_string(),
            port: 443,
            ..Default::default()
        };
        assert_eq!(https_config.url(), "https://mynode.local:443");
    }
}
