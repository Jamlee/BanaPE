//! UI-agnostic event stream produced by the build engine and the self-test suite.
//!
//! The old Tauri shell used `app.emit(name, payload)`; the native UI receives the same
//! information as typed [`CoreEvent`] values through an [`EventSink`] callback, so the
//! engine has no dependency on any windowing or IPC layer.

use crate::selftest::TestSuiteResult;
use serde::Serialize;
use std::sync::Arc;

/// One progress/log notification emitted while a build or a self-test run is active.
#[derive(Clone, Debug, Serialize)]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CoreEvent {
    /// Build lifecycle status: `starting`, `cancelled`, `error` or `complete`.
    BuildStatus { status: String, timestamp: String },
    /// A build step became active. `index` is zero-based.
    BuildStep {
        index: usize,
        name: String,
        desc: String,
        timestamp: String,
    },
    /// Overall build progress. `step_index` / `total_steps` / `message` / `detail` are
    /// filled by the flows that know them and omitted otherwise.
    BuildProgress {
        percent: u32,
        step_index: Option<usize>,
        total_steps: Option<usize>,
        message: Option<String>,
        detail: Option<String>,
    },
    /// One log line. `level` is `info`, `success`, `warning` or `error`.
    BuildLog {
        text: String,
        level: String,
        timestamp: String,
    },
    /// Emitted once after every step finished without being cancelled or failing.
    BuildComplete { success: bool },
    /// Where the finished build wrote its ISO. Sent right before [`CoreEvent::BuildComplete`]
    /// on success; `path` is the absolute file path `<output_dir>\_Factory_\BOOTPE.iso`.
    /// `_ISO_` is only the staging folder oscdimg reads as input, not the produced image.
    BuildOutput { path: String },
    /// A step failed or the user cancelled the build.
    BuildError { message: String },
    /// One self-test log line.
    TestLog {
        text: String,
        level: String,
        timestamp: String,
    },
    /// Self-test lifecycle status: `running` or `complete`.
    TestStatus { status: String },
    /// Final self-test report, mirroring the return value of `test_start`.
    TestResult { result: TestSuiteResult },
}

/// `HH:MM:SS` local timestamp used by every log/status event.
pub fn now_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

/// Callback that receives every [`CoreEvent`]. Cheap to clone and safe to call from any
/// thread (the build runs on the crate's own Tokio runtime).
#[derive(Clone)]
pub struct EventSink(Arc<dyn Fn(CoreEvent) + Send + Sync + 'static>);

impl EventSink {
    pub fn new(handler: impl Fn(CoreEvent) + Send + Sync + 'static) -> Self {
        Self(Arc::new(handler))
    }

    /// Drops every event; useful in tests and headless callers.
    pub fn noop() -> Self {
        Self::new(|_| {})
    }

    pub fn send(&self, event: CoreEvent) {
        (self.0)(event);
    }
}

impl Default for EventSink {
    fn default() -> Self {
        Self::noop()
    }
}

impl std::fmt::Debug for EventSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EventSink")
    }
}
