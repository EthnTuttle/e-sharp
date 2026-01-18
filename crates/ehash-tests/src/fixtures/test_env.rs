//! Test environment fixture.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use ehash_dev::{DevConfig, DevEnvironment};
use tempfile::TempDir;

use crate::logging::{TestLogger, format_error};

/// Configuration for the test environment.
#[derive(Debug, Clone)]
pub struct TestEnvConfig {
    /// Whether to require ehash from downstream miners.
    pub require_ehash: bool,
    /// Default hpub for translators.
    pub default_hpub: Option<String>,
    /// Timeout for service startup.
    pub startup_timeout: Duration,
    /// Whether to keep logs on success (always kept on failure).
    pub keep_logs_on_success: bool,
}

impl Default for TestEnvConfig {
    fn default() -> Self {
        Self {
            require_ehash: false,
            default_hpub: None,
            startup_timeout: Duration::from_secs(60),
            keep_logs_on_success: false,
        }
    }
}

/// Test environment managing the full ehash stack.
///
/// This fixture provides:
/// - Automatic service startup/shutdown
/// - Log capture and reporting on failure
/// - Cleanup of temporary files
pub struct TestEnv {
    /// The test name for logging.
    test_name: String,
    /// Temporary directory for all data.
    temp_dir: TempDir,
    /// The development environment.
    env: Option<DevEnvironment>,
    /// Test logger.
    logger: TestLogger,
    /// Whether an error occurred.
    had_error: bool,
    /// Configuration.
    config: TestEnvConfig,
}

impl TestEnv {
    /// Creates a new test environment with default configuration.
    pub async fn new(test_name: &str) -> anyhow::Result<Self> {
        Self::with_config(test_name, TestEnvConfig::default()).await
    }

    /// Creates a new test environment with custom configuration.
    pub async fn with_config(test_name: &str, config: TestEnvConfig) -> anyhow::Result<Self> {
        let temp_dir = TempDir::new()?;
        let logs_dir = temp_dir.path().join("logs");

        let logger = TestLogger::init(test_name, &logs_dir);
        logger.section("Setting up test environment");

        // Create dev config
        let mut dev_config = DevConfig::default();
        dev_config.data_dir = temp_dir.path().to_path_buf();
        dev_config.jdc.require_ehash = config.require_ehash;

        if let Some(ref hpub) = config.default_hpub {
            dev_config.translator.default_hpub = Some(hpub.clone());
        }

        logger.info(&format!("Data directory: {}", temp_dir.path().display()));
        logger.info(&format!("Require ehash: {}", config.require_ehash));

        let mut test_env = Self {
            test_name: test_name.to_string(),
            temp_dir,
            env: None,
            logger,
            had_error: false,
            config,
        };

        // Try to start the environment
        match test_env.start_env(dev_config).await {
            Ok(()) => {
                test_env.logger.info("Environment started successfully");
                Ok(test_env)
            }
            Err(e) => {
                test_env.had_error = true;
                test_env
                    .logger
                    .error(&format!("Failed to start environment: {}", e));
                test_env.logger.error(&format_error(&e));
                test_env.dump_all_logs();
                Err(e)
            }
        }
    }

    async fn start_env(&mut self, config: DevConfig) -> anyhow::Result<()> {
        self.logger.section("Starting services");

        let mut env = DevEnvironment::new(config);

        // Start the environment
        env.start().await?;

        self.env = Some(env);
        Ok(())
    }

    /// Returns the data directory path.
    pub fn data_dir(&self) -> &std::path::Path {
        self.temp_dir.path()
    }

    /// Returns the logs directory path.
    pub fn logs_dir(&self) -> PathBuf {
        self.temp_dir.path().join("logs")
    }

    /// Returns port information for connecting to services.
    pub fn ports(&self) -> TestEnvPorts {
        if let Some(ref env) = self.env {
            let config = env.config();
            TestEnvPorts {
                bitcoind_rpc: config.bitcoind.rpc_port,
                pool: config.pool.port,
                jds: config.jds.port,
                template_provider: config.template_provider.port,
                jdc: config.jdc.port,
                translator: config.translator.port,
            }
        } else {
            TestEnvPorts::default()
        }
    }

    /// Generates blocks in the regtest chain.
    pub async fn generate_blocks(&self, count: u32) -> anyhow::Result<()> {
        self.logger.info(&format!("Generating {} blocks", count));

        if let Some(ref env) = self.env {
            env.generate_blocks(count).await?;
        }

        Ok(())
    }

    /// Marks the test as having an error (will dump logs on shutdown).
    pub fn mark_error(&mut self) {
        self.had_error = true;
    }

    /// Runs a test closure, capturing any errors.
    pub async fn run_test<F, Fut>(&mut self, test_fn: F) -> anyhow::Result<()>
    where
        F: FnOnce(&Self) -> Fut,
        Fut: std::future::Future<Output = anyhow::Result<()>>,
    {
        self.logger.section("Running test");

        match test_fn(self).await {
            Ok(()) => {
                self.logger.info("Test completed successfully");
                Ok(())
            }
            Err(e) => {
                self.had_error = true;
                self.logger.error(&format!("Test failed: {}", e));
                self.logger.error(&format_error(&e));
                Err(e)
            }
        }
    }

    /// Dumps all service logs.
    fn dump_all_logs(&self) {
        let logs_dir = self.logs_dir();

        if !logs_dir.exists() {
            self.logger.warn("Logs directory does not exist");
            return;
        }

        let mut service_logs = HashMap::new();

        if let Ok(entries) = std::fs::read_dir(&logs_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "log").unwrap_or(false) {
                    if let Some(name) = path.file_stem() {
                        service_logs.insert(name.to_string_lossy().to_string(), path.clone());
                    }
                }
            }
        }

        if !service_logs.is_empty() {
            self.logger.dump_logs_on_failure(&service_logs);
        }
    }

    /// Reads a service log file.
    pub fn read_service_log(&self, service: &str) -> Option<String> {
        let log_path = self.logs_dir().join(format!("{}.log", service));
        std::fs::read_to_string(log_path).ok()
    }

    /// Reads the last N lines from a service log.
    pub fn read_service_log_tail(&self, service: &str, lines: usize) -> Option<String> {
        let content = self.read_service_log(service)?;
        let all_lines: Vec<&str> = content.lines().collect();
        let start = all_lines.len().saturating_sub(lines);
        Some(all_lines[start..].join("\n"))
    }

    /// Shuts down the test environment.
    pub async fn shutdown(mut self) {
        self.logger.section("Shutting down");

        if let Some(mut env) = self.env.take() {
            if let Err(e) = env.stop().await {
                self.logger.error(&format!("Error during shutdown: {}", e));
                self.had_error = true;
            }
        }

        // Dump logs if there was an error
        if self.had_error {
            self.dump_all_logs();
        } else if self.config.keep_logs_on_success {
            self.logger
                .info("Logs preserved (keep_logs_on_success=true)");
            self.logger
                .info(&format!("Log directory: {}", self.logs_dir().display()));
        }

        self.logger.complete(!self.had_error);

        // If there was an error and we're keeping the temp dir for inspection
        if self.had_error {
            // Persist the temp directory path before dropping
            let path = self.temp_dir.path().to_path_buf();
            std::mem::forget(self.temp_dir); // Don't delete the temp dir
            eprintln!(
                "{}",
                format!(
                    "Test data preserved at: {}\nDelete manually after inspection.",
                    path.display()
                )
            );
        }
    }
}

/// Port information for test environment services.
#[derive(Debug, Clone, Default)]
pub struct TestEnvPorts {
    pub bitcoind_rpc: u16,
    pub pool: u16,
    pub jds: u16,
    pub template_provider: u16,
    pub jdc: u16,
    pub translator: u16,
}

impl TestEnvPorts {
    /// Returns the SV1 mining endpoint (translator).
    pub fn sv1_mining(&self) -> String {
        format!("127.0.0.1:{}", self.translator)
    }

    /// Returns the SV2 mining endpoint (JDC).
    pub fn sv2_mining(&self) -> String {
        format!("127.0.0.1:{}", self.jdc)
    }
}

/// Helper macro to run a test with the test environment.
#[macro_export]
macro_rules! test_with_env {
    ($test_name:expr, $config:expr, $test_fn:expr) => {{
        let mut env = $crate::TestEnv::with_config($test_name, $config)
            .await
            .expect("Failed to create test environment");

        let result = env.run_test($test_fn).await;

        env.shutdown().await;

        result
    }};
    ($test_name:expr, $test_fn:expr) => {{
        test_with_env!(
            $test_name,
            $crate::fixtures::test_env::TestEnvConfig::default(),
            $test_fn
        )
    }};
}
