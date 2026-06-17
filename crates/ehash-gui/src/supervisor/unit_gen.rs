use std::fs;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tokio::process::Command;
use tracing::{debug, info, warn};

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
}

pub struct EnvFileConfig {
    pub path: PathBuf,
    pub contents: String,
}

/// Generate units for an Operator role (runs mint + translator, optionally tunnel).
pub fn generate_operator_units(
    mint_binary: &Path,
    translator_binary: &Path,
    tunnel_binary: Option<&Path>,
    bitcoind_rpc_url: &str,
    cookie_path: Option<&Path>,
    authority_key: &str,
) -> GeneratedUnits {
    let env_dir = dirs_env_dir();
    let env_path = env_dir.join("ehash-mint.env");

    // Build env file contents.
    let mut env_lines = Vec::new();
    env_lines.push(format!("EHASH_MINT__BITCOIN_RPC__URL={}", bitcoind_rpc_url));
    if let Some(cookie) = cookie_path {
        env_lines.push(format!(
            "EHASH_MINT__BITCOIN_RPC__COOKIE_FILE={}",
            cookie.display()
        ));
    }
    env_lines.push(format!(
        "EHASH_MINT__SV2__AUTHORITY_SECRET_KEY={}",
        authority_key
    ));

    let env_file_config = EnvFileConfig {
        path: env_path.clone(),
        contents: env_lines.join("\n") + "\n",
    };

    let mut units = Vec::new();

    // ehash-mint.service
    units.push(UnitConfig {
        unit_name: "ehash-mint.service".into(),
        description: "ehash-mint SV2 pool daemon".into(),
        exec_start: mint_binary.display().to_string(),
        environment_file: Some(env_path.clone()),
        after: vec!["bitcoind.service".into()],
        restart_policy: RestartPolicy::OnFailure { restart_sec: 5 },
    });

    // ehash-translator.service
    units.push(UnitConfig {
        unit_name: "ehash-translator.service".into(),
        description: "ehash SV2 translator proxy".into(),
        exec_start: translator_binary.display().to_string(),
        environment_file: Some(env_path),
        after: vec!["ehash-mint.service".into()],
        restart_policy: RestartPolicy::OnFailure { restart_sec: 5 },
    });

    // Optional iroh-tunnel.service
    if let Some(tunnel_bin) = tunnel_binary {
        units.push(UnitConfig {
            unit_name: "iroh-tunnel.service".into(),
            description: "Iroh tunnel for remote miner connections".into(),
            exec_start: tunnel_bin.display().to_string(),
            environment_file: None,
            after: vec!["network-online.target".into()],
            restart_policy: RestartPolicy::OnFailure { restart_sec: 5 },
        });
    }

    GeneratedUnits {
        units,
        env_file: Some(env_file_config),
    }
}

/// Generate units for a Miner role (runs tunnel + translator pointing to local tunnel port).
pub fn generate_miner_units(
    translator_binary: &Path,
    tunnel_binary: &Path,
    remote_node_id: &str,
) -> GeneratedUnits {
    let mut units = Vec::new();

    // iroh-tunnel.service connecting to the remote operator node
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

    // ehash-translator.service pointing upstream to local tunnel port
    units.push(UnitConfig {
        unit_name: "ehash-translator.service".into(),
        description: "ehash SV2 translator proxy (miner mode)".into(),
        exec_start: format!(
            "{} --upstream 127.0.0.1:33333",
            translator_binary.display()
        ),
        environment_file: None,
        after: vec!["iroh-tunnel.service".into()],
        restart_policy: RestartPolicy::OnFailure { restart_sec: 5 },
    });

    GeneratedUnits {
        units,
        env_file: None,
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
        "ReadWritePaths=%h/.local/share/ehash-mint %h/.local/share/bitcoin\n",
    );

    // [Install]
    sections.push('\n');
    sections.push_str("[Install]\n");
    sections.push_str("WantedBy=default.target\n");

    sections
}

/// Write all generated unit files and env file to disk, then reload and enable.
pub async fn write_units(units: &GeneratedUnits) -> Result<()> {
    let user_unit_dir = systemd_user_dir();
    fs::create_dir_all(&user_unit_dir)
        .with_context(|| format!("failed to create {}", user_unit_dir.display()))?;

    // Write env file first (mode 0600 for secrets).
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
    file.read_exact(&mut buf).expect("failed to read from /dev/urandom");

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
