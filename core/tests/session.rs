//! Headless tests for the UI-facing event path: no window, no GPU, no IPC.

use banape_core::{BuildSnapshot, CoreEvent, EventQueue};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

fn progress(percent: u32) -> CoreEvent {
    CoreEvent::BuildProgress {
        percent,
        step_index: None,
        total_steps: None,
        message: None,
        detail: None,
    }
}

fn stamp() -> String {
    "00:00:00".to_string()
}

#[test]
fn queue_keeps_order_and_loses_nothing_across_threads() {
    let queue = EventQueue::new();
    let sink = queue.sink();

    let threads: Vec<_> = (0..4u32)
        .map(|thread| {
            let sink = sink.clone();
            std::thread::spawn(move || {
                for i in 0..25u32 {
                    sink.send(progress(thread * 100 + i));
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().expect("producer thread");
    }

    assert_eq!(queue.len(), 100, "every emitted event must be queued");
    let events = queue.drain();
    assert_eq!(events.len(), 100, "drain must return every queued event");
    assert!(queue.is_empty(), "queue must be empty after drain");

    // Per-producer order is the only ordering the engine guarantees.
    for thread in 0..4u32 {
        let expected: Vec<u32> = (0..25u32).collect();
        let actual: Vec<u32> = events
            .iter()
            .filter_map(|event| match event {
                CoreEvent::BuildProgress { percent, .. } if percent / 100 == thread => {
                    Some(percent % 100)
                }
                _ => None,
            })
            .collect();
        assert_eq!(actual, expected, "producer {thread} events out of order");
    }
}

#[test]
fn waker_fires_once_per_event_and_drain_is_idempotent() {
    let queue = EventQueue::new();
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = wakes.clone();
    queue.set_waker(move || {
        counter.fetch_add(1, Ordering::SeqCst);
    });

    let sink = queue.sink();
    for i in 0..3 {
        sink.send(progress(i * 10));
    }
    assert_eq!(wakes.load(Ordering::SeqCst), 3);
    assert_eq!(queue.drain().len(), 3);
    assert!(queue.drain().is_empty(), "second drain must be empty");
    assert_eq!(wakes.load(Ordering::SeqCst), 3, "draining must not wake");
}

#[test]
fn snapshot_folds_a_full_build() {
    let mut snapshot = BuildSnapshot::new();
    assert_eq!(snapshot.status, "idle");
    assert_eq!(snapshot.percent, 0);

    snapshot.apply(&CoreEvent::BuildStatus {
        status: "starting".to_string(),
        timestamp: stamp(),
    });
    assert_eq!(snapshot.status, "starting");

    snapshot.apply(&CoreEvent::BuildStep {
        index: 1,
        name: "Mount WIM".to_string(),
        desc: "Mounting".to_string(),
        timestamp: stamp(),
    });
    assert_eq!(snapshot.status, "running", "a step implies a running build");
    assert_eq!(snapshot.step_index, Some(1));
    assert_eq!(snapshot.step_name.as_deref(), Some("Mount WIM"));

    snapshot.apply(&CoreEvent::BuildProgress {
        percent: 42,
        step_index: Some(2),
        total_steps: Some(8),
        message: Some("Applying patches".to_string()),
        detail: Some("3 / 12".to_string()),
    });
    assert_eq!(snapshot.percent, 42);
    assert_eq!(snapshot.step_index, Some(2));
    assert_eq!(snapshot.total_steps, Some(8));
    assert_eq!(snapshot.message.as_deref(), Some("Applying patches"));
    assert_eq!(snapshot.step_desc.as_deref(), Some("3 / 12"));

    snapshot.apply(&progress(140));
    assert_eq!(snapshot.percent, 100, "percent is clamped to 100");

    snapshot.apply(&CoreEvent::BuildLog {
        text: "line".to_string(),
        level: "info".to_string(),
        timestamp: stamp(),
    });
    assert_eq!(snapshot.log_lines, 1);

    snapshot.apply(&CoreEvent::BuildComplete { success: true });
    assert_eq!(snapshot.status, "complete");
    assert!(snapshot.success);
    assert_eq!(snapshot.percent, 100);
}

#[test]
fn failed_build_sets_error_and_next_run_clears_it() {
    let mut snapshot = BuildSnapshot::new();
    snapshot.apply(&CoreEvent::BuildStatus {
        status: "starting".to_string(),
        timestamp: stamp(),
    });
    snapshot.apply(&CoreEvent::BuildError {
        message: "disk full".to_string(),
    });
    assert_eq!(snapshot.status, "error");
    assert_eq!(snapshot.error.as_deref(), Some("disk full"));

    snapshot.apply(&CoreEvent::BuildComplete { success: false });
    assert_eq!(snapshot.status, "error");
    assert!(!snapshot.success);

    snapshot.apply(&CoreEvent::BuildStatus {
        status: "starting".to_string(),
        timestamp: stamp(),
    });
    assert!(snapshot.error.is_none(), "a new run starts clean");
    assert_eq!(snapshot.status, "starting");
    assert_eq!(snapshot.log_lines, 0);
}

#[test]
fn apply_all_matches_sequential_apply() {
    let events = vec![
        CoreEvent::BuildStatus {
            status: "starting".to_string(),
            timestamp: stamp(),
        },
        progress(10),
        CoreEvent::BuildComplete { success: true },
    ];
    let mut batched = BuildSnapshot::new();
    batched.apply_all(&events);

    let mut stepwise = BuildSnapshot::new();
    for event in &events {
        stepwise.apply(event);
    }
    assert_eq!(batched, stepwise);
}
