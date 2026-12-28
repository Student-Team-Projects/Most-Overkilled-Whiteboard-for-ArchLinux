//! A headless whiteboard for `scripts/devnet-hole-punch-test.sh`: joins a session by code alone,
//! draws two strokes and erases one of the other peer's. Prints `SYNCED` once the board shows
//! exactly the one stroke each peer kept.
use std::{
    collections::HashSet,
    env,
    error::Error,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    thread,
    time::{Duration, Instant},
};

use wb_backend::{
    Backend,
    session::{StartChoice, net_thread::Dht},
};
use wb_core::{Board, Rgba, WorldPos};

const LISTEN: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0);
const FRAME: Duration = Duration::from_millis(50);
const INK: Rgba = Rgba([0, 0, 0, 255]);
const WIDTH: u32 = 32;
const REACH: u32 = 16;
/// Far enough apart that erasing one stroke misses the others.
const GAP: i64 = 10_000;
const KEPT: i64 = 0;
const DOOMED: i64 = 1;

/// Where peer 0 or 1 draws its kept or doomed stroke.
fn spot(peer: i64, stroke: i64) -> WorldPos {
    WorldPos::new(peer * GAP, stroke * GAP)
}

/// Whether exactly one stroke of each peer is left.
fn synced(board: &impl Board) -> bool {
    let authors: Vec<_> = board.visible().map(|stroke| stroke.id.peer).collect();
    authors.len() == 2 && authors.iter().collect::<HashSet<_>>().len() == 2
}

fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt()
        .with_env_filter("wb_net=info,wb_backend=info")
        .with_ansi(false)
        .init();
    let args: Vec<_> = env::args().skip(1).collect();
    let [me, code, bootstrap, advertise, seconds] = args.as_slice() else {
        return Err("usage: draw_probe 0|1 CODE BOOTSTRAP ADVERTISE_IP SECONDS".into());
    };
    let me: i64 = me.parse()?;
    let dht = Dht {
        bootstrap: vec![bootstrap.clone()],
        advertise: Some(advertise.parse()?),
    };
    let mut backend = Backend::open_with(StartChoice::join(code, "")?, LISTEN, dht, || {});
    for stroke in [KEPT, DOOMED] {
        backend.add_stroke(&[spot(me, stroke)], INK, WIDTH);
    }

    let deadline = Instant::now() + Duration::from_secs(seconds.parse()?);
    let mut reported = false;
    while Instant::now() < deadline {
        backend.poll();
        backend.erase_touched(spot(1 - me, DOOMED), REACH);
        backend.publish();
        if !reported && synced(backend.board()) {
            reported = true;
            println!("SYNCED {:?}", backend.board().state_hash());
        }
        thread::sleep(FRAME);
    }
    Ok(())
}
