//! ehash-jdc service.

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{find_binary, write_config_file, Service};
use crate::config::{JdcConfig, DEFAULT_BITCOIN_CORE_IPC_VERSION};
use crate::polling::poll_tcp_port;
use crate::process::ProcessManager;
use crate::test_keys::{
    TEST_AUTHORITY_PUBLIC_KEY, TEST_AUTHORITY_SECRET_KEY,
};

/// ehash-jdc service.
pub struct JdcService {
    config: JdcConfig,
    data_dir: PathBuf,
    pool_port: u16,
    jds_port: u16,
    /// Bitcoin data directory (contains regtest/node.sock for IPC)
    bitcoin_data_dir: PathBuf,
    /// ehash-mint Sv2 port (for share reporting)
    mint_sv2_port: Option<u16>,
    /// Solo mining mode: omit [[upstreams]] so JDC stays in SoloMining mode.
    solo_mode: bool,
    /// Bitcoin Core IPC schema major version.
    ipc_version: u8,
}

impl JdcService {
    /// Creates a new JDC service.
    pub fn new(
        config: JdcConfig,
        data_dir: PathBuf,
        pool_port: u16,
        jds_port: u16,
        bitcoin_data_dir: PathBuf,
    ) -> Self {
        Self {
            config,
            data_dir,
            pool_port,
            jds_port,
            bitcoin_data_dir,
            mint_sv2_port: None,
            solo_mode: false,
            ipc_version: DEFAULT_BITCOIN_CORE_IPC_VERSION,
        }
    }

    /// Sets the Bitcoin Core IPC schema major version (30 or 31).
    pub fn with_ipc_version(mut self, version: u8) -> Self {
        self.ipc_version = version;
        self
    }

    /// Creates a new JDC service with ehash-mint integration.
    pub fn with_mint(mut self, mint_sv2_port: u16) -> Self {
        self.mint_sv2_port = Some(mint_sv2_port);
        self
    }

    /// Enable solo mining mode: omit [[upstreams]] so JDC stays in SoloMining mode.
    pub fn with_solo_mode(mut self) -> Self {
        self.solo_mode = true;
        self
    }

    async fn write_jdc_config(&self) -> anyhow::Result<PathBuf> {
        // Build the ehash_mint section if configured
        let ehash_mint_section = match self.mint_sv2_port {
            Some(port) => format!(
                r#"
# ehash-mint integration for ecash token issuance
[ehash_mint]
enabled = true
address = "127.0.0.1"
port = {port}
authority_pubkey = "{pub_key}"
"#,
                port = port,
                // Use Base58 format (same as pool/jds authority pubkey)
                pub_key = TEST_AUTHORITY_PUBLIC_KEY
            ),
            None => String::new(),
        };

        // In solo mode, use an empty upstreams array so JDC stays in SoloMining mode.
        // `upstreams` is a required field (Vec<Upstream>), so we can't omit it — an empty
        // inline array satisfies the deserializer while leaving no pool/JDS to connect to.
        // Also reduce min_interval to 1s for faster template updates in tests.
        let upstreams_section = if self.solo_mode {
            "upstreams = []\n".to_string()
        } else {
            format!(
                r#"# Upstreams (Pool and JDS)
[[upstreams]]
authority_pubkey = "{pub_key}"
pool_address = "127.0.0.1"
pool_port = {pool_port}
jds_address = "127.0.0.1"
jds_port = {jds_port}
user_identity = "ehash-dev-jdc"

"#,
                pub_key = TEST_AUTHORITY_PUBLIC_KEY,
                pool_port = self.pool_port,
                jds_port = self.jds_port,
            )
        };
        let min_interval = if self.solo_mode { 1 } else { 5 };
        let mode = if self.solo_mode { "SOLOMINING" } else { "FULLTEMPLATE" };

        // In solo mode, disable developer_mode so real PoW validation runs.
        // This is required for BlockFound to be detected: the CPU miner (mujina without
        // forced rate) does actual PoW which at regtest difficulty finds blocks instantly.
        // With developer_mode=true, validate_share() always returns Valid (never BlockFound),
        // so BlockFoundReport would never be sent to the mint.
        let developer_mode = if self.solo_mode { false } else { true };

        let config_content = format!(
            r#"# ehash-jdc configuration for ehash-dev
listening_address = "0.0.0.0:{port}"

# Version support
max_supported_version = 2
min_supported_version = 2

# Auth keys for noise encryption (downstream connections)
authority_public_key = "{pub_key}"
authority_secret_key = "{sec_key}"
cert_validity_sec = 3600

# Share settings
shares_per_minute = 6.0
share_batch_size = 10

# JDC mode
mode = "{mode}"

# Coinbase signature
jdc_signature = "ehash-dev"

# Protocol extensions
supported_extensions = [
    0x0002,  # Worker-Specific Hashrate Tracking
]
required_extensions = []

# Developer mode - skips share PoW validation (for testing with simulated miners).
# Disabled in solo mode so CPU miners can trigger BlockFoundReport via real PoW.
developer_mode = {developer_mode}
developer_mode_warning_interval_mins = 5

{upstreams_section}# Bitcoin Core IPC config (connects directly to bitcoin-node)
[template_provider_type.BitcoinCoreIpc]
version = {ipc_version}
network = "regtest"
data_dir = "{bitcoin_data_dir}"
fee_threshold = 100
min_interval = {min_interval}
{ehash_mint_section}"#,
            port = self.config.port,
            pub_key = TEST_AUTHORITY_PUBLIC_KEY,
            sec_key = TEST_AUTHORITY_SECRET_KEY,
            bitcoin_data_dir = self.bitcoin_data_dir.display(),
            upstreams_section = upstreams_section,
            min_interval = min_interval,
            mode = mode,
            developer_mode = developer_mode,
            ehash_mint_section = ehash_mint_section,
            ipc_version = self.ipc_version,
        );

        write_config_file(&self.data_dir, "ehash-jdc", &config_content).await
    }
}

#[async_trait]
impl Service for JdcService {
    fn name(&self) -> &str {
        "ehash-jdc"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("ehash-jdc", &self.config.bin);
        let config_path = self.write_jdc_config().await?;
        let config_path_str = config_path.to_string_lossy().to_string();

        let env = &[("RUST_LOG", "debug,h2=warn,hyper=warn,tower=warn")];
        manager
            .spawn(self.name(), &bin, &["-c", &config_path_str], env, None)
            .await?;

        info!("ehash-jdc started on port {}", self.config.port);
        Ok(())
    }

    async fn wait_ready(&self, timeout: Duration) -> anyhow::Result<()> {
        poll_tcp_port(self.name(), "127.0.0.1", self.config.port, timeout).await
    }

    fn port(&self) -> Option<u16> {
        Some(self.config.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::pool::PoolService;

    #[tokio::test]
    async fn jdc_upstream_targets_pool_embedded_jds_port() {
        let dir = tempfile::tempdir().unwrap();
        let jds_port = 45678;
        let jdc = JdcService::new(
            JdcConfig::default(),
            dir.path().to_path_buf(),
            34255,
            jds_port,
            dir.path().join("bitcoin"),
        );
        let path = jdc.write_jdc_config().await.unwrap();
        let parsed: toml::Value =
            toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let upstream = &parsed["upstreams"][0];
        assert_eq!(upstream["pool_port"].as_integer(), Some(34255));
        assert_eq!(upstream["jds_port"].as_integer(), Some(i64::from(jds_port)));

        // The pool generated from the same port listens for JD on it.
        let pool = PoolService::new(
            crate::config::PoolConfig::default(),
            jds_port,
            dir.path().to_path_buf(),
            dir.path().join("bitcoin"),
        );
        let pool_toml: toml::Value = toml::from_str(&pool.pool_config_toml()).unwrap();
        assert_eq!(
            pool_toml["jds"]["listen_address"].as_str(),
            Some(format!("127.0.0.1:{jds_port}").as_str())
        );
    }
}
