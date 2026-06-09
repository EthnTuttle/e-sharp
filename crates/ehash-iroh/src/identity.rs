//! Key management for Iroh identity persistence.

use std::path::Path;

use anyhow::{Context, Result};
use iroh::SecretKey;
use tempfile::NamedTempFile;

// Re-export for convenience
pub use iroh::EndpointId;

/// Load an existing secret key from disk, or generate and persist a new one.
///
/// The key is stored at `<config_dir>/iroh.key` with 0600 permissions.
/// The derived NodeId (public key) is written to `<config_dir>/iroh.node_id`.
pub fn load_or_generate_key(config_dir: &Path) -> Result<SecretKey> {
    std::fs::create_dir_all(config_dir)
        .with_context(|| format!("creating config dir: {}", config_dir.display()))?;

    let key_path = config_dir.join("iroh.key");

    let key = if key_path.exists() {
        let bytes = std::fs::read(&key_path)
            .with_context(|| format!("reading key from {}", key_path.display()))?;
        let bytes: [u8; 32] = bytes
            .try_into()
            .map_err(|v: Vec<u8>| anyhow::anyhow!("invalid key length: {} (expected 32)", v.len()))?;
        SecretKey::from_bytes(&bytes)
    } else {
        let key = SecretKey::generate();

        // Atomic write with restrictive permissions
        let tmp = NamedTempFile::new_in(config_dir)
            .context("creating temp file for key")?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o600))
                .context("setting key file permissions")?;
        }

        std::fs::write(tmp.path(), key.to_bytes())
            .context("writing key to temp file")?;
        tmp.persist(&key_path)
            .context("persisting key file")?;

        key
    };

    // Write the public NodeId to a separate file for easy discovery
    let node_id = key.public();
    let node_id_path = config_dir.join("iroh.node_id");
    std::fs::write(&node_id_path, node_id.to_string())
        .with_context(|| format!("writing node_id to {}", node_id_path.display()))?;

    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_load_or_generate_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let key1 = load_or_generate_key(dir.path()).unwrap();
        let key2 = load_or_generate_key(dir.path()).unwrap();
        assert_eq!(key1.to_bytes(), key2.to_bytes());
    }

    #[test]
    fn test_node_id_file_written() {
        let dir = tempfile::tempdir().unwrap();
        let key = load_or_generate_key(dir.path()).unwrap();
        let node_id_str = std::fs::read_to_string(dir.path().join("iroh.node_id")).unwrap();
        assert_eq!(node_id_str, key.public().to_string());
    }
}
