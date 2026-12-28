//! Manifest parsing used by the direct-dependency layering checks.

use std::collections::BTreeSet;

// A malformed manifest fixture must fail the test immediately.
#[allow(clippy::expect_used)]
pub fn direct_packages(manifest: &str) -> BTreeSet<String> {
    let manifest: toml::Value = toml::from_str(manifest).expect("valid Cargo manifest TOML");
    let mut packages = BTreeSet::new();
    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(dependencies) = manifest.get(section).and_then(toml::Value::as_table) {
            add_packages(dependencies, &mut packages);
        }
    }
    if let Some(targets) = manifest.get("target").and_then(toml::Value::as_table) {
        for target in targets.values().filter_map(toml::Value::as_table) {
            for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
                if let Some(dependencies) = target.get(section).and_then(toml::Value::as_table) {
                    add_packages(dependencies, &mut packages);
                }
            }
        }
    }
    packages
}

fn add_packages(
    dependencies: &toml::map::Map<String, toml::Value>,
    packages: &mut BTreeSet<String>,
) {
    for (name, specification) in dependencies {
        packages.insert(name.to_owned());
        if let Some(package) = specification.get("package").and_then(toml::Value::as_str) {
            packages.insert(package.to_owned());
        }
    }
}

pub fn own_packages(packages: &BTreeSet<String>) -> BTreeSet<String> {
    packages
        .iter()
        .filter(|package| package.starts_with("wb-"))
        .cloned()
        .collect()
}

pub fn assert_no_gui(packages: &BTreeSet<String>) {
    for gui in ["egui", "eframe", "ecolor"] {
        assert!(!packages.contains(gui), "direct dependency on {gui}");
    }
}
