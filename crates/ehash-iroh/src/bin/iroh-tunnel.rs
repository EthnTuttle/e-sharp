//! iroh-tunnel: Local TCP listener that bridges to a remote Iroh endpoint.
//!
//! The translator connects to localhost:<listen_port> as its "upstream pool".
//! This binary forwards that TCP connection over Iroh (QUIC) to the remote
//! node running JDC/mint, using ALPN_EHASH_SV2_V1.
//!
//! Usage:
//!   iroh-tunnel --remote <node_id> --listen-port 33333 [--config-dir ~/.ehash/iroh]
//!
//! The translator config should point upstream to 127.0.0.1:<listen_port>.

use std::path::PathBuf;

use anyhow::{Context, Result};
use iroh::endpoint::presets::N0;
use iroh::{Endpoint, EndpointId};
use tokio::io;
use tokio::net::TcpListener;
use tracing::{error, info, warn};

const ALPN_EHASH_SV2_V1: &[u8] = b"/ehash/sv2/1";

#[derive(Debug)]
struct Args {
    remote_node_id: EndpointId,
    listen_port: u16,
    config_dir: PathBuf,
}

fn parse_args() -> Result<Args> {
    let mut args = std::env::args().skip(1);
    let mut remote: Option<String> = None;
    let mut port: u16 = 33333;
    let mut config_dir = dirs_home().join(".ehash").join("iroh");

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--remote" | "-r" => {
                remote = Some(args.next().context("--remote requires a node_id value")?);
            }
            "--listen-port" | "-p" => {
                port = args
                    .next()
                    .context("--listen-port requires a port number")?
                    .parse()
                    .context("invalid port number")?;
            }
            "--config-dir" | "-c" => {
                config_dir = PathBuf::from(
                    args.next().context("--config-dir requires a path")?,
                );
            }
            "--help" | "-h" => {
                eprintln!(
                    "iroh-tunnel: bridge local TCP to a remote Iroh endpoint\n\n\
                     Usage:\n  \
                       iroh-tunnel --remote <node_id> [--listen-port 33333] [--config-dir ~/.ehash/iroh]\n\n\
                     The translator points upstream at 127.0.0.1:<listen_port>.\n\
                     Traffic is forwarded over Iroh to the remote JDC/mint node."
                );
                std::process::exit(0);
            }
            other => {
                anyhow::bail!("unknown argument: {}", other);
            }
        }
    }

    let remote_str = remote.context("--remote <node_id> is required")?;
    let remote_node_id: EndpointId = remote_str
        .parse()
        .context("invalid node_id format for --remote")?;

    Ok(Args {
        remote_node_id,
        listen_port: port,
        config_dir,
    })
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    warn!("THIS IS ALPHA SOFTWARE — USE AT YOUR OWN RISK");

    let args = parse_args()?;

    // Load or generate a persistent identity for this tunnel
    let key = ehash_iroh::identity::load_or_generate_key(&args.config_dir)?;
    let our_id = key.public();
    info!(node_id = %our_id, "Local tunnel identity");

    let endpoint = Endpoint::builder(N0)
        .secret_key(key)
        .alpns(vec![ALPN_EHASH_SV2_V1.to_vec()])
        .bind()
        .await
        .context("binding Iroh endpoint")?;

    info!(
        remote = %args.remote_node_id,
        listen_port = args.listen_port,
        "Starting TCP→Iroh tunnel"
    );

    let listener = TcpListener::bind(format!("127.0.0.1:{}", args.listen_port))
        .await
        .with_context(|| format!("binding TCP listener on port {}", args.listen_port))?;

    info!("Listening on 127.0.0.1:{}", args.listen_port);

    loop {
        let (tcp_stream, peer_addr) = listener.accept().await?;
        info!(%peer_addr, "Accepted TCP connection from translator");

        let ep = endpoint.clone();
        let remote_id = args.remote_node_id;

        tokio::spawn(async move {
            if let Err(e) = handle_connection(ep, remote_id, tcp_stream).await {
                error!(%peer_addr, "Tunnel session error: {:#}", e);
            }
        });
    }
}

async fn handle_connection(
    endpoint: Endpoint,
    remote_id: EndpointId,
    tcp_stream: tokio::net::TcpStream,
) -> Result<()> {
    info!(%remote_id, "Dialing remote over Iroh...");

    let conn = endpoint
        .connect(remote_id, ALPN_EHASH_SV2_V1)
        .await
        .context("connecting to remote Iroh node")?;

    info!("Iroh connection established, opening bidirectional stream");

    let (send, recv) = conn
        .open_bi()
        .await
        .context("opening bidirectional stream")?;

    let (mut tcp_read, mut tcp_write) = tcp_stream.into_split();
    let mut iroh_read = recv;
    let mut iroh_write = send;

    // Bridge TCP ↔ Iroh bidirectionally
    let tcp_to_iroh = io::copy(&mut tcp_read, &mut iroh_write);
    let iroh_to_tcp = io::copy(&mut iroh_read, &mut tcp_write);

    tokio::select! {
        result = tcp_to_iroh => {
            match result {
                Ok(bytes) => info!(bytes, "TCP→Iroh half closed"),
                Err(e) => warn!("TCP→Iroh error: {}", e),
            }
        }
        result = iroh_to_tcp => {
            match result {
                Ok(bytes) => info!(bytes, "Iroh→TCP half closed"),
                Err(e) => warn!("Iroh→TCP error: {}", e),
            }
        }
    }

    Ok(())
}

fn dirs_home() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}
