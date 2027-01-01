// Real-media build probe. Ignored by default: it needs an elevated shell (dism mount and
// `reg load` refuse to run otherwise) plus a Windows install media with `sources\boot.wim`.
//
//   $env:BANAPE_TEST_SOURCE = '<extracted media root>'
//   $env:BANAPE_TEST_OUTPUT = 'A:\tmp\banape-build-root'   # where _Factory_ / _ISO_ go
//   $env:BANAPE_BIN_DIR     = '<dir with wimlib-imagex.exe / libwim-15.dll / oscdimg.exe>'
//   cargo test --test real_media_build -- --ignored --nocapture
//
// `BANAPE_TEST_OUTPUT` lands in `AppConfig.output_dir`, which core requires: there is no
// working-directory or environment fallback inside the library any more. Without
// `BANAPE_TEST_SOURCE` or `BANAPE_TEST_OUTPUT` it reports SKIP and does nothing, so a plain
// `cargo test` stays honest: no media, no claim.
use banape_core::api;
use banape_core::engine::config::AppConfig;
use banape_core::events::CoreEvent;
use banape_core::session::EventQueue;
use std::time::{Duration, Instant};

#[test]
#[ignore = "needs an elevated shell and real Windows media; see AGENTS.md and A:\\tmp\\banape-real-build.ps1"]
fn real_media_build_reaches_a_terminal_event() {
    let source = match std::env::var("BANAPE_TEST_SOURCE") {
        Ok(dir) if !dir.trim().is_empty() => dir,
        _ => {
            eprintln!("SKIP: BANAPE_TEST_SOURCE is not set, no media to build from");
            return;
        }
    };
    let output = match std::env::var("BANAPE_TEST_OUTPUT") {
        Ok(dir) if !dir.trim().is_empty() => dir,
        _ => {
            eprintln!("SKIP: set BANAPE_TEST_OUTPUT so the build cannot write into the crate");
            return;
        }
    };

    let queue = EventQueue::new();
    let mut config = AppConfig {
        src_folder: source,
        output_dir: output,
        boot_index: 1,
        ..Default::default()
    };
    // `BANAPE_TEST_COMPONENTS=notepad,mspaint,msi` turns component patches on; without it the
    // empty component map makes every component patch return early and the run proves only the
    // copying/mounting/export plumbing.
    for id in std::env::var("BANAPE_TEST_COMPONENTS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        config
            .components
            .insert(id.to_string(), serde_json::Value::Bool(true));
        println!("component on: {id}");
    }
    api::build_start(config, queue.sink()).expect("build_start");

    let deadline = Instant::now() + Duration::from_secs(2400);
    let mut count = 0usize;
    loop {
        let batch = queue.drain();
        let terminal = batch.iter().any(|e| {
            matches!(
                e,
                CoreEvent::BuildError { .. } | CoreEvent::BuildComplete { .. }
            )
        });
        for event in batch {
            println!("{}", serde_json::to_string(&event).unwrap_or_default());
            count += 1;
        }
        if terminal {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "no terminal event after 40 min, {count} events so far"
        );
        std::thread::sleep(Duration::from_millis(500));
    }
    println!("TOTAL {count} events");
}
