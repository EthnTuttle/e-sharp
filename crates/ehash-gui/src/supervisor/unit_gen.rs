use std::fs;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tokio::process::Command;
use tracing::{debug, info, warn};

use crate::channels::{
    JdcConfig, JdcMode, JdcTpType, MinerTranslatorConfig, OperatorMintConfig, TranslatorUpstream,
};

/// Configuration for generating a systemd unit file.
pub struct UnitConfig {
    pub unit_name: String,
    pub description: String,
    pub exec_start: String,
    pub environment_file: Option<PathBuf>,
    pub after: Vec<String>,
    pub restart_policy: RestartPolicy,
}

#[derive(Debug, Clone)]
pub enum RestartPolicy {
    OnFailure { restart_sec: u32 },
    No,
}

/// The set of units to generate based on wizard choices.
pub struct GeneratedUnits {
    pub units: Vec<UnitConfig>,
    pub env_file: Option<EnvFileConfig>,
    pub config_file: Option<ConfigFileOutput>,
}

pub struct EnvFileConfig {
    pub path: PathBuf,
    pub contents: String,
}

pub struct ConfigFileOutput {
    pub path: PathBuf,
    pub contents: String,
}

/// Generate units for an Operator role (runs mint + translator, optionally tunnel).
pub fn generate_operator_units(config: &OperatorMintConfig) -> GeneratedUnits {
    let data_dir = dirs_data_dir();
    let config_path = data_dir.join("config.toml");
    let env_path = dirs_env_dir().join("ehash-mint.env");
    let db_path = shellexpand_tilde(&config.db_path);

    // Generate config.toml with all settings
    let mut toml = String::new();
    toml.push_str("[sv2]\n");
    toml.push_str(&format!("listen_host = \"{}\"\n", config.sv2_listen_host));
    toml.push_str(&format!("listen_port = {}\n", config.sv2_listen_port));
    toml.push_str(&format!(
        "authority_public_key = \"{}\"\n",
        config.sv2_authority_public_key
    ));
    toml.push_str(&format!(
        "authority_secret_key = \"{}\"\n",
        config.sv2_authority_secret_key
    ));
    toml.push_str(&format!(
        "max_connections = {}\n",
        config.sv2_max_connections
    ));
    toml.push('\n');

    toml.push_str("[mint]\n");
    toml.push_str(&format!("listen_host = \"{}\"\n", config.mint_listen_host));
    toml.push_str(&format!("listen_port = {}\n", config.mint_listen_port));
    toml.push_str(&format!("name = \"{}\"\n", config.mint_name));
    toml.push_str(&format!("description = \"{}\"\n", config.mint_description));
    toml.push_str(&format!("base_reward = {}\n", config.mint_base_reward));
    toml.push_str(&format!(
        "block_bonus_multiplier = {}\n",
        config.mint_block_bonus_multiplier
    ));
    toml.push('\n');

    toml.push_str("[database]\n");
    toml.push_str("type = \"sqlite\"\n");
    toml.push_str(&format!("path = \"{}\"\n", db_path));
    toml.push('\n');

    toml.push_str("[bitcoin_rpc]\n");
    let (rpc_host, rpc_port, rpc_scheme) = parse_rpc_url(&config.bitcoind_rpc_url);
    toml.push_str(&format!("host = \"{}\"\n", rpc_host));
    toml.push_str(&format!("port = {}\n", rpc_port));
    if rpc_scheme == "https" {
        toml.push_str("scheme = \"https\"\n");
    }
    if let Some(ref cookie) = config.cookie_path {
        toml.push_str(&format!("cookie_file = \"{}\"\n", cookie.display()));
    }
    toml.push('\n');

    toml.push_str("[keyset]\n");
    toml.push_str("coinbase_maturity_blocks = 100\n");
    toml.push_str("state_check_interval_secs = 60\n");
    toml.push_str("melting_expiry_blocks = 144\n");
    // Difficulty-epoch separation: rotate keysets at each retarget so pre- and
    // post-retarget shares never share a payout pool. Mainnet only changes nBits
    // on 2016-block boundaries, so require one.
    toml.push_str("retarget_detection_enabled = true\n");
    toml.push_str("retarget_require_epoch_boundary = true\n");
    toml.push_str("retarget_poll_interval_secs = 600\n");
    toml.push('\n');

    for tranche in &config.tranches {
        toml.push_str("[[tranches]]\n");
        toml.push_str(&format!(
            "floor = {}\n",
            format_tranche_float(tranche.floor)
        ));
        toml.push_str(&format!(
            "ceiling = {}\n",
            format_tranche_float(tranche.ceiling)
        ));
        toml.push_str(&format!("base_reward = {}\n", tranche.base_reward));
        toml.push_str(&format!("weight = {}\n", tranche.weight));
        toml.push_str("\n");
    }

    toml.push_str("[ldk]\n");
    toml.push_str("enabled = true\n");
    toml.push_str("network = \"bitcoin\"\n");
    toml.push_str("listen_host = \"0.0.0.0\"\n");
    toml.push_str("listen_port = 9735\n");
    toml.push_str(&format!("web_port = {}\n", config.mint_listen_port + 2));
    toml.push_str(&format!(
        "storage_dir = \"{}/ldk-data\"\n",
        data_dir.display()
    ));
    toml.push_str("fee_percent = 0.0\n");
    toml.push_str("min_fee = 0\n");

    let config_file = ConfigFileOutput {
        path: config_path.clone(),
        contents: toml,
    };

    // Env file only for secrets that shouldn't be in the toml
    // (keys are already in config.toml for now, env file is minimal)
    let env_file_config = EnvFileConfig {
        path: env_path.clone(),
        contents: String::new(),
    };

    // ExecStart with -c pointing to config.toml
    let exec_start = format!(
        "{} -c {}",
        config.mint_binary.display(),
        config_path.display()
    );

    let mut units = Vec::new();
    units.push(UnitConfig {
        unit_name: "ehash-mint.service".into(),
        description: "ehash-mint SV2 pool daemon".into(),
        exec_start,
        environment_file: Some(env_path),
        after: vec!["bitcoind.service".into()],
        restart_policy: RestartPolicy::OnFailure { restart_sec: 5 },
    });

    GeneratedUnits {
        units,
        env_file: Some(env_file_config),
        config_file: Some(config_file),
    }
}

/// Generate units for a Miner role (runs tunnel + translator pointing to local tunnel port).
pub fn generate_miner_units(
    translator_binary: &Path,
    tunnel_binary: &Path,
    remote_node_id: &str,
    translator_config: Option<&MinerTranslatorConfig>,
) -> GeneratedUnits {
    let mut units = Vec::new();

    // Determine upstream address and after-dependency based on config
    let (upstream_addr, upstream_port, authority_pubkey, after_dep) = match translator_config {
        Some(cfg) => match &cfg.upstream {
            TranslatorUpstream::LocalJdc {
                port,
                authority_pubkey,
            } => (
                "127.0.0.1".to_string(),
                *port,
                authority_pubkey.clone(),
                "ehash-jdc.service".to_string(),
            ),
            TranslatorUpstream::RemoteTunnel {
                tunnel_port,
                authority_pubkey,
            } => (
                "127.0.0.1".to_string(),
                *tunnel_port,
                authority_pubkey.clone(),
                "iroh-tunnel.service".to_string(),
            ),
        },
        None => (
            "127.0.0.1".to_string(),
            33333,
            String::new(),
            "iroh-tunnel.service".to_string(),
        ),
    };

    let needs_tunnel = match translator_config {
        Some(cfg) => matches!(cfg.upstream, TranslatorUpstream::RemoteTunnel { .. }),
        None => true,
    };

    if needs_tunnel {
        units.push(UnitConfig {
            unit_name: "iroh-tunnel.service".into(),
            description: "Iroh tunnel to remote operator pool".into(),
            exec_start: format!(
                "{} --remote {} --listen-port 33333",
                tunnel_binary.display(),
                remote_node_id,
            ),
            environment_file: None,
            after: vec!["network-online.target".into()],
            restart_policy: RestartPolicy::OnFailure { restart_sec: 5 },
        });
    }

    // Generate translator TOML config
    let data_dir = dirs_translator_data_dir();
    let config_path = data_dir.join("tproxy-config.toml");

    let user_identity = translator_config
        .map(|c| c.user_identity.clone())
        .unwrap_or_default();
    let downstream_port = translator_config.map(|c| c.downstream_port).unwrap_or(3333);

    let mut toml = String::new();
    toml.push_str(&format!("downstream_address = \"0.0.0.0\"\n"));
    toml.push_str(&format!("downstream_port = {}\n", downstream_port));
    toml.push_str("max_supported_version = 2\n");
    toml.push_str("min_supported_version = 2\n");
    toml.push_str("downstream_extranonce2_size = 4\n");
    toml.push_str("verify_payout = false\n");
    toml.push_str("aggregate_channels = false\n");
    toml.push_str("supported_extensions = [0x0002]\n");
    toml.push_str("monitoring_address = \"0.0.0.0:9092\"\n");
    toml.push_str("monitoring_cache_refresh_secs = 15\n");
    toml.push('\n');
    toml.push_str("[downstream_difficulty_config]\n");
    toml.push_str("min_individual_miner_hashrate = 10_000_000_000_000.0\n");
    toml.push_str("shares_per_minute = 6.0\n");
    toml.push_str("enable_vardiff = true\n");
    toml.push_str("job_keepalive_interval_secs = 60\n");
    toml.push('\n');
    toml.push_str("[[upstreams]]\n");
    toml.push_str(&format!("address = \"{}\"\n", upstream_addr));
    toml.push_str(&format!("port = {}\n", upstream_port));
    if !authority_pubkey.is_empty() {
        toml.push_str(&format!("authority_pubkey = \"{}\"\n", authority_pubkey));
    }
    toml.push_str(&format!("user_identity = \"{}\"\n", user_identity));

    let config_file = ConfigFileOutput {
        path: config_path.clone(),
        contents: toml,
    };

    // ehash-translator.service with -c pointing to config
    units.push(UnitConfig {
        unit_name: "ehash-translator.service".into(),
        description: "ehash SV2 translator proxy (miner mode)".into(),
        exec_start: format!(
            "{} -c {}",
            translator_binary.display(),
            config_path.display(),
        ),
        environment_file: None,
        after: vec![after_dep],
        restart_policy: RestartPolicy::OnFailure { restart_sec: 5 },
    });

    GeneratedUnits {
        units,
        env_file: None,
        config_file: Some(config_file),
    }
}

/// Generate units for a JDC instance (runs alongside the mint on operator side).
pub fn generate_jdc_unit(config: &JdcConfig) -> GeneratedUnits {
    let data_dir = dirs_jdc_data_dir();
    let config_path = data_dir.join("jdc-config.toml");

    let mut toml = String::new();

    // Top-level JDC config
    toml.push_str(&format!(
        "listening_address = \"{}\"\n",
        config.listening_address
    ));
    toml.push_str("max_supported_version = 2\n");
    toml.push_str("min_supported_version = 2\n");
    toml.push_str(&format!(
        "authority_public_key = \"{}\"\n",
        config.authority_public_key
    ));
    toml.push_str(&format!(
        "authority_secret_key = \"{}\"\n",
        config.authority_secret_key
    ));
    toml.push_str("cert_validity_sec = 3600\n");
    toml.push_str("shares_per_minute = 6.0\n");
    toml.push_str("share_batch_size = 10\n");
    toml.push_str(&format!("mode = \"{}\"\n", config.mode.as_str()));
    toml.push_str("jdc_signature = \"ehash-jdc\"\n");
    toml.push_str("supported_extensions = [0x0002]\n");
    toml.push_str(&format!("monitoring_address = \"0.0.0.0:9091\"\n"));
    toml.push_str("monitoring_cache_refresh_secs = 15\n");
    toml.push('\n');

    // Solo mining needs a coinbase script; with mint enabled it's overridden at runtime
    if config.mode == JdcMode::SoloMining && config.upstreams.is_empty() {
        toml.push_str("upstreams = []\n");
    } else {
        // Upstreams
        for upstream in &config.upstreams {
            toml.push_str("[[upstreams]]\n");
            toml.push_str(&format!(
                "authority_pubkey = \"{}\"\n",
                upstream.authority_pubkey
            ));
            toml.push_str(&format!("pool_address = \"{}\"\n", upstream.pool_address));
            toml.push_str(&format!("pool_port = {}\n", upstream.pool_port));
            toml.push_str(&format!("jds_address = \"{}\"\n", upstream.jds_address));
            toml.push_str(&format!("jds_port = {}\n", upstream.jds_port));
            toml.push_str(&format!("user_identity = \"{}\"\n", upstream.user_identity));
            toml.push('\n');
        }
    }

    // Template provider
    match &config.tp_type {
        JdcTpType::Sv2Tp { address } => {
            toml.push_str("[template_provider_type.Sv2Tp]\n");
            toml.push_str(&format!("address = \"{}\"\n", address));
        }
        JdcTpType::BitcoinCoreIpc {
            version,
            network,
            data_dir,
        } => {
            toml.push_str("[template_provider_type.BitcoinCoreIpc]\n");
            toml.push_str(&format!("version = {}\n", version));
            toml.push_str(&format!("network = \"{}\"\n", network));
            let expanded = shellexpand_tilde(data_dir);
            toml.push_str(&format!("data_dir = \"{}\"\n", expanded));
            toml.push_str("fee_threshold = 1000\n");
            toml.push_str("min_interval = 10\n");
        }
    }
    toml.push('\n');

    // ehash-mint connection
    toml.push_str("[ehash_mint]\n");
    toml.push_str("enabled = true\n");
    toml.push_str(&format!("address = \"{}\"\n", config.mint_address));
    toml.push_str(&format!("port = {}\n", config.mint_port));
    toml.push_str(&format!(
        "authority_pubkey = \"{}\"\n",
        config.mint_authority_pubkey
    ));
    toml.push('\n');

    let config_file = ConfigFileOutput {
        path: config_path.clone(),
        contents: toml,
    };

    let exec_start = format!(
        "{} -c {}",
        config.jdc_binary.display(),
        config_path.display()
    );

    let units = vec![UnitConfig {
        unit_name: "ehash-jdc.service".into(),
        description: "ehash JDC (Job Declarator Client)".into(),
        exec_start,
        environment_file: None,
        after: vec!["ehash-mint.service".into()],
        restart_policy: RestartPolicy::OnFailure { restart_sec: 5 },
    }];

    GeneratedUnits {
        units,
        env_file: None,
        config_file: Some(config_file),
    }
}

/// Render a UnitConfig into a systemd unit file string.
pub fn render_unit_file(config: &UnitConfig) -> String {
    let mut sections = String::new();

    // [Unit]
    sections.push_str("[Unit]\n");
    sections.push_str(&format!("Description={}\n", config.description));
    if !config.after.is_empty() {
        sections.push_str(&format!("After={}\n", config.after.join(" ")));
    }

    // [Service]
    sections.push('\n');
    sections.push_str("[Service]\n");
    sections.push_str("Type=simple\n");
    sections.push_str(&format!("ExecStart={}\n", config.exec_start));
    if let Some(ref env_file) = config.environment_file {
        sections.push_str(&format!("EnvironmentFile={}\n", env_file.display()));
    }
    match &config.restart_policy {
        RestartPolicy::OnFailure { restart_sec } => {
            sections.push_str("Restart=on-failure\n");
            sections.push_str(&format!("RestartSec={}\n", restart_sec));
        }
        RestartPolicy::No => {
            sections.push_str("Restart=no\n");
        }
    }
    // Hardening
    sections.push_str("ProtectSystem=strict\n");
    sections.push_str("PrivateTmp=yes\n");
    sections.push_str("NoNewPrivileges=yes\n");
    sections.push_str("ProtectHome=read-only\n");
    sections.push_str(
        "ReadWritePaths=%h/.local/share/ehash-mint %h/.local/share/ehash-jdc %h/.local/share/ehash-translator %h/.local/share/bitcoin\n",
    );

    // [Install]
    sections.push('\n');
    sections.push_str("[Install]\n");
    sections.push_str("WantedBy=default.target\n");

    sections
}

/// Write all generated unit files, config file, and env file to disk, then reload and enable.
pub async fn write_units(units: &GeneratedUnits) -> Result<()> {
    let user_unit_dir = systemd_user_dir();
    fs::create_dir_all(&user_unit_dir)
        .with_context(|| format!("failed to create {}", user_unit_dir.display()))?;

    // Write config.toml (mode 0600 — contains keys).
    if let Some(ref config_file) = units.config_file {
        if let Some(parent) = config_file.path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&config_file.path)
            .with_context(|| {
                format!(
                    "failed to create config file {}",
                    config_file.path.display()
                )
            })?;
        f.write_all(config_file.contents.as_bytes())
            .with_context(|| {
                format!("failed to write config file {}", config_file.path.display())
            })?;
        info!("Wrote config file: {}", config_file.path.display());
    }

    // Write env file (mode 0600 for secrets).
    if let Some(ref env_file) = units.env_file {
        if let Some(parent) = env_file.path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&env_file.path)
            .with_context(|| format!("failed to create env file {}", env_file.path.display()))?;
        f.write_all(env_file.contents.as_bytes())
            .with_context(|| format!("failed to write env file {}", env_file.path.display()))?;

        info!("Wrote env file: {}", env_file.path.display());
    }

    // Write each unit file (mode 0644).
    let mut unit_names = Vec::new();
    for unit in &units.units {
        let unit_path = user_unit_dir.join(&unit.unit_name);
        let contents = render_unit_file(unit);

        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o644)
            .open(&unit_path)
            .with_context(|| format!("failed to create unit file {}", unit_path.display()))?;
        f.write_all(contents.as_bytes())
            .with_context(|| format!("failed to write unit file {}", unit_path.display()))?;

        info!("Wrote unit file: {}", unit_path.display());
        unit_names.push(unit.unit_name.clone());
    }

    // daemon-reload
    debug!("Running: systemctl --user daemon-reload");
    let output = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output()
        .await
        .context("failed to run systemctl --user daemon-reload")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        warn!("daemon-reload returned non-zero: {}", stderr);
    }

    // Enable each unit.
    for name in &unit_names {
        debug!("Running: systemctl --user enable {}", name);
        let output = Command::new("systemctl")
            .args(["--user", "enable", name])
            .output()
            .await
            .with_context(|| format!("failed to run systemctl --user enable {}", name))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            warn!("enable {} returned non-zero: {}", name, stderr);
        } else {
            info!("Enabled unit: {}", name);
        }
    }

    Ok(())
}

/// Generate a random 32-byte hex string for use as an SV2 authority secret key.
/// Reads from /dev/urandom since the rand crate is not available.
pub fn generate_authority_key() -> String {
    use std::io::Read;

    let mut buf = [0u8; 32];
    let mut file = fs::File::open("/dev/urandom").expect("failed to open /dev/urandom");
    file.read_exact(&mut buf)
        .expect("failed to read from /dev/urandom");

    buf.iter().map(|b| format!("{:02x}", b)).collect()
}

/// Returns ~/.config/systemd/user/
fn systemd_user_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".config/systemd/user")
}

/// Returns the directory for ehash environment files (~/.config/ehash-mint/).
fn dirs_env_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".config/ehash-mint")
}

/// Returns ~/.local/share/ehash-mint/
fn dirs_data_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".local/share/ehash-mint")
}

/// Returns ~/.local/share/ehash-jdc/
fn dirs_jdc_data_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".local/share/ehash-jdc")
}

/// Returns ~/.local/share/ehash-translator/
fn dirs_translator_data_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".local/share/ehash-translator")
}

/// Expand ~ to $HOME in a path string.
fn shellexpand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        format!("{}/{}", home, rest)
    } else {
        path.to_string()
    }
}

/// Parse a Bitcoin RPC URL like "http://127.0.0.1:8332" into (host, port, scheme).
fn parse_rpc_url(url: &str) -> (String, u16, String) {
    let scheme = if url.starts_with("https://") {
        "https"
    } else {
        "http"
    };
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let (host, port) = if let Some((h, p)) = without_scheme.split_once(':') {
        (h.to_string(), p.parse::<u16>().unwrap_or(8332))
    } else {
        (without_scheme.to_string(), 8332)
    };
    (host, port, scheme.to_string())
}

/// Format a tranche float for TOML output. Uses scientific notation for very small values,
/// plain decimal otherwise.
fn format_tranche_float(v: f64) -> String {
    if v == 0.0 {
        "0.0".to_string()
    } else if v < 0.001 {
        format!("{:e}", v)
    } else {
        format!("{}", v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_jdc_ipc_config_carries_bitcoin_core_version() {
        let config = JdcConfig {
            jdc_binary: PathBuf::from("/usr/bin/ehash-jdc"),
            listening_address: "127.0.0.1:34265".to_string(),
            authority_public_key: "pub".to_string(),
            authority_secret_key: "sec".to_string(),
            mode: JdcMode::SoloMining,
            tp_type: JdcTpType::BitcoinCoreIpc {
                version: 31,
                network: "regtest".to_string(),
                data_dir: "/tmp/bitcoin".to_string(),
            },
            mint_address: "127.0.0.1".to_string(),
            mint_port: 34266,
            mint_authority_pubkey: "mint".to_string(),
            upstreams: vec![],
        };
        let contents = generate_jdc_unit(&config).config_file.unwrap().contents;
        let section = contents
            .split("[template_provider_type.BitcoinCoreIpc]\n")
            .nth(1)
            .expect("IPC section");
        assert!(section.starts_with("version = 31\n"), "{section}");
    }
}
