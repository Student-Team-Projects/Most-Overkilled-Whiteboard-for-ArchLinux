//! The DHT bootstrap list: built in and extended by a user file.

use std::fs;

use wb_backend::session::NetConfig;

use crate::support::config::USER_BOOTSTRAP;

#[test]
fn the_built_in_list_is_quic_addresses_with_peer_ids() {
    let built_in = NetConfig::built_in().bootstrap;
    assert!(!built_in.is_empty());
    for address in &built_in {
        assert!(address.contains("/quic-v1/p2p/"), "{address}");
    }
}

#[test]
fn a_user_file_adds_its_nodes_in_front_of_the_built_in_ones() {
    let path = std::env::temp_dir().join(format!("wb-test-config-{}.toml", std::process::id()));
    fs::write(&path, format!("bootstrap = [\"{USER_BOOTSTRAP}\"]\n")).unwrap();
    let loaded = NetConfig::load_from(Some(&path)).bootstrap;
    fs::remove_file(&path).unwrap();
    assert_eq!(loaded[0], USER_BOOTSTRAP);
    assert_eq!(loaded[1..], NetConfig::built_in().bootstrap[..]);
}

#[test]
fn a_missing_or_broken_user_file_leaves_the_built_in_list() {
    assert!(!NetConfig::built_in().bootstrap.is_empty());
    let missing = std::env::temp_dir().join("wb-test-config-that-does-not-exist.toml");
    assert_eq!(
        NetConfig::load_from(Some(&missing)).bootstrap,
        NetConfig::built_in().bootstrap
    );
    let broken = std::env::temp_dir().join(format!("wb-test-broken-{}.toml", std::process::id()));
    fs::write(&broken, "bootstrap = [not toml").unwrap();
    let loaded = NetConfig::load_from(Some(&broken)).bootstrap;
    fs::remove_file(&broken).unwrap();
    assert_eq!(loaded, NetConfig::built_in().bootstrap);
}
