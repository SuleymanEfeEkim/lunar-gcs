//! Platform-neutral external serial port hook (used on Android via USB OTG).
//!
//! Desktop targets leave the provider unset and use `tokio_serial` directly.

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};
use std::thread::JoinHandle;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::mpsc;

const READ_TIMEOUT: Duration = Duration::from_millis(100);
const READ_BUF_SIZE: usize = 4096;
const READ_CHANNEL_DEPTH: usize = 64;

/// Metadata for a serial port exposed by an [`ExternalSerialProvider`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalPortInfo {
    pub name: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
}

/// Blocking byte-stream interface implemented by an external serial driver.
pub trait ExternalSerialPort: Send + Sync {
    /// Blocking read, waits at most `timeout`. `Ok(0)` means nothing arrived (NOT end of file).
    fn read(&self, buf: &mut [u8], timeout: Duration) -> io::Result<usize>;
    /// Writes the entire buffer to the port.
    fn write_all(&self, data: &[u8]) -> io::Result<()>;
    /// Closes the underlying port. May be called to unblock a pending read or write.
    fn close(&self);
}

/// Discovery and opening hook for external serial transports.
pub trait ExternalSerialProvider: Send + Sync {
    fn list_ports(&self) -> Vec<ExternalPortInfo>;
    fn open(&self, port: &str, baud: u32) -> Result<Arc<dyn ExternalSerialPort>, String>;
}

static PROVIDER: OnceLock<Arc<dyn ExternalSerialProvider>> = OnceLock::new();

/// Registers the process-wide external serial provider.
///
/// Returns `true` on the first call and `false` if a provider was already set.
pub fn set_external_serial_provider(p: Arc<dyn ExternalSerialProvider>) -> bool {
    PROVIDER.set(p).is_ok()
}

/// Returns the registered external serial provider, if any.
pub fn external_serial_provider() -> Option<Arc<dyn ExternalSerialProvider>> {
    PROVIDER.get().cloned()
}

fn close_port_once(port: &Arc<dyn ExternalSerialPort>, closed: &AtomicBool) {
    if !closed.swap(true, Ordering::SeqCst) {
        port.close();
    }
}

/// Async stream adapter over a blocking [`ExternalSerialPort`].
///
/// Runs one reader thread (`port.read` with a 100 ms timeout) and one writer thread
/// (`port.write_all`). Dropping the stream stops both threads and calls `close()` once.
pub struct ExternalSerialStream {
    port: Arc<dyn ExternalSerialPort>,
    stop: Arc<AtomicBool>,
    closed: Arc<AtomicBool>,
    read_rx: mpsc::Receiver<io::Result<Vec<u8>>>,
    write_tx: Option<mpsc::UnboundedSender<Vec<u8>>>,
    pending: Vec<u8>,
    pending_pos: usize,
    reader_thread: Option<JoinHandle<()>>,
    writer_thread: Option<JoinHandle<()>>,
}

impl ExternalSerialStream {
    /// Wraps an open [`ExternalSerialPort`] and starts its reader and writer pump threads.
    pub fn new(port: Arc<dyn ExternalSerialPort>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let closed = Arc::new(AtomicBool::new(false));
        let (read_tx, read_rx) = mpsc::channel::<io::Result<Vec<u8>>>(READ_CHANNEL_DEPTH);
        let (write_tx, mut write_rx) = mpsc::unbounded_channel::<Vec<u8>>();

        let reader_thread = {
            let port = Arc::clone(&port);
            let stop = Arc::clone(&stop);
            std::thread::Builder::new()
                .name("lunar-ext-serial-rx".to_string())
                .spawn(move || {
                    let mut buf = vec![0u8; READ_BUF_SIZE];
                    while !stop.load(Ordering::Acquire) {
                        match port.read(&mut buf, READ_TIMEOUT) {
                            Ok(0) => continue,
                            Ok(n) => {
                                if read_tx.blocking_send(Ok(buf[..n].to_vec())).is_err() {
                                    break;
                                }
                            }
                            Err(err) => {
                                if !stop.load(Ordering::Acquire) {
                                    let _ = read_tx.blocking_send(Err(err));
                                }
                                break;
                            }
                        }
                    }
                })
                .ok()
        };

        let writer_thread = {
            let port = Arc::clone(&port);
            let stop = Arc::clone(&stop);
            let closed = Arc::clone(&closed);
            std::thread::Builder::new()
                .name("lunar-ext-serial-tx".to_string())
                .spawn(move || {
                    while let Some(data) = write_rx.blocking_recv() {
                        if stop.load(Ordering::Acquire) {
                            break;
                        }
                        if let Err(err) = port.write_all(&data) {
                            tracing::warn!(%err, "external serial write failed");
                            break;
                        }
                    }
                    close_port_once(&port, &closed);
                })
                .ok()
        };

        Self {
            port,
            stop,
            closed,
            read_rx,
            write_tx: Some(write_tx),
            pending: Vec::new(),
            pending_pos: 0,
            reader_thread,
            writer_thread,
        }
    }
}

impl AsyncRead for ExternalSerialStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }

        if self.pending_pos < self.pending.len() {
            let avail = self.pending.len() - self.pending_pos;
            let to_copy = avail.min(buf.remaining());
            buf.put_slice(&self.pending[self.pending_pos..self.pending_pos + to_copy]);
            self.pending_pos += to_copy;
            if self.pending_pos >= self.pending.len() {
                self.pending.clear();
                self.pending_pos = 0;
            }
            return Poll::Ready(Ok(()));
        }

        loop {
            match self.read_rx.poll_recv(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Some(Ok(chunk))) => {
                    if chunk.is_empty() {
                        continue;
                    }
                    let to_copy = chunk.len().min(buf.remaining());
                    buf.put_slice(&chunk[..to_copy]);
                    if to_copy < chunk.len() {
                        self.pending = chunk;
                        self.pending_pos = to_copy;
                    }
                    return Poll::Ready(Ok(()));
                }
                Poll::Ready(Some(Err(err))) => return Poll::Ready(Err(err)),
                Poll::Ready(None) => {
                    // Return an I/O error rather than Ok(0) because ZeroReadRetry treats
                    // zero-byte reads as "wait and retry" instead of EOF.
                    return Poll::Ready(Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "external serial reader closed",
                    )));
                }
            }
        }
    }
}

impl AsyncWrite for ExternalSerialStream {
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let Some(tx) = &self.write_tx else {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "external serial stream closed",
            )));
        };
        if buf.is_empty() {
            return Poll::Ready(Ok(0));
        }
        tx.send(buf.to_vec())
            .map(|()| buf.len())
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "external serial writer closed"))
            .into()
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.write_tx.take();
        Poll::Ready(Ok(()))
    }
}

impl Drop for ExternalSerialStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.write_tx.take();
        self.read_rx.close();
        close_port_once(&self.port, &self.closed);
        if let Some(h) = self.writer_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.reader_thread.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::atomic::AtomicUsize;
    use std::sync::{Condvar, Mutex};
    use std::time::Instant;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct LoopbackPort {
        rx_buf: Mutex<VecDeque<u8>>,
        rx_cv: Condvar,
        close_count: AtomicUsize,
        closed: AtomicBool,
    }

    impl LoopbackPort {
        fn new() -> Self {
            Self {
                rx_buf: Mutex::new(VecDeque::new()),
                rx_cv: Condvar::new(),
                close_count: AtomicUsize::new(0),
                closed: AtomicBool::new(false),
            }
        }
    }

    impl ExternalSerialPort for LoopbackPort {
        fn read(&self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
            let mut guard = self.rx_buf.lock().unwrap();
            if guard.is_empty() && !self.closed.load(Ordering::Acquire) {
                let (g, _) = self.rx_cv.wait_timeout(guard, timeout).unwrap();
                guard = g;
            }
            if guard.is_empty() {
                if self.closed.load(Ordering::Acquire) {
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"));
                }
                return Ok(0);
            }
            let n = guard.len().min(buf.len());
            for slot in &mut buf[..n] {
                *slot = guard.pop_front().unwrap();
            }
            Ok(n)
        }

        fn write_all(&self, data: &[u8]) -> io::Result<()> {
            let mut guard = self.rx_buf.lock().unwrap();
            guard.extend(data);
            self.rx_cv.notify_all();
            Ok(())
        }

        fn close(&self) {
            self.close_count.fetch_add(1, Ordering::SeqCst);
            self.closed.store(true, Ordering::Release);
            self.rx_cv.notify_all();
        }
    }

    #[tokio::test]
    async fn stream_buffers_partial_chunks_and_drops_cleanly() {
        let port = Arc::new(LoopbackPort::new());
        let mut stream = ExternalSerialStream::new(port.clone());

        stream.write_all(b"abcdef").await.unwrap();
        stream.flush().await.unwrap();

        let mut small = [0u8; 2];
        let mut collected = Vec::new();
        while collected.len() < 6 {
            let n = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut small))
                .await
                .unwrap()
                .unwrap();
            assert!(n > 0);
            collected.extend_from_slice(&small[..n]);
        }
        assert_eq!(collected, b"abcdef");

        let start = Instant::now();
        drop(stream);
        assert!(
            start.elapsed() < Duration::from_millis(200),
            "stream drop took {:?}",
            start.elapsed()
        );
        assert_eq!(port.close_count.load(Ordering::SeqCst), 1);
    }
}
