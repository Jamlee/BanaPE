// The app crate must reach the engine through `banape-core` and see its events.
// A build with no install source is the cheapest honest probe: the engine either
// rejects it up front or reports `BuildError`, and either way the event queue has to
// hand the UI a terminal event instead of hanging.
use banape_core::events::CoreEvent;
use banape_core::session::EventQueue;
use std::time::{Duration, Instant};

#[test]
fn build_reaches_a_terminal_event_without_a_source() {
    let queue = EventQueue::new();
    let sink = queue.sink();
    if banape_core::api::build_start(Default::default(), sink).is_err() {
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let events = queue.drain();
        for event in &events {
            eprintln!("EVENT {event:?}");
        }
        if events.iter().any(|e| {
            matches!(
                e,
                CoreEvent::BuildError { .. } | CoreEvent::BuildComplete { .. }
            )
        }) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "engine never reached a terminal event"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}
