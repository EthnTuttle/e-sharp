use std::path::PathBuf;

use anyhow::{bail, Result};
use tokio::process::Command;
use tracing::{debug, info, warn};

/// Result of searching for a binary on the system.
#[derive(Debug, Clone)]
pub struct BinaryInfo {
    pub path: PathBuf,
    pub version: Option<String>,
    pub source: DiscoverySource,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DiscoverySource {
    Path,       // Found via which/PATH
    NixProfile, // Found in ~/.nix-profile/bin/
    NixSystem,  // Found in /run/current-system/sw/bin/ (NixOS)
    CargoBin,   // Found in ~/.cargo/bin/
    LocalBuild, // Found in ./target/release/
    Manual,     // User-provided path
}

/// Search for a binary by name across all known locations.
/// Returns the first match found, in priority order:
/// 1. PATH (via `which`)
/// 2. ~/.nix-profile/bin/
/// 3. /run/current-system/sw/bin/ (NixOS)
/// 4. ~/.cargo/bin/
/// 5. <workspace_root>/target/release/
pub async fn locate_binary(name: &str) -> Option<BinaryInfo> {
    // 1. Try PATH via `which`
    if let Some(info) = try_which(name).await {
        info!("Found {} via PATH at {}", name, info.path.display());
        return Some(info);
    }

    // 2. Try ~/.nix-profile/bin/
    if let Some(home) = home_dir() {
        let nix_profile_path = home.join(".nix-profile").join("bin").join(name);
        if let Some(info) = try_path(&nix_profile_path, DiscoverySource::NixProfile).await {
            info!(
                "Found {} in nix-profile at {}",
                name,
                info.path.display()
            );
            return Some(info);
        }
    }

    // 3. Try /run/current-system/sw/bin/ (NixOS)
    if is_nixos() {
        let nixos_path = PathBuf::from("/run/current-system/sw/bin").join(name);
        if let Some(info) = try_path(&nixos_path, DiscoverySource::NixSystem).await {
            info!("Found {} in NixOS system at {}", name, info.path.display());
            return Some(info);
        }
    }

    // 4. Try ~/.cargo/bin/
    if let Some(home) = home_dir() {
        let cargo_path = home.join(".cargo").join("bin").join(name);
        if let Some(info) = try_path(&cargo_path, DiscoverySource::CargoBin).await {
            info!("Found {} in cargo bin at {}", name, info.path.display());
            return Some(info);
        }
    }

    // 5. Try <workspace_root>/target/release/
    if let Some(workspace_root) = find_workspace_root() {
        let local_path = workspace_root.join("target").join("release").join(name);
        if let Some(info) = try_path(&local_path, DiscoverySource::LocalBuild).await {
            info!(
                "Found {} in local build at {}",
                name,
                info.path.display()
            );
            return Some(info);
        }
    }

    warn!("Binary '{}' not found in any known location", name);
    None
}

/// Detect if running on NixOS (presence of /etc/nixos/ or NIX_PROFILES env var).
pub fn is_nixos() -> bool {
    std::env::var("NIX_PROFILES").is_ok() || std::path::Path::new("/etc/nixos").exists()
}

/// Build a binary from source using `cargo build --release`.
/// Returns the path to the built binary on success.
pub async fn build_from_source(name: &str) -> Result<BinaryInfo> {
    let workspace_root = find_workspace_root()
        .ok_or_else(|| anyhow::anyhow!("could not locate workspace root (Cargo.toml with [workspace])"))?;

    let (package, bin_name) = match name {
        "ehash-mint" => ("ehash-mint", "ehash-mint"),
        "translator-sv2" => ("translator_sv2", "translator_sv2"),
        "iroh-tunnel" => ("ehash-iroh", "iroh-tunnel"),
        other => bail!("unknown binary '{}' — cannot determine crate to build", other),
    };

    info!("Building {} (package={}, bin={}) from source at {}", name, package, bin_name, workspace_root.display());

    let output = Command::new("cargo")
        .args(["build", "--release", "-p", package, "--bin", bin_name])
        .current_dir(&workspace_root)
        .output()
        .await
        .map_err(|e| anyhow::anyhow!("failed to spawn cargo: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last_lines: String = stderr.lines().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        bail!("cargo build failed:\n{}", last_lines);
    }

    let binary_path = workspace_root.join("target").join("release").join(bin_name);
    let version = get_version(&binary_path).await;

    info!("Successfully built {} at {}", name, binary_path.display());

    Ok(BinaryInfo {
        path: binary_path,
        version,
        source: DiscoverySource::LocalBuild,
    })
}

/// Validate that a user-provided path is an executable binary.
pub async fn validate_binary(path: &PathBuf, expected_name: &str) -> Result<BinaryInfo> {
    // Check the file exists
    let metadata = tokio::fs::metadata(path).await?;
    if !metadata.is_file() {
        bail!("{} is not a regular file", path.display());
    }

    // Check it is executable (Unix permissions)
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = metadata.permissions().mode();
        if mode & 0o111 == 0 {
            bail!("{} is not executable", path.display());
        }
    }

    // Verify the filename matches the expected binary name
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if file_name != expected_name {
        warn!(
            "Binary filename '{}' does not match expected '{}'",
            file_name, expected_name
        );
    }

    // Try to get version
    let version = get_version(path).await;

    Ok(BinaryInfo {
        path: path.clone(),
        version,
        source: DiscoverySource::Manual,
    })
}

/// Try to find a binary via `which`.
async fn try_which(name: &str) -> Option<BinaryInfo> {
    let output = Command::new("which")
        .arg(name)
        .output()
        .await
        .ok()?;

    if !output.status.success() {
        debug!("`which {}` returned non-zero", name);
        return None;
    }

    let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path_str.is_empty() {
        return None;
    }

    let path = PathBuf::from(&path_str);

    // Classify the source based on the resolved path
    let source = classify_path(&path);

    let version = get_version(&path).await;

    Some(BinaryInfo {
        path,
        version,
        source,
    })
}

/// Try a specific filesystem path, checking it exists and is executable.
async fn try_path(path: &PathBuf, source: DiscoverySource) -> Option<BinaryInfo> {
    let metadata = tokio::fs::metadata(path).await.ok()?;

    if !metadata.is_file() {
        return None;
    }

    // Check executable permission on Unix
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = metadata.permissions().mode();
        if mode & 0o111 == 0 {
            debug!("{} exists but is not executable", path.display());
            return None;
        }
    }

    let version = get_version(path).await;

    Some(BinaryInfo {
        path: path.clone(),
        version,
        source,
    })
}

/// Get the version string of a binary by running `<path> --version`.
/// Returns the first line of stdout, with a 5-second timeout.
async fn get_version(path: &PathBuf) -> Option<String> {
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        Command::new(path).arg("--version").output(),
    )
    .await;

    match result {
        Ok(Ok(output)) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let first_line = stdout.lines().next()?.trim().to_string();
            if first_line.is_empty() {
                None
            } else {
                Some(first_line)
            }
        }
        Ok(Ok(_)) => {
            debug!("{} --version returned non-zero", path.display());
            None
        }
        Ok(Err(e)) => {
            debug!("Failed to run {} --version: {}", path.display(), e);
            None
        }
        Err(_) => {
            warn!("{} --version timed out after 5 seconds", path.display());
            None
        }
    }
}

/// Classify a path found via `which` into a more specific source.
fn classify_path(path: &PathBuf) -> DiscoverySource {
    let path_str = path.to_string_lossy();

    if path_str.contains(".nix-profile/bin") {
        DiscoverySource::NixProfile
    } else if path_str.starts_with("/run/current-system/sw/bin") {
        DiscoverySource::NixSystem
    } else if path_str.contains(".cargo/bin") {
        DiscoverySource::CargoBin
    } else if path_str.contains("/target/release/") {
        DiscoverySource::LocalBuild
    } else {
        DiscoverySource::Path
    }
}

/// Find the workspace root by walking up from the current directory.
fn find_workspace_root() -> Option<PathBuf> {
    let mut dir = std::env::current_dir().ok()?;

    loop {
        let cargo_toml = dir.join("Cargo.toml");
        if cargo_toml.exists() {
            // Check if this is a workspace Cargo.toml
            if let Ok(contents) = std::fs::read_to_string(&cargo_toml) {
                if contents.contains("[workspace]") {
                    return Some(dir);
                }
            }
        }

        if !dir.pop() {
            break;
        }
    }

    None
}

/// Get the user's home directory.
fn home_dir() -> Option<PathBuf> {
    std::env::var("HOME").ok().map(PathBuf::from)
}
