// Real-media probe for the patch file extractor. Ignored by default: it needs
// `wimlib-imagex.exe` (via `BANAPE_BIN_DIR`) and an extracted Windows media with
// `sources\install.wim` (via `BANAPE_TEST_SOURCE`). No elevation is required: extracting
// files from a WIM is a plain directory write.
//
//   $env:BANAPE_TEST_SOURCE = 'A:\tmp\iso-24h2'
//   $env:BANAPE_BIN_DIR     = 'D:\tmp\WimBuilder2-...\bin\x64'
//   cargo test --offline --test real_media_extract -- --ignored --nocapture
//
// Without either variable it reports SKIP and does nothing.
use banape_core::engine::file_extractor::FileExtractor;
use std::path::{Path, PathBuf};

fn scratch(tag: &str) -> PathBuf {
    // The library's own transient work root (`BANAPE_WORK_DIR`, else the platform default), so a
    // test scratch folder never lands on the system drive. Deliberately no `temp_dir()` fallback:
    // the arrangement under audit is "work files on the work root, state in the user data folder",
    // and a test that quietly moved its scratch elsewhere would hide a broken work root.
    let base = banape_core::paths::work_dir();
    let dir = base.join(format!("banape-extract-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| {
        panic!(
            "cannot create the scratch folder {}: {e}; point BANAPE_WORK_DIR at a folder this \
             user can write into",
            dir.display()
        )
    });
    dir
}

#[test]
#[ignore = "needs wimlib-imagex and a real install.wim; see the header comment"]
fn files_the_image_lacks_are_reported_but_do_not_fail_the_extract() {
    let Some(source) = std::env::var("BANAPE_TEST_SOURCE")
        .ok()
        .filter(|s| !s.trim().is_empty())
    else {
        eprintln!("SKIP: BANAPE_TEST_SOURCE is not set, no media to read");
        return;
    };
    if std::env::var("BANAPE_BIN_DIR")
        .ok()
        .is_none_or(|d| d.trim().is_empty())
    {
        eprintln!("SKIP: BANAPE_BIN_DIR is not set, wimlib-imagex cannot be located");
        return;
    }
    let install = Path::new(&source).join("sources").join("install.wim");
    assert!(install.is_file(), "{} is missing", install.display());
    let install = install.to_string_lossy().to_string();
    let extractor = FileExtractor::new();
    let dest = scratch("media");

    // Paint left the Windows image in 24H2: neither file is in a retail install.wim. This is
    // the call that used to abort the whole build with `wimlib-imagex` exit 49.
    let paint = [
        r"\Windows\System32\mspaint.exe",
        r"\Windows\System32\zh-CN\mspaint.exe.mui",
    ];
    let outcome = extractor
        .extract_from_wim(&install, 1, &paint, &dest.to_string_lossy())
        .expect("a pattern the image lacks must not fail the extract");
    eprintln!("mspaint -> missing {:?}", outcome.missing);
    assert_eq!(outcome.missing.len(), 2, "{:?}", outcome.missing);
    assert!(outcome.nothing_found(&paint));

    // Notepad is in the image but its zh-CN MUI is not on en-US media: partial, not nothing.
    let notepad = [
        r"\Windows\System32\notepad.exe",
        r"\Windows\System32\zh-CN\notepad.exe.mui",
    ];
    let outcome = extractor
        .extract_from_wim(&install, 1, &notepad, &dest.to_string_lossy())
        .expect("a partially present set must extract what exists");
    eprintln!("notepad -> missing {:?}", outcome.missing);
    assert!(!outcome.nothing_found(&notepad), "{:?}", outcome.missing);
    // wimlib drops a match into --dest-dir under its own name only, dropping the directory
    // path; re-creating the parent folder under the mount is the caller's job
    // (`PatchContext::add_files_from_source`, covered by its unit tests).
    assert!(
        dest.join("notepad.exe").is_file(),
        "notepad.exe should have been extracted into the destination directory"
    );

    let _ = std::fs::remove_dir_all(&dest);

    // Step 4 reads the source hives from `<install>\Windows\System32\config`; the flattened
    // extract used to put them at `<install>\SOFTWARE` and every Src_* key was skipped.
    let regs = scratch("regs");
    let outcome = extractor
        .extract_registry_files(&install, 1, &regs.to_string_lossy())
        .expect("the registry hives should extract");
    eprintln!("registry hives -> missing {:?}", outcome.missing);
    for hive in ["SOFTWARE", "SYSTEM", "DEFAULT", "DRIVERS"] {
        let path = regs
            .join("Windows")
            .join("System32")
            .join("config")
            .join(hive);
        assert!(path.is_file(), "{} should exist", path.display());
    }
    let _ = std::fs::remove_dir_all(&regs);
}
