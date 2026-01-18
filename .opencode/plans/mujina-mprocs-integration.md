# Plan: Mujina + mprocs Integration with ehash-dev

## Overview

Integrate mujina-miner into the ehash-dev environment and restructure mprocs to:
1. Run `ehash-dev up` as the orchestrator in one pane
2. Provide an interactive user shell for commands
3. Tail individual service logs in remaining panes

## Files to Create/Modify

### 1. `flake.nix` - Add mujina-miner derivation

Add after the `bitcoinCoreWithIpc` derivation (around line 75):

```nix
        # Mujina miner - open source Bitcoin mining software
        # Supports CPU mining for testing and Bitaxe hardware via USB
        # https://github.com/256foundation/mujina
        mujinaMiner = pkgs.rustPlatform.buildRustPackage rec {
          pname = "mujina-miner";
          version = "unstable-2026-01-12";

          src = pkgs.fetchFromGitHub {
            owner = "256foundation";
            repo = "mujina";
            rev = "9c6259ab048c990dd66906a951e142ba8db52f42";
            hash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="; # TODO: compute with nix build
          };

          cargoHash = "sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="; # TODO: compute with nix build

          nativeBuildInputs = with pkgs; [ pkg-config ];
          buildInputs = with pkgs; [ udev openssl ];

          # Only build the miner binary
          cargoBuildFlags = [ "-p" "mujina-miner" ];

          meta = with pkgs.lib; {
            description = "Open-source Bitcoin mining software";
            homepage = "https://github.com/256foundation/mujina";
            license = licenses.gpl3Plus;
            platforms = platforms.linux;
          };
        };
```

Add to `buildInputs` (around line 155):
```nix
            # Mining software
            mujinaMiner
```

Update `shellHook` to show new commands:
```nix
          shellHook = ''
            echo ""
            echo "╔══════════════════════════════════════════════════════════════╗"
            echo "║           e# (ehash) Development Environment                 ║"
            echo "╚══════════════════════════════════════════════════════════════╝"
            echo ""
            
            # Add local binaries to PATH
            export PATH="$PWD/target/release:$PATH"

            # Check if binaries need to be built
            if [ ! -f "$PWD/target/release/ehash-jdc" ] || [ ! -f "$PWD/target/release/pool_sv2" ] || [ ! -f "$PWD/target/release/jd_server" ]; then
              echo "Building all binaries (first time setup, may take a few minutes)..."
              just build-all
              echo ""
            fi

            echo "Rust:     $(rustc --version)"
            echo "Bitcoin:  $(bitcoind --version 2>&1 | head -1)"
            echo "mprocs:   $(mprocs --version)"
            echo "mujina:   $(mujina-miner --version 2>&1 | head -1 || echo 'not built yet')"
            echo ""
            echo "Commands:"
            echo "  just dev       - Start dev environment with TUI (recommended)"
            echo "  just dev-up    - Start dev environment (no TUI)"
            echo "  just dev-fund  - Generate regtest blocks"
            echo ""
          '';
```

---

### 2. `crates/ehash-dev/src/services/mujina.rs` - New file

```rust
//! Mujina miner service (CPU mining for testing).

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use tracing::info;

use super::{Service, find_binary};
use crate::config::MujinaConfig;
use crate::process::ProcessManager;
use crate::test_keys::TEST_EHASH_HPUB;

/// Mujina miner service for CPU mining in the dev environment.
pub struct MujinaService {
    config: MujinaConfig,
    translator_port: u16,
}

impl MujinaService {
    /// Creates a new mujina service.
    pub fn new(config: MujinaConfig, translator_port: u16) -> Self {
        Self {
            config,
            translator_port,
        }
    }
}

#[async_trait]
impl Service for MujinaService {
    fn name(&self) -> &str {
        "mujina"
    }

    async fn start(&self, manager: &mut ProcessManager) -> anyhow::Result<()> {
        let bin = find_binary("mujina-miner", &self.config.bin);

        // Environment variables for CPU mining mode
        let env = [
            (
                "MUJINA_POOL_URL",
                format!("stratum+tcp://127.0.0.1:{}", self.translator_port),
            ),
            (
                "MUJINA_POOL_USER",
                format!("{}.mujina", TEST_EHASH_HPUB),
            ),
            ("MUJINA_POOL_PASS", "x".to_string()),
            (
                "MUJINA_CPUMINER_THREADS",
                self.config.threads.to_string(),
            ),
            ("MUJINA_USB_DISABLE", "1".to_string()),
            (
                "MUJINA_POOL_FORCED_RATE",
                self.config.forced_rate.to_string(),
            ),
            ("RUST_LOG", "mujina_miner=info".to_string()),
        ];

        let env_refs: Vec<(&str, String)> = env
            .iter()
            .map(|(k, v)| (*k, v.clone()))
            .collect();

        manager
            .spawn(self.name(), &bin, &[], &env_refs, None)
            .await?;

        info!(
            "mujina started (CPU mining, {} threads, target {} shares/min)",
            self.config.threads, self.config.forced_rate
        );
        Ok(())
    }

    async fn wait_ready(&self, _timeout: Duration) -> anyhow::Result<()> {
        // Mujina connects outbound to translator, no port to poll
        // Give it a moment to start up
        tokio::time::sleep(Duration::from_secs(2)).await;
        Ok(())
    }

    fn port(&self) -> Option<u16> {
        // Mujina doesn't listen on a port
        None
    }
}
```

---

### 3. `crates/ehash-dev/src/services/mod.rs` - Add mujina export

Add to the module list:
```rust
pub mod mujina;
```

---

### 4. `crates/ehash-dev/src/config.rs` - Add MujinaConfig

Add to the `DevConfig` struct:
```rust
    /// Mujina miner configuration
    #[serde(default)]
    pub mujina: MujinaConfig,
```

Update `Default for DevConfig`:
```rust
            mujina: MujinaConfig::default(),
```

Add the new config struct after `TranslatorConfig`:
```rust
/// Mujina miner configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MujinaConfig {
    /// Path to mujina-miner binary
    #[serde(default = "default_mujina_bin")]
    pub bin: String,

    /// Number of CPU mining threads
    #[serde(default = "default_mujina_threads")]
    pub threads: u32,

    /// Target share rate (shares per minute) for testing
    #[serde(default = "default_mujina_forced_rate")]
    pub forced_rate: u32,
}

impl Default for MujinaConfig {
    fn default() -> Self {
        Self {
            bin: default_mujina_bin(),
            threads: default_mujina_threads(),
            forced_rate: default_mujina_forced_rate(),
        }
    }
}

fn default_mujina_bin() -> String {
    "mujina-miner".to_string()
}

fn default_mujina_threads() -> u32 {
    2
}

fn default_mujina_forced_rate() -> u32 {
    6
}
```

---

### 5. `crates/ehash-dev/src/env.rs` - Add mujina to startup sequence

Add import:
```rust
use crate::services::mujina::MujinaService;
```

Add after translator startup (around line 93):
```rust
        // 7. Start mujina miner
        let mujina = MujinaService::new(
            self.config.mujina.clone(),
            self.config.translator.port,
        );
        self.start_service(&mujina).await?;
```

Update `print_status` to show mujina port info (it's N/A since mujina connects outbound).

---

### 6. `scripts/mprocs-shell.sh` - New file

```bash
#!/usr/bin/env bash
# Shell initialization for mprocs user pane
# This provides a convenient environment for interacting with ehash-dev

# Set up environment variables for ehash-dev
export EHASH_DATA_DIR="${PWD}/.ehash-dev"
export EHASH_LOGS_DIR="${EHASH_DATA_DIR}/logs"
export EHASH_CONFIG_DIR="${EHASH_DATA_DIR}/config"

# Bitcoin CLI helper - pre-configured for regtest
alias btc="bitcoin-cli -regtest -datadir=${EHASH_DATA_DIR}/bitcoind -rpcport=18443 -rpcuser=ehashdev -rpcpassword=ehashdev"

# Useful aliases
alias fund="ehash-dev fund"
alias fund10="ehash-dev fund --blocks 10"
alias fund100="ehash-dev fund --blocks 100"
alias logs="ls -la ${EHASH_LOGS_DIR}"

# Show help on startup
echo ""
echo "╔══════════════════════════════════════════════════════════════╗"
echo "║              ehash Development Shell                         ║"
echo "╚══════════════════════════════════════════════════════════════╝"
echo ""
echo "Available commands:"
echo "  fund          - Generate blocks (default: 10)"
echo "  fund10        - Generate 10 blocks"
echo "  fund100       - Generate 100 blocks"
echo "  btc <cmd>     - Run bitcoin-cli commands"
echo "  logs          - List log files"
echo ""
echo "Environment:"
echo "  EHASH_DATA_DIR:   ${EHASH_DATA_DIR}"
echo "  EHASH_LOGS_DIR:   ${EHASH_LOGS_DIR}"
echo ""
echo "Ports:"
echo "  Bitcoin RPC:       127.0.0.1:18443"
echo "  Template Provider: 127.0.0.1:8442"
echo "  Pool:              127.0.0.1:34255"
echo "  JDS:               127.0.0.1:34264"
echo "  ehash-jdc:         127.0.0.1:34265"
echo "  ehash-translator:  127.0.0.1:3333 (SV1 for miners)"
echo ""
```

---

### 7. `mprocs.yaml` - Rewrite completely

```yaml
# mprocs configuration for ehash development environment
# Run with: just dev (or mprocs directly)
#
# Architecture:
#   - 'user' pane: Interactive shell with helpers (btc, fund, etc.)
#   - 'ehash-dev' pane: Orchestrator that starts/manages all services
#   - Other panes: Tail individual service log files
#
# The ehash-dev process handles all dependency ordering and health checks.
# mprocs just provides a TUI for viewing logs and running commands.

# Global log directory
log_dir: .ehash-dev/logs

procs:
  # Interactive shell for dev commands
  user:
    shell: "bash --init-file scripts/mprocs-shell.sh"
    stop: SIGKILL

  # Orchestrator - runs ehash-dev up and manages all services
  ehash-dev:
    shell: "ehash-dev up"
    stop: SIGKILL

  # Log tailers for each service
  bitcoind:
    shell: "tail -n +0 -F .ehash-dev/logs/bitcoind.log"
    stop: SIGKILL

  template-provider:
    shell: "tail -n +0 -F .ehash-dev/logs/template-provider.log"
    stop: SIGKILL

  pool:
    shell: "tail -n +0 -F .ehash-dev/logs/pool.log"
    stop: SIGKILL

  jds:
    shell: "tail -n +0 -F .ehash-dev/logs/jds.log"
    stop: SIGKILL

  ehash-jdc:
    shell: "tail -n +0 -F .ehash-dev/logs/ehash-jdc.log"
    stop: SIGKILL

  ehash-translator:
    shell: "tail -n +0 -F .ehash-dev/logs/ehash-translator.log"
    stop: SIGKILL

  mujina:
    shell: "tail -n +0 -F .ehash-dev/logs/mujina.log"
    stop: SIGKILL
```

---

### 8. `justfile` - Simplify dev commands

Replace the mprocs section (starting around line 112) with:

```just
# ============================================================================
# Development Environment Commands (mprocs-based)
# ============================================================================

# Start dev environment with TUI (recommended)
dev:
    @echo "Starting ehash development environment..."
    @echo ""
    @echo "Panes:"
    @echo "  [user]            - Interactive shell (btc, fund commands)"
    @echo "  [ehash-dev]       - Orchestrator logs"
    @echo "  [bitcoind, etc.]  - Individual service logs"
    @echo ""
    @echo "Keys:"
    @echo "  Up/Down or j/k    - Switch between panes"
    @echo "  q                 - Quit (stops all services)"
    @echo ""
    mprocs

# Start dev environment without TUI (logs to files)
dev-up:
    ehash-dev up

# Stop dev environment
dev-down:
    ehash-dev down

# Check dev environment status
dev-status:
    ehash-dev status

# Generate blocks
dev-fund count="10":
    ehash-dev fund --blocks {{count}}

# Clean dev environment data
dev-clean:
    ehash-dev clean
    rm -rf .ehash-dev

# View logs (when not using mprocs)
dev-logs service="":
    #!/usr/bin/env bash
    if [ -z "{{service}}" ]; then
        echo "Log files in .ehash-dev/logs/:"
        ls -la .ehash-dev/logs/*.log 2>/dev/null || echo "No log files found."
    else
        tail -f .ehash-dev/logs/{{service}}.log
    fi
```

Remove the old mprocs-* commands (mprocs-bg, mprocs-attach, mprocs-logs, etc.) as they're no longer needed.

---

## Hash Computation

After making the flake.nix changes, run:

```bash
nix build .#mujinaMiner
```

This will fail with the correct hash values. Update the `hash` and `cargoHash` fields with the computed values.

Alternatively, use `lib.fakeHash` initially:
```nix
hash = pkgs.lib.fakeHash;
cargoHash = pkgs.lib.fakeHash;
```

---

## Testing

After implementation:

1. Enter nix shell: `nix develop`
2. Build all binaries: `just build-all`
3. Start dev environment: `just dev`
4. Verify all panes show logs
5. In 'user' pane, run `fund` to generate blocks
6. Check mujina pane shows share submissions

---

## Summary of Changes

| File | Action |
|------|--------|
| `flake.nix` | Add mujina-miner derivation, update shell hook |
| `crates/ehash-dev/src/services/mujina.rs` | **NEW** - Mujina service |
| `crates/ehash-dev/src/services/mod.rs` | Add mujina export |
| `crates/ehash-dev/src/config.rs` | Add MujinaConfig |
| `crates/ehash-dev/src/env.rs` | Add mujina to startup |
| `scripts/mprocs-shell.sh` | **NEW** - Shell init script |
| `mprocs.yaml` | Rewrite for log tailing |
| `justfile` | Simplify dev commands |
