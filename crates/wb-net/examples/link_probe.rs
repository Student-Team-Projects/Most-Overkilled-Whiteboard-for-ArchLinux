//! Two-process QUIC/Noise probe. All clocks are real elapsed time; identities are ephemeral.
//! `listen ADDR ACTION` or `dial REMOTE LOCAL ACTION`; raw framing uses `raw-oversize REMOTE LOCAL`.
//! Optional queue/reconnect trigger files let a shell coordinate a physical link outage.
use std::{env, error::Error, net::SocketAddr, path::PathBuf, sync::OnceLock, time::Instant};

use futures::{AsyncReadExt, AsyncWriteExt};
use wb_core::{PeerId, Time};
use wb_net::{
    Body, Libp2pLink, LinkEvent, Packet, Reason,
    config::MAX_DATAGRAM,
    join::{JoinAddress, JoinCommand},
    rendezvous::{ProviderKey, SessionCode},
};

#[path = "support/config.rs"]
mod config;
#[path = "../tests/support/raw_endpoint.rs"]
mod raw_endpoint;
use config::{
    FOLLOWUP_DELAY, HANDSHAKE_WAIT, MALFORMED_GOOD_SIZE, OVERSIZE_GOOD_SIZE, POLL, QUEUED_SIZE,
    RAW_READY_SIZE, RECOVERED_SIZE,
};

type Failure = Box<dyn Error + Send + Sync>;
type Link = Libp2pLink<Vec<u8>, Vec<u8>>;
static STARTED: OnceLock<Instant> = OnceLock::new();
static LOGGER: ProbeLogger = ProbeLogger;

// The pinned quinn-proto endpoint emits initial_dcid once in connect(), before retransmissions.
// Capture that real outbound attempt, rather than printing the expected retry schedule.
struct ProbeLogger;
impl log::Log for ProbeLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.target() == "quinn_proto::endpoint"
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) && record.args().to_string().starts_with("initial_dcid=")
        {
            println!("Attempt ms={} {}", elapsed_ms(), record.args());
        }
    }
    fn flush(&self) {}
}

fn elapsed_ms() -> u64 {
    STARTED.get().map_or(0, |start| {
        start.elapsed().as_millis().try_into().unwrap_or(u64::MAX)
    })
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Failure> {
    STARTED
        .set(Instant::now())
        .map_err(|_| "probe clock already set")?;
    log::set_logger(&LOGGER).map_err(|_| "probe logger already set")?;
    log::set_max_level(log::LevelFilter::Trace);
    let mut args = env::args().skip(1);
    let command = args
        .next()
        .ok_or("usage: link_probe listen|dial|raw-oversize ...")?;
    if command == "rendezvous" {
        return rendezvous_probe(args.collect()).await;
    }
    let remote = if command == "manual" {
        let code = args.next().ok_or("manual join code required")?;
        let endpoint = args.next().ok_or("manual join address required")?;
        let join = JoinCommand::parse(&format!("join {code} {endpoint}"))?;
        Some(manual_socket(
            join.address().ok_or("manual join address required")?,
        )?)
    } else if command == "dial" || command == "raw-oversize" {
        Some(
            args.next()
                .ok_or("remote address required")?
                .parse::<SocketAddr>()?,
        )
    } else if command == "listen" {
        None
    } else {
        return Err("unknown command".into());
    };
    let listen = args.next().unwrap_or_else(|| "0.0.0.0:0".into()).parse()?;
    let action = args.next().unwrap_or_else(|| "receive".into());
    if command == "raw-oversize" {
        return raw_oversize(remote.ok_or("remote required")?, listen).await;
    }
    run_link(remote, listen, &action).await
}

fn manual_socket(address: &JoinAddress) -> Result<SocketAddr, Failure> {
    let JoinAddress::Multiaddr(address) = address;
    let parsed = address.as_str().parse::<libp2p::Multiaddr>()?;
    let mut parts = parsed.iter();
    let host = match parts.next() {
        Some(libp2p::multiaddr::Protocol::Ip4(ip)) => std::net::IpAddr::V4(ip),
        Some(libp2p::multiaddr::Protocol::Ip6(ip)) => std::net::IpAddr::V6(ip),
        _ => return Err("manual join requires an IP multiaddr".into()),
    };
    let Some(libp2p::multiaddr::Protocol::Udp(port)) = parts.next() else {
        return Err("manual join requires a UDP multiaddr".into());
    };
    Ok(SocketAddr::new(host, port))
}

async fn rendezvous_probe(args: Vec<String>) -> Result<(), Failure> {
    let [role, rest @ ..] = args.as_slice() else {
        return Err(
            "usage: rendezvous bootstrap | host|join <code> <bootstrap-multiaddr> <advertise-ip>"
                .into(),
        );
    };
    let (code, bootstrap, advertise_ip) = match (role.as_str(), rest) {
        ("bootstrap", [ip]) => (None, Vec::new(), Some(ip.parse::<std::net::IpAddr>()?)),
        ("host" | "join", [code, bootstrap, ip]) => (Some(SessionCode::new(code)?), vec![bootstrap.clone()], Some(ip.parse::<std::net::IpAddr>()?)),
        _ => return Err("usage: rendezvous bootstrap <advertise-ip> | host|join <code> <bootstrap-multiaddr> <advertise-ip>".into()),
    };
    let mut link =
        Link::new_with_bootstrap(config::BOARD, "0.0.0.0:0".parse()?, &bootstrap).await?;
    println!(
        "LISTEN {} PEER {}",
        link.listen_multiaddr(),
        link.local_peer_id().0
    );
    if role == "bootstrap"
        && let Some(ip) = advertise_ip
    {
        let listen = link.listen_multiaddr();
        let (_, udp_and_peer) = listen
            .split_once("/udp/")
            .ok_or("listener multiaddr is missing UDP address")?;
        let ip_protocol = if ip.is_ipv4() { "ip4" } else { "ip6" };
        println!("BOOTSTRAP_ADDR /{ip_protocol}/{ip}/udp/{udp_and_peer}");
    }
    if let (Some(code), Some(ip)) = (&code, advertise_ip) {
        link.confirm_external_address(SocketAddr::new(ip, link.listen_addr().port()))?;
        let key = ProviderKey::derive(code);
        let hex = key
            .as_bytes()
            .iter()
            .fold(String::with_capacity(64), |mut value, byte| {
                use std::fmt::Write as _;
                let _ = write!(value, "{byte:02x}");
                value
            });
        println!("PROVIDER_KEY {hex}");
        link.join_session(code, None)?;
    }
    let stop = tokio::time::sleep(std::time::Duration::from_secs(config::RENDEZVOUS_SECONDS));
    tokio::pin!(stop);
    let started = Instant::now();
    let mut tick = tokio::time::interval(POLL);
    loop {
        tokio::select! {
            event = link.next_event() => match event {
                LinkEvent::PeerUp(peer) => {
                    println!("PeerUp peer={}", peer.0);
                    if role != "bootstrap" { let payload = Packet::<Vec<u8>, Vec<u8>>::new(Body::Discovery(vec![role.as_bytes()[0]; 24])).encode()?; link.send(peer, &payload)?; println!("SENT peer={} len={}", peer.0, payload.len()); }
                }
                LinkEvent::PeerDown(peer) => println!("PeerDown peer={}", peer.0),
                LinkEvent::Received(peer, bytes) => println!("Received peer={} len={}", peer.0, bytes.len()),
            },
            _ = tick.tick() => link.tick(Time(started.elapsed().as_millis().try_into().unwrap_or(u64::MAX))),
            () = &mut stop => break,
        }
    }
    println!("FINISHED");
    Ok(())
}

async fn run_link(
    remote: Option<SocketAddr>,
    listen: SocketAddr,
    action: &str,
) -> Result<(), Failure> {
    let mut link = Link::new(config::BOARD, listen).await?;
    println!(
        "LISTEN {} PEER {}",
        link.listen_addr(),
        link.local_peer_id().0
    );
    if let Some(remote) = remote {
        link.connect(remote)?;
    }
    let seconds = env::var("WB_PROBE_SECONDS")
        .ok()
        .map(|value| value.parse::<u64>())
        .transpose()?
        .unwrap_or(config::DEFAULT_SECONDS);
    let queue_trigger = env::var_os("WB_PROBE_QUEUE_TRIGGER").map(PathBuf::from);
    let reconnect_trigger = env::var_os("WB_PROBE_RECONNECT_TRIGGER").map(PathBuf::from);
    let mut state = Scenario::default();
    let mut counts = [0; 4];
    let mut interval = tokio::time::interval(POLL);
    loop {
        tokio::select! {
            event = link.next_event() => state.event(&mut link, event, remote.is_some(), action)?,
            _ = interval.tick() => {
                let now = elapsed_ms();
                link.tick(Time(now));
                if let Some((peer, due)) = state.followup && now >= due {
                    send(&mut link, peer, "malformed-followup", MALFORMED_GOOD_SIZE)?;
                    state.followup = None;
                }
                if !state.queued && queue_trigger.as_ref().is_some_and(|path| path.exists()) {
                    state.queued = true;
                    let peer = state.peer.ok_or("queue trigger before PeerUp")?;
                    let bytes = valid_packet(QUEUED_SIZE)?;
                    let mut accepted = 0;
                    // Do not poll networking between enqueues: these belong to the old stream.
                    for _ in 0..wb_net::config::LINK_QUEUE {
                        if link.send(peer, &bytes).is_ok() { accepted += 1; }
                    }
                    println!("QUEUED_DOWN ms={now} accepted={accepted} len={QUEUED_SIZE}");
                }
                if !state.redialed && reconnect_trigger.as_ref().is_some_and(|path| path.exists()) {
                    state.redialed = true;
                    link.connect(remote.ok_or("redial trigger requires remote")?)?;
                    println!("MANUAL_REDISCOVERY ms={now} restarted listener has a NEW identity");
                }
                let next = Reason::ALL.map(|reason| link.dropped(reason));
                if next != counts {
                    counts = next;
                    println!("Reject wrong_magic={} unknown_version={} undecodable={} foreign_board={}", counts[0], counts[1], counts[2], counts[3]);
                }
                if let Some(down) = state.down_ms && !state.forget_observed && now - down >= config::OBSERVE_FORGET_AFTER_MS {
                    state.forget_observed = true;
                    println!("ForgetObservation ms={now} down_ms={} expected_expiry_ms={} inferred; verify absence of attempts after expiry", now - down, wb_net::config::PEER_FORGET_MS);
                }
                if now >= seconds.saturating_mul(1000) { break; }
            }
        }
    }
    println!("FINISHED ms={}", elapsed_ms());
    Ok(())
}

#[derive(Default)]
struct Scenario {
    peer: Option<PeerId>,
    ups: usize,
    down_ms: Option<u64>,
    followup: Option<(PeerId, u64)>,
    queued: bool,
    redialed: bool,
    forget_observed: bool,
}

impl Scenario {
    fn event(
        &mut self,
        link: &mut Link,
        event: LinkEvent,
        dialer: bool,
        action: &str,
    ) -> Result<(), Failure> {
        let now = elapsed_ms();
        match event {
            LinkEvent::PeerUp(peer) => {
                self.ups += 1;
                self.peer = Some(peer);
                self.down_ms = None;
                println!("PeerUp ms={now} peer={} count={}", peer.0, self.ups);
                if action == "expect-oversize" {
                    // A raw sender waits for this: identify and announcement must finish first.
                    send(link, peer, "raw-ready", RAW_READY_SIZE)?;
                }
                if dialer {
                    if self.ups > 1 && action == "lifecycle" {
                        send(link, peer, "recovered", RECOVERED_SIZE)?;
                    } else if self.ups == 1 {
                        match action {
                            "send-sizes" => send(link, peer, "max", MAX_DATAGRAM)?,
                            "manual-send" => {
                                send(link, peer, "manual-request", MALFORMED_GOOD_SIZE)?;
                            }
                            "send-malformed" => {
                                link.send(peer, &[0])?;
                                println!("SENT malformed len=1");
                                self.followup =
                                    Some((peer, now + u64::try_from(FOLLOWUP_DELAY.as_millis())?));
                            }
                            "lifecycle" => send(link, peer, "initial", MALFORMED_GOOD_SIZE)?,
                            _ => {}
                        }
                    }
                }
            }
            LinkEvent::PeerDown(peer) => {
                println!("PeerDown ms={now} peer={}", peer.0);
                self.down_ms.get_or_insert(now);
                if action == "expect-oversize" {
                    // Paired with raw sender's prefix-only write and observed EOF/error.
                    println!(
                        "StreamResetObserved ms={now} peer={} (PeerDown after raw oversize prefix)",
                        peer.0
                    );
                }
                if action == "lifecycle" {
                    println!(
                        "DownSend ms={now} result={:?}",
                        link.send(peer, &valid_packet(QUEUED_SIZE)?)
                    );
                }
            }
            LinkEvent::Received(peer, bytes) => {
                println!("Received ms={now} peer={} len={}", peer.0, bytes.len());
                if action == "manual-echo" {
                    send(link, peer, "manual-reply", OVERSIZE_GOOD_SIZE)?;
                }
            }
        }
        Ok(())
    }
}

fn send(link: &mut Link, peer: PeerId, label: &str, size: usize) -> Result<(), Failure> {
    link.send(peer, &valid_packet(size)?)?;
    println!("SENT {label} len={size}");
    Ok(())
}

fn valid_packet(size: usize) -> Result<Vec<u8>, Failure> {
    for payload_len in 0..=size {
        if let Ok(bytes) =
            Packet::<Vec<u8>, Vec<u8>>::new(Body::Discovery(vec![0; payload_len])).encode()
            && bytes.len() == size
        {
            return Ok(bytes);
        }
    }
    Err(format!("cannot encode a valid {size}-byte envelope").into())
}

async fn raw_oversize(remote: SocketAddr, listen: SocketAddr) -> Result<(), Failure> {
    let mut raw = raw_endpoint::RawEndpoint::new(
        libp2p::identity::Keypair::generate_ed25519(),
        listen,
        Some(remote),
    )
    .await?;
    println!("RAW_LISTEN {}", raw.addr);
    let mut stream = tokio::time::timeout(HANDSHAKE_WAIT, raw.incoming.recv())
        .await?
        .ok_or("raw driver stopped")?;
    wait_raw_ready(&mut stream).await?;
    let length = u16::try_from(MAX_DATAGRAM + 1)?;
    stream.write_all(&length.to_be_bytes()).await?;
    stream.flush().await?;
    println!("RAW_OVERSIZE prefix={length} body_bytes=0");
    let result = tokio::time::timeout(HANDSHAKE_WAIT, stream.read(&mut [0])).await?;
    match result {
        Ok(0) | Err(_) => println!("RawStreamClosed result={result:?}"),
        Ok(_) => return Err("oversize stream remained readable".into()),
    }
    drop(stream);
    // Adapter reconnects to this SAME raw identity, opening a new authenticated stream.
    let mut stream = tokio::time::timeout(HANDSHAKE_WAIT, raw.incoming.recv())
        .await?
        .ok_or("raw driver stopped")?;
    wait_raw_ready(&mut stream).await?;
    let bytes = valid_packet(OVERSIZE_GOOD_SIZE)?;
    stream
        .write_all(&u16::try_from(bytes.len())?.to_be_bytes())
        .await?;
    stream.write_all(&bytes).await?;
    stream.flush().await?;
    println!(
        "SENT oversize-followup len={} new_stream=true same_identity=true",
        bytes.len()
    );
    tokio::time::sleep(FOLLOWUP_DELAY).await;
    raw.disconnect().await?;
    raw.shutdown().await
}

// The ack can only be sent after the adapter announces this particular stream.
async fn wait_raw_ready(stream: &mut raw_endpoint::Wire) -> Result<(), Failure> {
    // Wait for an application ack, rather than racing the receiver's identify exchange.
    tokio::time::timeout(HANDSHAKE_WAIT, async {
        let mut prefix = [0; size_of::<u16>()];
        stream.read_exact(&mut prefix).await?;
        if usize::from(u16::from_be_bytes(prefix)) != RAW_READY_SIZE {
            return Err("unexpected raw-ready frame length".into());
        }
        let mut ready = vec![0; RAW_READY_SIZE];
        stream.read_exact(&mut ready).await?;
        Packet::<Vec<u8>, Vec<u8>>::decode(&ready)?;
        Ok::<_, Failure>(())
    })
    .await??;
    println!("RAW_READY receiver_announced=true");
    Ok(())
}
