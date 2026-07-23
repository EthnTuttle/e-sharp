//! Remote-backend session management for SSH-based systemd supervision.
//!
//! `RemoteConn` owns the single `openssh::Session` to the remote host plus its
//! reconnect policy (capped exponential backoff) and connect/op timeouts. It is
//! a pure connection manager: it never emits events or classifies unit state —
//! that is the supervisor's job. The session is wrapped in `Arc<Session>` so the
//! exact same connection can be shared read-only with the log-tailer task
//! (`openssh::Session` methods take `&self`), avoiding a second TCP/mux link.

use std::sync::Arc;
use std::time::{Duration, Instant};

use openssh::Session;

use crate::supervisor::ssh;

/// Per-operation timeout. Bounds how long a single remote systemctl call can
/// stall the supervisor's `select!` loop when the host is black-holed.
const SSH_OP_TIMEOUT: Duration = Duration::from_secs(8);
/// Connect timeout (DNS + TCP + SSH handshake + mux).
const SSH_CONN_TIMEOUT: Duration = Duration::from_secs(10);
const BACKOFF_MIN: Duration = Duration::from_secs(2);
const BACKOFF_MAX: Duration = Duration::from_secs(60);

/// Classified outcome of a systemctl op. `Transport` means the SSH layer failed
/// (host offline → Unreachable); `UnitError`/`Ok` mean the host answered (the
/// service state is a normal Stopped/Failed/Running truth).
pub enum RemoteOutcome<T> {
    Ok(T),
    UnitError,
    Transport,
}

/// Owns the supervisor-side SSH session and its reconnect state machine.
pub struct RemoteConn {
    host: String,
    session: Option<Arc<Session>>,
    backoff: Duration,
    /// Earliest instant at which a reconnect attempt is permitted.
    next_attempt: Instant,
    /// Set exactly once when a fresh session is established; the supervisor
    /// consumes it to push the `Arc` to the tailer and publish host health.
    just_connected: bool,
    /// Last reachability published, used to edge-debounce `RemoteHostHealth`.
    pub last_reachable: Option<bool>,
}

impl RemoteConn {
    pub fn new(host: String) -> Self {
        Self {
            host,
            session: None,
            backoff: BACKOFF_MIN,
            next_attempt: Instant::now(),
            just_connected: false,
            last_reachable: None,
        }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    /// Return a live session (cheap `Arc` clone), attempting a rate-limited
    /// reconnect if none is held. Returns `None` while inside the backoff
    /// window or when the connect attempt fails/times out.
    pub async fn session(&mut self) -> Option<Arc<Session>> {
        if let Some(s) = &self.session {
            return Some(s.clone());
        }
        if Instant::now() < self.next_attempt {
            return None; // in backoff: do not hammer the host
        }
        match tokio::time::timeout(SSH_CONN_TIMEOUT, ssh::connect(&self.host)).await {
            Ok(Ok(sess)) => {
                let arc = Arc::new(sess);
                self.session = Some(arc.clone());
                // Reset backoff only after we've confirmed a working op cycle
                // (see `mark_ok`), not merely on a successful handshake — a host
                // that accepts SSH but fails every systemctl op must stay gated.
                self.just_connected = true;
                Some(arc)
            }
            _ => {
                // connect error OR timeout: schedule the next attempt with backoff
                self.arm_backoff();
                None
            }
        }
    }

    /// Drop the current session and arm the reconnect gate so the next
    /// `session()` waits out the backoff window. Called on ANY transport
    /// failure (connect OR mid-op), so a host that accepts the handshake but
    /// fails/​times-out its systemctl ops cannot trigger a reconnect+health
    /// flap every tick.
    ///
    /// The backoff gate is (re-)armed ONLY when we actually tear down a live
    /// session here. When `session` is already `None` the op failed because no
    /// connect could be made — either the connect attempt in `session()` just
    /// ran and already armed the gate, or we are still inside the backoff
    /// window. Re-arming in that case would push `next_attempt` forward on
    /// every failing tick and the window would never elapse, so the host could
    /// never be re-probed. Skipping the re-arm lets the current backoff window
    /// count down to a real reconnect attempt.
    pub fn invalidate(&mut self) {
        if self.session.take().is_some() {
            self.arm_backoff();
        }
    }

    /// Note a fully successful remote op cycle: the host is genuinely healthy,
    /// so collapse the backoff back to the minimum.
    pub fn mark_ok(&mut self) {
        self.backoff = BACKOFF_MIN;
    }

    fn arm_backoff(&mut self) {
        self.next_attempt = Instant::now() + self.backoff;
        self.backoff = (self.backoff * 2).min(BACKOFF_MAX);
    }

    /// Consume the "a fresh session was just established" flag.
    pub fn take_just_connected(&mut self) -> bool {
        std::mem::take(&mut self.just_connected)
    }
}

/// Wrap a single SSH op in the per-op timeout. `Err(())` covers both an elapsed
/// timeout and a transport-level error from `openssh`; the caller classifies it
/// as `RemoteOutcome::Transport`.
pub async fn op_timeout<T>(
    fut: impl std::future::Future<Output = anyhow::Result<T>>,
) -> Result<T, ()> {
    match tokio::time::timeout(SSH_OP_TIMEOUT, fut).await {
        Ok(Ok(v)) => Ok(v),
        _ => Err(()),
    }
}
