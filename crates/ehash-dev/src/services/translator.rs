//! ehash-translator service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{Service, find_binary, write_config_file};
use crate::config::TranslatorConfig;
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;
use crate::test_keys::TEST_AUTHORITY_PUBLIC_KEY;

/// ehash-translator service.
pub struct TranslatorService {
    config: TranslatorConfig,
    data_dir: PathBuf,
    upstream_port: u16,
    solo_mode: bool,
    /// Optional wallet hpub for ehash RegisterChannelPubkey.
    ehash_hpub: Option<String>,
}

impl TranslatorService {
    /// Creates a new translator service.
    pub fn new(config: TranslatorConfig, data_dir: PathBuf, upstream_port: u16) -> Self {
        Self {
            config,
            data_dir,
            upstream_port,
            solo_mode: false,
            ehash_hpub: None,
        }
    }

    /// Set the ehash hpub for RegisterChannelPubkey messages.
    pub fn with_ehash_hpub(mut self, hpub: String) -> Self {
        self.ehash_hpub = Some(hpub);
        self
    }

    /// Configure for solo mining: lowers initial share difficulty to CPU-miner levels.
    pub fn with_solo_mode(mut self) -> Self {
        self.solo_mode = true;
        self
    }

    async fn write_translator_config(&self) -> anyhow::Result<PathBuf> {
        // In solo mode, lower the nominal hashrate so the JDC sets a CPU-appropriate
        // initial share difficulty (~10 MH/s yields ~5s per share at 20 MH/s actual).
        let min_hashrate = if self.solo_mode {
            "10_000_000.0"
        } else {
            "1_000_000_000.0"
        };

        // Note: In the new user_identity-based approach, each miner's username
        // (containing hpub) flows through as user_identity. aggregate_channels=false
        // ensures each miner gets their own upstream channel.
        let ehash_hpub_line = match &self.ehash_hpub {
            Some(hpub) => format!("ehash_hpub = \"{hpub}\""),
            None => "# ehash_hpub not configured".to_string(),
        };

        let config_content = format!(
            r#"# ehash-translator configuration for ehash-dev
# SV1 downstream connection (miners connect here)
downstream_address = "0.0.0.0"
downstream_port = {port}

# Version support
max_supported_version = 2
min_supported_version = 2

# Extranonce2 size for downstream miners
downstream_extranonce2_size = 4

# Each miner gets their own channel (required for per-miner ehash tracking)
aggregate_channels = false

# Protocol extensions
# Note: We don't use Worker-Specific Hashrate Tracking (0x0002) because its user_identity
# TLV is limited to 32 bytes, which is too short for hpubs. Instead, we use
# RegisterChannelPubkey to communicate the miner's hpub to JDC.
supported_extensions = []
required_extensions = []

# Ehash public key for RegisterChannelPubkey (fallback when miner doesn't provide one)
{ehash_hpub_line}

# Difficulty settings
[downstream_difficulty_config]
min_individual_miner_hashrate = {min_hashrate}
shares_per_minute = 60.0
enable_vardiff = false
job_keepalive_interval_secs = 60

# Developer mode: skip share PoW validation for simulated miners
# Only works when translator is built with --features developer_mode
developer_mode = true
developer_mode_warning_interval_mins = 5

# Upstream JDC connection
[[upstreams]]
address = "127.0.0.1"
port = {upstream_port}
authority_pubkey = "{pub_key}"
user_identity = ""
"#,
            port = self.config.port,
            upstream_port = self.upstream_port,
            pub_key = TEST_AUTHORITY_PUBLIC_KEY,
        );

        write_config_file(&self.data_dir, "ehash-translator", &config_content).await
    }
}

#[async_trait]
impl Service for TranslatorService {
    fn name(&self) -> &str {
        "ehash-translator"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("ehash-translator", &self.config.bin);
        let config_path = self.write_translator_config().await?;

        let config_path_str = config_path.to_string_lossy().to_string();

        let env = &[("RUST_LOG", "debug,h2=warn,hyper=warn,tower=warn")];
        manager
            .spawn(self.name(), &bin, &["-c", &config_path_str], env, None)
            .await?;

        info!(
            "ehash-translator started on port {} (upstream: {})",
            self.config.port, self.upstream_port
        );
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        poll_tcp_port(self.name(), "127.0.0.1", self.config.port, timeout).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.port)
    }
}
