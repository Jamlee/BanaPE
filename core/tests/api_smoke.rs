//! Smoke tests for the direct-call API that the GPUI layer will use.

use banape_core::api;
use banape_core::events::{CoreEvent, EventSink};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn crate_patches_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("patches")
}

#[test]
fn build_steps_are_available() {
    let steps = api::build_steps();
    assert!(!steps.is_empty());
    assert!(steps
        .iter()
        .all(|s| !s.name.is_empty() && !s.desc.is_empty()));
}

#[test]
fn cancel_without_build_reports_error() {
    assert!(!api::build_is_running());
    let err = api::build_cancel().unwrap_err();
    assert_eq!(err, "No build in progress");
}

#[test]
fn patches_load_from_explicit_directory() {
    let dir = crate_patches_dir();
    let patches = api::patches_list_in(&dir).expect("patch list");
    assert!(!patches.is_empty());
    for pair in patches.windows(2) {
        assert!(pair[1].patch.order >= pair[0].patch.order);
    }

    let first = &patches[0].patch;
    let by_id = api::patches_by_id_in(&dir, &first.id).expect("patch by id");
    assert_eq!(by_id.patch.id, first.id);

    let same_category = api::patches_by_category_in(&dir, &first.category).expect("by category");
    assert!(same_category
        .iter()
        .all(|p| p.patch.category == first.category));
}

#[test]
fn config_loads_with_defaults() {
    let config = api::config_load().expect("config");
    let _ = serde_json::to_value(&config).expect("config serializes");
}

/// Premise: the suite's default config is what the interface shows before anyone picks an ISO.
/// Expectation: categories and the running flag are ready, and the ISO path is only ever what
/// `BANAPE_TEST_ISO` supplies - this binary carries no machine path of its own.
/// A failure here means a build-machine path is baked into the crate again, which is what made
/// the suite stop on a drive that does not exist.
#[test]
fn selftest_default_config_is_ready() {
    let cfg = api::test_get_default_config();
    let expected = std::env::var("BANAPE_TEST_ISO").unwrap_or_default();
    assert_eq!(cfg.iso_path, expected);
    assert!(!cfg.categories.is_empty());
    assert!(!api::test_is_running());
}

#[test]
fn event_sink_delivers_events() {
    let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let sink = EventSink::new(move |event| match event {
        CoreEvent::BuildStatus { status, .. } => {
            log.lock().unwrap().push(format!("status:{status}"))
        }
        CoreEvent::BuildLog { text, .. } => log.lock().unwrap().push(format!("log:{text}")),
        _ => log.lock().unwrap().push("other".to_string()),
    });
    sink.send(CoreEvent::BuildStatus {
        status: "starting".to_string(),
        timestamp: "00:00:00".to_string(),
    });
    sink.send(CoreEvent::BuildLog {
        text: "hello".to_string(),
        level: "info".to_string(),
        timestamp: "00:00:00".to_string(),
    });
    EventSink::noop().send(CoreEvent::BuildComplete { success: true });
    assert_eq!(*seen.lock().unwrap(), vec!["status:starting", "log:hello"]);
}

/// Step 1 reads the image table without any external tool and without elevation.
#[test]
fn wim_info_is_read_without_external_tools() {
    let path = std::env::var("BANAPE_TEST_BOOT_WIM").ok().or_else(|| {
        std::env::var("BANAPE_TEST_SOURCE")
            .ok()
            .map(|source| PathBuf::from(source).join("sources").join("boot.wim"))
            .map(|path| path.to_string_lossy().to_string())
    });
    let Some(path) = path else {
        // SKIP: no media on this host. Not a pass.
        eprintln!("SKIP: no BANAPE_TEST_BOOT_WIM / BANAPE_TEST_SOURCE configured");
        return;
    };

    let state = api::AppState::default();
    let info = api::wim_get_info(&state, &path).expect("the image table must be readable");
    eprintln!(
        "{path} -> {} image(s), first {:?}",
        info.image_count.unwrap_or(0),
        info.name
    );
    assert!(info.image_count.unwrap_or(0) >= 1);
    assert!(!info.images.is_empty());
}
