//! Credential loading from .env files for mainnet slots.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;

/// Load key=value pairs from a .env file.
/// Ignores comments (#) and empty lines. Strips optional quotes around values.
pub fn load_env_file(path: &Path) -> Result<HashMap<String, String>> {
    let contents = std::fs::read_to_string(path)?;
    let mut vars = HashMap::new();
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim().to_string();
            let value = value.trim().trim_matches('"').trim_matches('\'').to_string();
            vars.insert(key, value);
        }
    }
    Ok(vars)
}

/// Map BITCOIND_RPC_* env vars to EHASH_MINT__BITCOIN_RPC__* vars that ehash-mint expects.
pub fn map_rpc_env_vars(env: &HashMap<String, String>) -> HashMap<String, String> {
    let mut mapped = HashMap::new();
    let mappings = [
        ("BITCOIND_RPC_SCHEME", "EHASH_MINT__BITCOIN_RPC__SCHEME"),
        ("BITCOIND_RPC_HOST", "EHASH_MINT__BITCOIN_RPC__HOST"),
        ("BITCOIND_RPC_PORT", "EHASH_MINT__BITCOIN_RPC__PORT"),
        ("BITCOIND_RPC_USER", "EHASH_MINT__BITCOIN_RPC__USER"),
        ("BITCOIND_RPC_PASSWORD", "EHASH_MINT__BITCOIN_RPC__PASSWORD"),
    ];
    for (src, dst) in mappings {
        if let Some(val) = env.get(src) {
            mapped.insert(dst.to_string(), val.clone());
        }
    }
    mapped
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn test_load_env_file() {
        let mut file = NamedTempFile::new().unwrap();
        writeln!(
            file,
            r#"# Comment line
BITCOIND_RPC_USER=satoshi
BITCOIND_RPC_PASSWORD="hunter2"
BITCOIND_RPC_HOST='127.0.0.1'
EMPTY_LINE_BELOW=val

# Another comment
EHASH_MINT__MINT__MINT_SEED=deadbeef
"#
        )
        .unwrap();

        let vars = load_env_file(file.path()).unwrap();
        assert_eq!(vars.get("BITCOIND_RPC_USER").unwrap(), "satoshi");
        assert_eq!(vars.get("BITCOIND_RPC_PASSWORD").unwrap(), "hunter2");
        assert_eq!(vars.get("BITCOIND_RPC_HOST").unwrap(), "127.0.0.1");
        assert_eq!(vars.get("EMPTY_LINE_BELOW").unwrap(), "val");
        assert_eq!(
            vars.get("EHASH_MINT__MINT__MINT_SEED").unwrap(),
            "deadbeef"
        );
    }

    #[test]
    fn test_map_rpc_env_vars() {
        let mut env = HashMap::new();
        env.insert("BITCOIND_RPC_SCHEME".to_string(), "http".to_string());
        env.insert("BITCOIND_RPC_HOST".to_string(), "10.0.0.1".to_string());
        env.insert("BITCOIND_RPC_PORT".to_string(), "8332".to_string());
        env.insert("BITCOIND_RPC_USER".to_string(), "rpc".to_string());
        env.insert("BITCOIND_RPC_PASSWORD".to_string(), "pass".to_string());
        env.insert("UNRELATED_VAR".to_string(), "ignored".to_string());

        let mapped = map_rpc_env_vars(&env);
        assert_eq!(mapped.len(), 5);
        assert_eq!(
            mapped.get("EHASH_MINT__BITCOIN_RPC__SCHEME").unwrap(),
            "http"
        );
        assert_eq!(
            mapped.get("EHASH_MINT__BITCOIN_RPC__HOST").unwrap(),
            "10.0.0.1"
        );
        assert_eq!(
            mapped.get("EHASH_MINT__BITCOIN_RPC__PORT").unwrap(),
            "8332"
        );
        assert_eq!(mapped.get("EHASH_MINT__BITCOIN_RPC__USER").unwrap(), "rpc");
        assert_eq!(
            mapped.get("EHASH_MINT__BITCOIN_RPC__PASSWORD").unwrap(),
            "pass"
        );
        assert!(!mapped.contains_key("UNRELATED_VAR"));
    }
}
