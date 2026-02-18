//! Service readiness polling utilities.

use std::future::Future;
use std::time::Duration;

use tokio::time::{sleep, timeout};
use tracing::{debug, warn};

/// Default polling interval (100ms).
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Default maximum wait time (60 seconds).
pub const DEFAULT_MAX_WAIT: Duration = Duration::from_secs(60);

/// Polls until a condition is met or timeout.
///
/// Uses exponential backoff starting from `initial_interval`.
pub async fn poll_until<F, Fut>(
    name: &str,
    mut check: F,
    initial_interval: Duration,
    max_wait: Duration,
) -> anyhow::Result<()>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let mut interval = initial_interval;
    let max_interval = Duration::from_secs(1);

    let result = timeout(max_wait, async {
        loop {
            if check().await {
                return Ok(());
            }
            debug!("{}: not ready, waiting {:?}", name, interval);
            sleep(interval).await;

            // Exponential backoff capped at max_interval
            interval = std::cmp::min(interval * 2, max_interval);
        }
    })
    .await;

    match result {
        Ok(Ok(())) => {
            debug!("{}: ready", name);
            Ok(())
        }
        Ok(Err(e)) => Err(e),
        Err(_) => {
            warn!("{}: timed out after {:?}", name, max_wait);
            anyhow::bail!("{} did not become ready within {:?}", name, max_wait)
        }
    }
}

/// Polls a TCP port until it's accepting connections.
pub async fn poll_tcp_port(
    name: &str,
    host: &str,
    port: u16,
    max_wait: Duration,
) -> anyhow::Result<()> {
    let addr = format!("{}:{}", host, port);

    poll_until(
        name,
        || async { tokio::net::TcpStream::connect(&addr).await.is_ok() },
        DEFAULT_POLL_INTERVAL,
        max_wait,
    )
    .await
}

/// Polls an HTTP endpoint until it returns a success status.
pub async fn poll_http(name: &str, url: &str, max_wait: Duration) -> anyhow::Result<()> {
    // For now, just check TCP connectivity to avoid reqwest dependency
    // In a full implementation, this would make an HTTP request
    let url_parts: Vec<&str> = url
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .collect();

    let host = url_parts.first().unwrap_or(&"localhost");
    let port: u16 = url_parts.get(1).and_then(|p| p.parse().ok()).unwrap_or(80);

    poll_tcp_port(name, host, port, max_wait).await
}

/// Polls Bitcoin Core RPC until it's responsive.
pub async fn poll_bitcoind_rpc(
    name: &str,
    host: &str,
    port: u16,
    max_wait: Duration,
) -> anyhow::Result<()> {
    // Just check TCP for now
    poll_tcp_port(name, host, port, max_wait).await
}

/// Polls until a file exists.
pub async fn poll_file_exists(
    name: &str,
    path: &std::path::Path,
    max_wait: Duration,
) -> anyhow::Result<()> {
    let path = path.to_path_buf();
    poll_until(
        name,
        || {
            let p = path.clone();
            async move { p.exists() }
        },
        DEFAULT_POLL_INTERVAL,
        max_wait,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn test_poll_tcp_port_success() {
        // Start a listener
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        // Poll should succeed immediately
        poll_tcp_port("test", "127.0.0.1", port, Duration::from_secs(1))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn test_poll_tcp_port_timeout() {
        // Poll a port that nothing is listening on
        let result = poll_tcp_port(
            "test",
            "127.0.0.1",
            59999, // Unlikely to be in use
            Duration::from_millis(200),
        )
        .await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_poll_until_immediate_success() {
        let result = poll_until(
            "test",
            || async { true },
            Duration::from_millis(10),
            Duration::from_secs(1),
        )
        .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_poll_until_eventual_success() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU32, Ordering};

        let counter = Arc::new(AtomicU32::new(0));
        let counter_clone = counter.clone();

        let result = poll_until(
            "test",
            || {
                let c = counter_clone.clone();
                async move { c.fetch_add(1, Ordering::SeqCst) >= 3 }
            },
            Duration::from_millis(10),
            Duration::from_secs(1),
        )
        .await;

        assert!(result.is_ok());
        assert!(counter.load(Ordering::SeqCst) >= 4);
    }
}
