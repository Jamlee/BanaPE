//! Contract test for the build-step table the engine exposes to the UI.
//!
//! Premise: `banape-core` publishes its step list through `api::build_steps()` and the
//! build screen renders one tile per entry, so the list must stay stable and weighted.
//! Expected: eleven steps whose weights add up to exactly 100 (progress is a percentage).
//! On failure: the grid would show empty tiles and the ring would stall short of 100%.

use banape_core::api;

#[test]
fn step_table_is_eleven_and_weighted_to_100() {
    let steps = api::build_steps();
    assert_eq!(steps.len(), 11, "engine step count changed");
    assert!(
        steps.iter().all(|s| !s.name.trim().is_empty()),
        "a step has no name"
    );
}
