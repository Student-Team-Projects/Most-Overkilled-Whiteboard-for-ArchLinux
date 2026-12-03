//! One authenticated stream: concurrent framed reads and best-effort queued writes.
use std::io;

use futures::{
    AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt,
    future::{AbortHandle, Abortable, BoxFuture, FutureExt},
};
use libp2p::{
    PeerId, Stream, StreamProtocol,
    core::upgrade::{InboundConnectionUpgrade, OutboundConnectionUpgrade},
    noise,
};
use thiserror::Error;
use tokio::sync::mpsc;

use crate::config::{LINK_HANDSHAKE_TIMEOUT, LINK_PROTOCOL, LINK_QUEUE, MAX_DATAGRAM};

pub(super) struct Session {
    pub generation: u64,
    pub outbound: bool,
    pub outgoing: mpsc::Sender<Vec<u8>>,
    pub abort: AbortHandle,
    pub ready: bool,
    pub announced: bool,
}

pub(super) type Job = BoxFuture<'static, (PeerId, u64, bool)>;

impl Session {
    pub fn new(
        peer: PeerId,
        generation: u64,
        inbound: Option<Stream>,
        noise: noise::Config,
        control: libp2p_stream::Control,
        incoming: mpsc::Sender<Notice>,
    ) -> (Self, Job) {
        let outbound = inbound.is_none();
        let (outgoing, receiver) = mpsc::channel(LINK_QUEUE);
        let (abort, registration) = AbortHandle::new_pair();
        let job = async move {
            let work = async move {
                if let Ok(Ok(stream)) = tokio::time::timeout(
                    LINK_HANDSHAKE_TIMEOUT,
                    authenticate(peer, inbound, noise, control),
                )
                .await
                {
                    let _ = run(stream, peer, generation, receiver, incoming).await;
                }
            };
            let finished = Abortable::new(work, registration).await.is_ok();
            (peer, generation, finished)
        }
        .boxed();
        (
            Self {
                generation,
                outbound,
                outgoing,
                abort,
                ready: false,
                announced: false,
            },
            job,
        )
    }
}

#[derive(Debug, Error)]
enum HandshakeError {
    #[error("open stream: {0}")]
    Open(#[from] libp2p_stream::OpenStreamError),
    #[error("Noise handshake: {0}")]
    Noise(#[from] noise::Error),
    #[error("Noise identity differs from QUIC peer")]
    Identity,
}

async fn authenticate(
    peer: PeerId,
    inbound: Option<Stream>,
    noise: noise::Config,
    mut control: libp2p_stream::Control,
) -> Result<noise::Output<Stream>, HandshakeError> {
    let (authenticated, stream) = if let Some(stream) = inbound {
        noise.upgrade_inbound(stream, "/noise").await?
    } else {
        let stream = control
            .open_stream(peer, StreamProtocol::new(LINK_PROTOCOL))
            .await?;
        noise.upgrade_outbound(stream, "/noise").await?
    };
    if authenticated != peer {
        return Err(HandshakeError::Identity);
    }
    Ok(stream)
}

pub(super) enum Event {
    Ready,
    Frame(Vec<u8>),
}

pub(super) struct Notice {
    pub peer: PeerId,
    pub generation: u64,
    pub event: Event,
}

async fn run(
    stream: noise::Output<Stream>,
    peer: PeerId,
    generation: u64,
    mut outgoing: mpsc::Receiver<Vec<u8>>,
    incoming: mpsc::Sender<Notice>,
) -> io::Result<()> {
    let (mut reader, mut writer) = stream.split();
    incoming
        .send(Notice {
            peer,
            generation,
            event: Event::Ready,
        })
        .await
        .map_err(|_| io::ErrorKind::BrokenPipe)?;
    // Each loop remains pinned while the other direction progresses: a partial prefix or
    // payload must never be cancelled just because the peer also has something to send.
    let reading = async {
        loop {
            let frame = read_frame(&mut reader).await?;
            incoming
                .send(Notice {
                    peer,
                    generation,
                    event: Event::Frame(frame),
                })
                .await
                .map_err(|_| io::ErrorKind::BrokenPipe)?;
        }
    };
    let writing = async {
        while let Some(frame) = outgoing.recv().await {
            write_frame(&mut writer, &frame).await?;
        }
        Ok(())
    };
    tokio::select! {
        result = reading => result,
        result = writing => result,
    }
    // Dropping the read half stops the QUIC receive stream (STOP_SENDING). Do not drain an
    // oversized frame or close gracefully: subsequent bytes cannot be resynchronized.
}

async fn read_frame(reader: &mut (impl AsyncRead + Unpin)) -> io::Result<Vec<u8>> {
    let mut prefix = [0; size_of::<u16>()];
    reader.read_exact(&mut prefix).await?;
    let len = usize::from(u16::from_be_bytes(prefix));
    if len > MAX_DATAGRAM {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "oversized whiteboard frame",
        ));
    }
    let mut frame = vec![0; len];
    reader.read_exact(&mut frame).await?;
    Ok(frame)
}

async fn write_frame(writer: &mut (impl AsyncWrite + Unpin), frame: &[u8]) -> io::Result<()> {
    let len = u16::try_from(frame.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
    writer.write_all(&len.to_be_bytes()).await?;
    writer.write_all(frame).await?;
    writer.flush().await
}
