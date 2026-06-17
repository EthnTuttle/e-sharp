use std::time::Duration;

use tokio::net::TcpStream;
use tokio::time::{sleep, timeout};
use tracing::debug;

use crate::types::ServiceId;

pub async fn wait_healthy(service: ServiceId, port: u16, max_wait: Duration) -> bool {
    let addr = format!("127.0.0.1:{}", port);
    let mut interval = Duration::from_millis(100);
    let max_interval = Duration::from_secs(1);

    let result = timeout(max_wait, async {
        loop {
            if TcpStream::connect(&addr).await.is_ok() {
                return true;
            }
            debug!("{}: not ready on port {}, retrying...", service.name(), port);
            sleep(interval).await;
            interval = std::cmp::min(interval * 2, max_interval);
        }
    })
    .await;

    result.unwrap_or(false)
}

pub fn health_check_port(service: ServiceId, port_base: u16) -> Option<u16> {
    match service {
        ServiceId::Bitcoind => Some(port_base),      // RPC port
        ServiceId::Pool => Some(port_base + 5),
        ServiceId::Jds => Some(port_base + 6),
        ServiceId::Jdc => Some(port_base + 7),
        ServiceId::IrohTunnel => Some(port_base + 2), // TCP listen port for translator
        ServiceId::Translator => Some(port_base + 8),
        ServiceId::EhashMint => Some(port_base + 10), // HTTP port
        ServiceId::Lnd => Some(port_base + 14),       // RPC port
        ServiceId::Cln => Some(port_base + 16),
        ServiceId::Mujina => None, // fire-and-forget
    }
}
