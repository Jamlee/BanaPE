//! Injects an explicit build stamp into the version badge (SPEC 5.2).
//!
//! Only a non-empty `BANAPE_BUILD_STAMP` is forwarded to rustc as
//! `cargo:rustc-env=BANAPE_BUILD_STAMP=<trimmed value>`. When the variable is unset or blank
//! this script prints no stamp, so the default build stays reproducible and the badge reads
//! `v0.1.0`. To show a local build stamp, set the variable explicitly, for example
//! `BANAPE_BUILD_STAMP=MMDD.HHmm`.
//!
//! Rebuilds are bounded: only `build.rs` itself or a change to `BANAPE_BUILD_STAMP` reruns this
//! script, so an unchanged tree does not acquire a new stamp on every `cargo build`.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=BANAPE_BUILD_STAMP");
    if let Ok(value) = std::env::var("BANAPE_BUILD_STAMP") {
        let stamp = value.trim();
        if !stamp.is_empty() {
            println!("cargo:rustc-env=BANAPE_BUILD_STAMP={stamp}");
        }
    }
}
