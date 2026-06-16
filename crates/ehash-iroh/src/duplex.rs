//! IrohDuplex: wraps Iroh QUIC bidirectional stream halves for use with
//! code that expects AsyncRead + AsyncWrite (e.g., the SV2 Noise handler).

use iroh::endpoint::{RecvStream, SendStream};
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// Wraps Iroh's RecvStream to implement [`tokio::io::AsyncRead`].
pub struct IrohReader {
    inner: RecvStream,
}

/// Wraps Iroh's SendStream to implement [`tokio::io::AsyncWrite`].
pub struct IrohWriter {
    inner: SendStream,
}

/// A bidirectional Iroh QUIC stream that can be split into reader + writer halves.
pub struct IrohDuplex {
    send: SendStream,
    recv: RecvStream,
}

impl IrohDuplex {
    /// Create from a bidirectional stream pair (from `conn.accept_bi()` or `conn.open_bi()`).
    pub fn new(send: SendStream, recv: RecvStream) -> Self {
        Self { send, recv }
    }

    /// Split into independent reader and writer halves.
    /// Analogous to `TcpStream::into_split()`.
    pub fn into_split(self) -> (IrohReader, IrohWriter) {
        (
            IrohReader { inner: self.recv },
            IrohWriter { inner: self.send },
        )
    }
}

impl AsyncRead for IrohReader {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        <RecvStream as AsyncRead>::poll_read(Pin::new(&mut self.inner), cx, buf)
    }
}

impl AsyncWrite for IrohWriter {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        <SendStream as AsyncWrite>::poll_write(Pin::new(&mut self.inner), cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        <SendStream as AsyncWrite>::poll_flush(Pin::new(&mut self.inner), cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        <SendStream as AsyncWrite>::poll_shutdown(Pin::new(&mut self.inner), cx)
    }
}
