//! Dedicated ownership boundary for the concrete network link.

use std::{
    io::{self, Write},
    net::SocketAddr,
    sync::mpsc,
    thread::{self, JoinHandle, ThreadId},
    time::Instant,
};

use thiserror::Error;
use tokio::{
    runtime::{Builder, Runtime},
    sync::oneshot,
};
use wb_core::BoardId;
use wb_core::Time;
use wb_net::Libp2pLink;

use crate::config::NET_TICK_INTERVAL;

/// Errors while starting or stopping the network thread.
#[derive(Debug, Error)]
pub enum NetThreadError {
    /// The operating system could not start the network thread or runtime.
    #[error("network thread setup failed: {0}")]
    Setup(#[from] io::Error),
    /// The concrete link could not be constructed.
    #[error("network link setup failed: {0}")]
    Link(String),
    /// The network thread panicked before it stopped normally.
    #[error("network thread panicked")]
    Panicked,
}

/// Monotonic milliseconds elapsed from an injected source, clamped against backward values.
pub struct ElapsedTime {
    source: Box<dyn FnMut() -> u64 + Send>,
    last: u64,
}

impl ElapsedTime {
    /// Creates a clock backed by a source that reports elapsed milliseconds.
    pub fn with_source<F>(source: F) -> Self
    where
        F: FnMut() -> u64 + Send + 'static,
    {
        Self {
            source: Box::new(source),
            last: 0,
        }
    }

    /// Reads the source and returns a value that never moves backward.
    pub fn now(&mut self) -> Time {
        self.last = self.last.max((self.source)());
        Time(self.last)
    }
}

impl ElapsedTime {
    /// Creates a clock measured from this call using the monotonic OS clock.
    #[must_use]
    pub fn new() -> Self {
        let start = Instant::now();
        Self::with_source(move || u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX))
    }
}

impl Default for ElapsedTime {
    fn default() -> Self {
        Self::new()
    }
}

/// Owns the dedicated thread that constructs and polls the network link.
pub struct NetThread {
    stop: Option<oneshot::Sender<()>>,
    join: Option<JoinHandle<()>>,
    thread_id: ThreadId,
}

impl NetThread {
    /// Starts a network thread and constructs its link on that thread.
    ///
    /// The returned handle owns shutdown and join. Construction errors are returned to the caller.
    /// Dropping the handle also joins; any join failure is reported to stderr without panicking.
    ///
    /// # Errors
    /// Returns a thread, runtime, or link construction error.
    pub fn start(board: BoardId, listen: SocketAddr) -> Result<Self, NetThreadError> {
        let start = Instant::now();
        Self::start_with_time_source(board, listen, move || {
            u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
        })
    }

    /// Starts the link with an injected monotonic elapsed-time source.
    ///
    /// The source is sampled on the network thread before startup completes and on every
    /// maintenance tick. It is useful for deterministic driver tests and alternate app clocks.
    ///
    /// # Errors
    /// Returns a thread, runtime, or link construction error.
    pub fn start_with_time_source<F>(
        board: BoardId,
        listen: SocketAddr,
        source: F,
    ) -> Result<Self, NetThreadError>
    where
        F: FnMut() -> u64 + Send + 'static,
    {
        Self::start_with_driver(
            board,
            listen,
            source,
            || Builder::new_current_thread().enable_all().build(),
            Libp2pLink::tick,
        )
    }

    // Keep construction and maintenance operations injectable without exposing link internals.
    fn start_with_driver<F, R, T>(
        board: BoardId,
        listen: SocketAddr,
        source: F,
        build_runtime: R,
        mut tick: T,
    ) -> Result<Self, NetThreadError>
    where
        F: FnMut() -> u64 + Send + 'static,
        R: FnOnce() -> io::Result<Runtime> + Send + 'static,
        T: FnMut(&mut Libp2pLink<Vec<u8>, Vec<u8>>, Time) + Send + 'static,
    {
        let mut clock = ElapsedTime::with_source(source);
        let (started_tx, started_rx) = mpsc::sync_channel(1);
        let (stop_tx, mut stop_rx) = oneshot::channel();
        let join = thread::Builder::new()
            .name("wb-net".to_owned())
            .spawn(move || {
                let runtime = match build_runtime() {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = started_tx.send(Err(NetThreadError::Setup(error)));
                        return;
                    }
                };
                let link = runtime.block_on(Libp2pLink::<Vec<u8>, Vec<u8>>::new(board, listen));
                let mut link = match link {
                    Ok(link) => link,
                    Err(error) => {
                        let _ = started_tx.send(Err(NetThreadError::Link(error.to_string())));
                        return;
                    }
                };
                runtime.block_on(async move {
                    let mut interval = tokio::time::interval(NET_TICK_INTERVAL);
                    interval.tick().await;
                    let now = clock.now();
                    tick(&mut link, now);
                    if started_tx.send(Ok(now)).is_err() {
                        return;
                    }
                    loop {
                        tokio::select! {
                            _ = &mut stop_rx => break,
                            _ = link.next_event() => {},
                            _ = interval.tick() => tick(&mut link, clock.now()),
                        }
                    }
                });
            })?;
        let thread_id = join.thread().id();
        match started_rx.recv() {
            Ok(Ok(_first_tick)) => Ok(Self {
                stop: Some(stop_tx),
                join: Some(join),
                thread_id,
            }),
            Ok(Err(error)) => {
                let _ = join.join();
                Err(error)
            }
            Err(_) => {
                let _ = join.join();
                Err(NetThreadError::Panicked)
            }
        }
    }

    /// Returns the OS thread that owns the runtime and link.
    #[must_use]
    pub const fn thread_id(&self) -> ThreadId {
        self.thread_id
    }

    /// Requests shutdown and joins the network thread.
    ///
    /// # Errors
    /// Returns an error if the network thread panicked before stopping normally.
    pub fn stop(mut self) -> Result<(), NetThreadError> {
        self.request_stop();
        self.join_thread()
    }

    fn request_stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }

    fn join_thread(&mut self) -> Result<(), NetThreadError> {
        if let Some(join) = self.join.take() {
            join.join().map_err(|_| NetThreadError::Panicked)?;
        }
        Ok(())
    }
}

impl Drop for NetThread {
    fn drop(&mut self) {
        self.request_stop();
        if let Err(error) = self.join_thread() {
            // Drop must not panic, including when stderr is unavailable.
            let _ = writeln!(
                io::stderr().lock(),
                "failed to stop network thread: {error}"
            );
        }
    }
}

// R2 exception: construction placement and tick dispatch need the private operation seam.
#[cfg(test)]
#[path = "../tests/net_thread_driver.rs"]
mod tests;
