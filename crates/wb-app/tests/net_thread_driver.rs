use std::{sync::mpsc, thread};

use tokio::runtime::{Builder, Handle, RuntimeFlavor};

use super::{Libp2pLink, NetThread};

// These named parameters are shared with the integration suite; most are used only there.
#[allow(dead_code)]
#[path = "support/config.rs"]
mod config;
use config::{
    NET_BOARD, NET_CLOCK_EXPECTED, NET_CLOCK_LAST, NET_CLOCK_SAMPLES, NET_LISTEN, NET_TICK_WAIT,
};

#[test]
fn current_thread_driver_owns_link_during_runtime_construction()
-> Result<(), Box<dyn std::error::Error>> {
    let (built_tx, built_rx) = mpsc::channel();
    let (used_tx, used_rx) = mpsc::channel();
    let driver = NetThread::start_with_driver(
        NET_BOARD,
        NET_LISTEN,
        move || {
            let _ = used_tx.send((thread::current().id(), Handle::current().runtime_flavor()));
            NET_CLOCK_LAST
        },
        move || {
            let runtime = Builder::new_current_thread().enable_all().build()?;
            let _ = built_tx.send(thread::current().id());
            Ok(runtime)
        },
        Libp2pLink::tick,
    )?;
    assert_eq!(built_rx.recv_timeout(NET_TICK_WAIT)?, driver.thread_id());
    assert_eq!(
        used_rx.recv_timeout(NET_TICK_WAIT)?,
        (driver.thread_id(), RuntimeFlavor::CurrentThread)
    );
    driver.stop()?;
    Ok(())
}

#[test]
fn driver_ticks_use_injected_time_at_link_maintenance() -> Result<(), Box<dyn std::error::Error>> {
    let (tick_tx, tick_rx) = mpsc::channel();
    let mut samples = NET_CLOCK_SAMPLES.into_iter();
    let driver = NetThread::start_with_driver(
        NET_BOARD,
        NET_LISTEN,
        move || samples.next().unwrap_or(NET_CLOCK_LAST),
        || Builder::new_current_thread().enable_all().build(),
        move |link, now| {
            link.tick(now);
            let _ = tick_tx.send((now, thread::current().id(), link.listen_addr()));
        },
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
