use std::{net::UdpSocket, thread};

use tokio::runtime::{Handle, RuntimeFlavor};
use wb_backend::session::net_thread::{ElapsedTime, NetThread, NetThreadError};

use crate::support::{config::*, net_thread::panic_after_startup};

#[test]
fn current_thread_driver_owns_link() -> Result<(), Box<dyn std::error::Error>> {
    let reservation = UdpSocket::bind(NET_LISTEN)?;
    let listen = reservation.local_addr()?;
    drop(reservation);
    let (sample_tx, sample_rx) = std::sync::mpsc::channel();
    let driver = NetThread::start_with_time_source(NET_BOARD, listen, move || {
        let _ = sample_tx.send((thread::current().id(), Handle::current().runtime_flavor()));
        NET_CLOCK_FIRST
    })?;
    let (owner, flavor) = sample_rx.recv_timeout(NET_TICK_WAIT)?;
    assert_ne!(driver.thread_id(), thread::current().id());
    assert_eq!(owner, driver.thread_id());
    assert_eq!(flavor, RuntimeFlavor::CurrentThread);
    assert!(
        UdpSocket::bind(listen).is_err(),
        "link must retain its listener"
    );
    driver.stop()?;
    let _released = UdpSocket::bind(listen)?;
    Ok(())
}

#[test]
fn elapsed_time_clamps_backward_and_extreme_samples() {
    let mut samples = NET_CLOCK_SAMPLES.into_iter();
    let mut clock = ElapsedTime::with_source(move || samples.next().unwrap_or(u64::MAX));
    for expected in NET_CLOCK_EXPECTED {
        assert_eq!(clock.now(), expected);
    }
}

#[test]
fn driver_ticks_use_injected_time() -> Result<(), Box<dyn std::error::Error>> {
    let (sample_tx, sample_rx) = std::sync::mpsc::channel();
    let mut samples = NET_CLOCK_SAMPLES.into_iter();
    let driver = NetThread::start_with_time_source(NET_BOARD, NET_LISTEN, move || {
        let sample = samples.next().unwrap_or(u64::MAX);
        let _ = sample_tx.send(sample);
        sample
    })?;
    for expected in NET_CLOCK_SAMPLES {
        assert_eq!(sample_rx.recv_timeout(NET_TICK_WAIT)?, expected);
    }
    driver.stop()?;
    Ok(())
}

#[test]
fn explicit_stop_reports_thread_panic() -> Result<(), Box<dyn std::error::Error>> {
    let (source, panicked) = panic_after_startup();
    let driver = NetThread::start_with_time_source(NET_BOARD, NET_LISTEN, source)?;
    panicked.recv_timeout(NET_TICK_WAIT)?;
    assert!(matches!(driver.stop(), Err(NetThreadError::Panicked)));
    Ok(())
}

#[test]
fn drop_reports_thread_panic() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var_os(NET_DROP_CHILD_ENV).is_some() {
        let (source, panicked) = panic_after_startup();
        let driver = NetThread::start_with_time_source(NET_BOARD, NET_LISTEN, source)?;
        panicked.recv_timeout(NET_TICK_WAIT)?;
        drop(driver);
        return Ok(());
    }
    let child = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "net_thread::drop_reports_thread_panic",
            "--nocapture",
        ])
        .env(NET_DROP_CHILD_ENV, "1")
        .output()?;
    assert!(child.status.success(), "Drop must not panic: {child:?}");
    let stderr = String::from_utf8(child.stderr)?;
    assert!(
        stderr.contains(NET_DROP_REPORT),
        "missing join report: {stderr}"
    );
    Ok(())
}

#[test]
fn occupied_listener_reports_link_setup_failure() -> Result<(), Box<dyn std::error::Error>> {
    let reservation = UdpSocket::bind(NET_LISTEN)?;
    assert!(matches!(
        NetThread::start_with_time_source(NET_BOARD, reservation.local_addr()?, || NET_CLOCK_FIRST),
        Err(NetThreadError::Link(_))
    ));
    Ok(())
}
