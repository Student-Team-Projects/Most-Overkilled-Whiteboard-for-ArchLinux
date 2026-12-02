//! This machine's IPv4 address on the local network, for others to dial.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};

use crate::config::ROUTE_PROBE;

/// This machine's IPv4 address on the local network, never loopback: the address of the interface
/// the default route uses, or else the first other one that is up. `None` with no network at all.
///
/// Finding the default route's interface connects a UDP socket, which only picks the interface;
/// nothing is sent.
#[must_use]
pub fn local_ip() -> Option<IpAddr> {
    let interfaces: Vec<IpAddr> = if_addrs::get_if_addrs()
        .map(|interfaces| {
            interfaces
                .iter()
                .filter(|interface| interface.is_oper_up())
                .map(if_addrs::Interface::ip)
                .collect()
        })
        .unwrap_or_default();
    pick_local_ip(routed_ip(), &interfaces)
}

/// The first usable address of `routed`, then `interfaces` in order. Usable means IPv4 and not
/// unspecified, loopback, link-local, broadcast or multicast: an address a LAN peer can dial.
#[must_use]
pub fn pick_local_ip(routed: Option<IpAddr>, interfaces: &[IpAddr]) -> Option<IpAddr> {
    routed
        .into_iter()
        .chain(interfaces.iter().copied())
        .find(|ip| match ip {
            IpAddr::V4(ip) => is_dialable_on_lan(*ip),
            IpAddr::V6(_) => false,
        })
}

fn is_dialable_on_lan(ip: Ipv4Addr) -> bool {
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast())
}

fn routed_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(ROUTE_PROBE).ok()?;
    Some(socket.local_addr().ok()?.ip())
}
