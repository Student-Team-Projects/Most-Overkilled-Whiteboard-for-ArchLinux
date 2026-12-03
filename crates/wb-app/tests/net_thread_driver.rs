use std::{sync::mpsc, thread};

use super::{Dht, NetThread};

// These named parameters are shared with the integration suite; most are used only there.
#[allow(dead_code)]
#[path = "support/config.rs"]
mod config;
use config::{
    NET_BOARD, NET_CLOCK_EXPECTED, NET_CLOCK_LAST, NET_CLOCK_SAMPLES, NET_LISTEN, NET_TICK_WAIT,
};

#[test]
fn driver_ticks_use_injected_time_at_link_maintenance() -> Result<(), Box<dyn std::error::Error>> {
    let (tick_tx, tick_rx) = mpsc::channel();
    let mut samples = NET_CLOCK_SAMPLES.into_iter();
    let driver = NetThread::spawn(
        NET_BOARD,
        NET_LISTEN,
        move || samples.next().unwrap_or(NET_CLOCK_LAST),
        move |link, now| {
            link.tick(now);
            let _ = tick_tx.send((now, thread::current().id(), link.listen_addr()));
        },
        Dht::default(),
        || {},
    )?;
    for expected in NET_CLOCK_EXPECTED {
        let (delivered, owner, listen) = tick_rx.recv_timeout(NET_TICK_WAIT)?;
        assert_eq!(
            delivered, expected,
            "time at the concrete link maintenance boundary"
        );
        assert_eq!(owner, driver.thread_id());
        assert_ne!(listen.port(), NET_LISTEN.port());
    }
    driver.stop()?;
    Ok(())
}
