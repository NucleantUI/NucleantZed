//! Reads the version of the pinned Zed out of its checkout, for `nzed_zed_version`.

use std::{env, fs, path::PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let zed_manifest = manifest_dir.join("../Dependencies/zed/crates/zed/Cargo.toml");
    println!("cargo:rerun-if-changed={}", zed_manifest.display());
    let manifest = fs::read_to_string(&zed_manifest).unwrap_or_else(|error| {
        panic!(
            "no Zed checkout at {}: run scripts/fetch_zed.py ({error})",
            zed_manifest.display()
        )
    });
    let version = manifest
        .lines()
        .find_map(|line| line.strip_prefix("version = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .expect("Zed's manifest has a version line");
    println!("cargo:rustc-env=NZED_ZED_VERSION={version}");
}
