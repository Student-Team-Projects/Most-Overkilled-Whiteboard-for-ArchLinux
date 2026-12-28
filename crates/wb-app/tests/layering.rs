//! Direct manifest dependencies must follow the five-crate layering rules.

use std::collections::BTreeSet;

use crate::support::{
    config::{BACKEND_MANIFEST, CORE_MANIFEST, FRONTEND_MANIFEST, LAUNCHER_MANIFEST, NET_MANIFEST},
    layering::{assert_no_gui, direct_packages, own_packages},
};

#[test]
fn core_depends_on_no_crate_of_ours_and_no_gui() {
    let packages = direct_packages(CORE_MANIFEST);
    assert!(own_packages(&packages).is_empty());
    assert_no_gui(&packages);
    let manifest: toml::Value = toml::from_str(CORE_MANIFEST).expect("valid Cargo manifest TOML");
    assert!(manifest.get("features").is_none());
}

#[test]
fn net_depends_only_on_core_of_ours_and_no_gui() {
    let packages = direct_packages(NET_MANIFEST);
    assert_eq!(
        own_packages(&packages),
        BTreeSet::from(["wb-core".to_owned()])
    );
    assert_no_gui(&packages);
}

#[test]
fn backend_depends_on_core_and_net_and_no_gui() {
    let packages = direct_packages(BACKEND_MANIFEST);
    assert_eq!(
        own_packages(&packages),
        BTreeSet::from(["wb-core".to_owned(), "wb-net".to_owned()])
    );
    assert_no_gui(&packages);
}

#[test]
fn frontend_does_not_depend_on_net() {
    let packages = direct_packages(FRONTEND_MANIFEST);
    assert_eq!(
        own_packages(&packages),
        BTreeSet::from(["wb-backend".to_owned(), "wb-core".to_owned()])
    );
}

#[test]
fn launcher_depends_only_on_frontend() {
    let packages = direct_packages(LAUNCHER_MANIFEST);
    assert_eq!(
        own_packages(&packages),
        BTreeSet::from(["wb-frontend".to_owned()])
    );
    assert_no_gui(&packages);
}
