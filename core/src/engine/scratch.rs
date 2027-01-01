//! One place that says where tests write.
//!
//! The root is the work root (`A:\tmp` on Windows unless `BANAPE_WORK_DIR` says otherwise,
//! `TMPDIR`/`/tmp` elsewhere): the developer machine keeps every scratch file off the system
//! drive, and another platform uses its own standard temporary root. `BANAPE_TEST_TMP` overrides
//! both so the suite can run on a machine without that drive.
#![cfg(test)]

use std::path::PathBuf;

/// Root of one test module's scratch folder, tagged and per process so two runs never share it.
/// The folder is created here: a test that writes a fixture should not have to remember to.
pub(crate) fn root(tag: &str) -> PathBuf {
    let base = std::env::var_os("BANAPE_TEST_TMP")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(crate::paths::work_dir);
    let dir = base.join(format!("banape-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| {
        panic!(
            "cannot create the scratch folder {}: {e} - point BANAPE_TEST_TMP at a writable \
             folder when the work drive is absent (a unit test cannot SKIP, so it fails here \
             with the remedy instead of passing)",
            dir.display()
        )
    });
    dir
}
