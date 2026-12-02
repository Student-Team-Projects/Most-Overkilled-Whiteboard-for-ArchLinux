//! Choosing the address a LAN peer dials.

use wb_net::lan::pick_local_ip;

use crate::support::config::{DOCKER, IPV6, LINK_LOCAL, LOOPBACK, WIFI};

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
