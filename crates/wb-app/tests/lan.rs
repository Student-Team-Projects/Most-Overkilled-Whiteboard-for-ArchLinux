//! Choosing the address a LAN peer dials.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use wb_app::lan::pick_local_ip;

const WIFI: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 83, 209));
const DOCKER: IpAddr = IpAddr::V4(Ipv4Addr::new(172, 17, 0, 1));
const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const LINK_LOCAL: IpAddr = IpAddr::V4(Ipv4Addr::new(169, 254, 3, 4));
const IPV6: IpAddr = IpAddr::V6(Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 1));

#[test]
fn the_default_route_interface_wins_over_the_others() {
    assert_eq!(pick_local_ip(Some(WIFI), &[DOCKER, WIFI]), Some(WIFI));
}

#[test]
fn without_a_default_route_the_first_usable_interface_is_used() {
    assert_eq!(
        pick_local_ip(None, &[LOOPBACK, LINK_LOCAL, IPV6, WIFI, DOCKER]),
        Some(WIFI)
    );
}

#[test]
fn loopback_is_never_offered() {
    assert_eq!(pick_local_ip(Some(LOOPBACK), &[LOOPBACK]), None);
    assert_eq!(pick_local_ip(Some(LOOPBACK), &[LOOPBACK, WIFI]), Some(WIFI));
}

#[test]
fn ipv6_is_skipped_because_the_link_listens_on_ipv4() {
    assert_eq!(pick_local_ip(Some(IPV6), &[IPV6]), None);
}
