//! ehash-dev CLI entry point.

use std::path::PathBuf;

use anyhow::Context;
use clap::{Parser, Subcommand};
use ehash_dev::{DevConfig, DevEnvironment};
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

/// Development environment manager for ehash.
#[derive(Parser, Debug)]
#[command(name = "ehash-dev")]
#[command(about = "Manage ehash development environment")]
struct Args {
    /// Path to configuration file
    #[arg(short, long, default_value = "ehash-dev.toml")]
    config: PathBuf,

    /// Data directory (overrides config)
    #[arg(short, long)]
    data_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Start all services
    Up,

    /// Stop all services
    Down,

    /// Show status of services
    Status,

    /// Tail logs from all services
    Logs {
        /// Service name to tail (all if not specified)
        #[arg(short, long)]
        service: Option<String>,

        /// Number of lines to show
        #[arg(short, long, default_value = "50")]
        lines: usize,

        /// Follow log output
        #[arg(short, long)]
        follow: bool,
    },

    /// Generate blocks and fund wallets
    Fund {
        /// Number of blocks to generate
        #[arg(short, long, default_value = "1")]
        blocks: u32,
    },

    /// Clean all data (stop services first)
    Clean,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let args = Args::parse();

    // Load config
    let mut config = if args.config.exists() {
        DevConfig::from_file(&args.config)?
    } else {
        DevConfig::default()
    };

    // Override data_dir if specified
    if let Some(data_dir) = args.data_dir {
        config.data_dir = data_dir;
        config.data_dir_is_user_specified = true;
    }

    match args.command {
        Commands::Up => {
            let mut env = DevEnvironment::new(config.clone());
            env.start().await?;

            // Write PID file so `down` can find and stop these processes
            let pid_file = config.link_dir.join("pids.json");
            let pids = env.running_pids();
            if !pids.is_empty() {
                if let Ok(json) = serde_json::to_string_pretty(&pids) {
                    let _ = tokio::fs::write(&pid_file, json).await;
                }
            }

            println!("\nPress Ctrl+C to stop all services...\n");

            // Wait for shutdown signal (Ctrl+C or SIGTERM)
            let mut sigterm =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;

            tokio::select! {
                _ = tokio::signal::ctrl_c() => {
                    println!("\nReceived Ctrl+C, shutting down...");
                }
                _ = sigterm.recv() => {
                    println!("\nReceived SIGTERM, shutting down...");
                }
            }

            let _ = tokio::fs::remove_file(&pid_file).await;
            env.stop().await?;
        }

        Commands::Down => {
            let pid_file = config.link_dir.join("pids.json");

            if !pid_file.exists() {
                println!(
                    "No running ehash-dev instance found (no PID file at {})",
                    pid_file.display()
                );
                return Ok(());
            }

            let json = tokio::fs::read_to_string(&pid_file)
                .await
                .context("Failed to read PID file")?;
            let pids: std::collections::HashMap<String, u32> =
                serde_json::from_str(&json).context("Failed to parse PID file")?;

            if pids.is_empty() {
                println!("No processes to stop.");
                let _ = tokio::fs::remove_file(&pid_file).await;
                return Ok(());
            }

            println!("Stopping {} service(s)...", pids.len());

            for (name, pid) in &pids {
                use nix::sys::signal::{Signal, kill};
                use nix::unistd::Pid;
                let nix_pid = Pid::from_raw(*pid as i32);
                match kill(nix_pid, Signal::SIGTERM) {
                    Ok(_) => println!("  Sent SIGTERM to {} (PID {})", name, pid),
                    Err(nix::errno::Errno::ESRCH) => {
                        println!("  {} (PID {}) already stopped", name, pid)
                    }
                    Err(e) => eprintln!("  Failed to stop {} (PID {}): {}", name, pid, e),
                }
            }

            // Wait for graceful shutdown
            tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;

            // SIGKILL any survivors
            for (name, pid) in &pids {
                use nix::sys::signal::{Signal, kill};
                use nix::unistd::Pid;
                let nix_pid = Pid::from_raw(*pid as i32);
                // kill with None = existence check (signal 0)
                if kill(nix_pid, None).is_ok() {
                    eprintln!("  {} (PID {}) still running, sending SIGKILL", name, pid);
                    let _ = kill(nix_pid, Signal::SIGKILL);
                }
            }

            let _ = tokio::fs::remove_file(&pid_file).await;
            println!("Done.");
        }

        Commands::Status => {
            let mut env = DevEnvironment::new(config);
            env.print_status();
        }

        Commands::Logs {
            service,
            lines,
            follow,
        } => {
            let logs_dir = config.logs_dir();

            if !logs_dir.exists() {
                println!("No logs directory found. Have you started the services?");
                return Ok(());
            }

            if let Some(service_name) = service {
                let log_file = logs_dir.join(format!("{}.log", service_name));
                tail_log(&log_file, lines, follow).await?;
            } else {
                // Show all logs
                let mut entries = tokio::fs::read_dir(&logs_dir).await?;
                while let Some(entry) = entries.next_entry().await? {
                    let path = entry.path();
                    if path.extension().map(|e| e == "log").unwrap_or(false) {
                        println!("=== {} ===", path.file_name().unwrap().to_string_lossy());
                        tail_log(&path, lines, false).await?;
                        println!();
                    }
                }
            }
        }

        Commands::Fund { blocks } => {
            let env = DevEnvironment::new(config);
            println!("Generating {} blocks...", blocks);
            env.generate_blocks(blocks).await?;
            println!("Done!");
        }

        Commands::Clean => {
            println!("Cleaning data directory: {}", config.data_dir.display());

            // First try to stop services
            let mut env = DevEnvironment::new(config.clone());
            let _ = env.stop().await;

            // Remove data directory
            if config.data_dir.exists() {
                tokio::fs::remove_dir_all(&config.data_dir).await?;
                println!("Data directory removed");
            } else {
                println!("Data directory does not exist");
            }
        }
    }

    Ok(())
}

async fn tail_log(path: &PathBuf, lines: usize, follow: bool) -> anyhow::Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncSeekExt, BufReader};

    if !path.exists() {
        println!("Log file not found: {}", path.display());
        return Ok(());
    }

    // Read and display the initial tail
    let content = tokio::fs::read_to_string(path).await?;
    let all_lines: Vec<&str> = content.lines().collect();
    let start = all_lines.len().saturating_sub(lines);
    for line in &all_lines[start..] {
        println!("{}", line);
    }

    if !follow {
        return Ok(());
    }

    // Follow mode: poll for new content
    let mut file = tokio::fs::File::open(path).await?;
    // Seek to end of current content
    let end_pos = file.seek(std::io::SeekFrom::End(0)).await?;
    let mut last_pos = end_pos;

    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                break;
            }
            _ = tokio::time::sleep(tokio::time::Duration::from_millis(250)) => {
                // Check if file has grown
                let metadata = match tokio::fs::metadata(path).await {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                let current_size = metadata.len();

                if current_size > last_pos {
                    file.seek(std::io::SeekFrom::Start(last_pos)).await?;
                    let mut reader = BufReader::new(&mut file);
                    let mut line = String::new();
                    loop {
                        line.clear();
                        match reader.read_line(&mut line).await {
                            Ok(0) => break, // EOF
                            Ok(_) => {
                                // Lines from the log file already include \n
                                print!("{}", line);
                            }
                            Err(_) => break,
                        }
                    }
                    last_pos = current_size;
                } else if current_size < last_pos {
                    // File was truncated/rotated — reopen from beginning
                    file = tokio::fs::File::open(path).await?;
                    last_pos = 0;
                }
            }
        }
    }

    Ok(())
}
