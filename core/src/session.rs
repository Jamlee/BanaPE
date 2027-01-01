//! UI-facing delivery for [`CoreEvent`]s.
//!
//! The engine emits events from the crate's Tokio runtime threads, while a native UI
//! (GPUI) can only touch its own state on the foreground thread. [`EventQueue`] bridges
//! the two without any IPC layer:
//!
//! * [`EventQueue::sink`] returns an [`EventSink`] that appends to a bounded-free queue
//!   and then pokes the registered waker;
//! * the UI registers a waker that schedules a drain on its own thread (for GPUI:
//!   `cx.spawn(...)` + `cx.notify()`);
//! * [`EventQueue::drain`] hands over every pending event in emission order, losing
//!   nothing when the UI is busy or the window is throttled;
//! * [`BuildSnapshot::apply`] folds those events into the small set of values a build
//!   screen actually renders, so the same fold can be unit-tested without a window.

use crate::events::{CoreEvent, EventSink};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

type Waker = Arc<dyn Fn() + Send + Sync + 'static>;

#[derive(Default)]
struct QueueInner {
    events: Mutex<VecDeque<CoreEvent>>,
    waker: Mutex<Option<Waker>>,
}

/// Thread-safe event queue between the engine and one UI window.
///
/// Cheap to clone: every clone addresses the same queue.
#[derive(Clone, Default)]
pub struct EventQueue {
    inner: Arc<QueueInner>,
}

impl EventQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sink to hand to [`crate::api::build_start`] or [`crate::api::test_start`].
    ///
    /// Events are queued and then the waker runs, so the UI is poked once per event.
    pub fn sink(&self) -> EventSink {
        let inner = self.inner.clone();
        EventSink::new(move |event| {
            let waker = {
                let mut events = match inner.events.lock() {
                    Ok(events) => events,
                    // A poisoned queue means a UI panic while draining; keep the payload.
                    Err(poisoned) => poisoned.into_inner(),
                };
                events.push_back(event);
                inner.waker.lock().ok().and_then(|waker| waker.clone())
            };
            if let Some(waker) = waker {
                waker();
            }
        })
    }

    /// Registers the callback that runs on the engine thread after every queued event.
    /// Use it to schedule a foreground drain; it must not touch UI state directly.
    pub fn set_waker(&self, waker: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut slot) = self.inner.waker.lock() {
            *slot = Some(Arc::new(waker));
        }
    }

    /// Takes every pending event, in emission order. Call from the UI thread.
    pub fn drain(&self) -> Vec<CoreEvent> {
        let mut events = match self.inner.events.lock() {
            Ok(events) => events,
            Err(poisoned) => poisoned.into_inner(),
        };
        events.drain(..).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.inner
            .events
            .lock()
            .map(|events| events.is_empty())
            .unwrap_or(true)
    }

    pub fn len(&self) -> usize {
        self.inner
            .events
            .lock()
            .map(|events| events.len())
            .unwrap_or(0)
    }
}

/// Values a build screen renders, folded from the event stream.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildSnapshot {
    /// `idle`, `starting`, `running`, `cancelled`, `error` or `complete`.
    pub status: String,
    pub percent: u32,
    /// Zero-based index of the active step, `None` before the first step starts.
    pub step_index: Option<usize>,
    pub total_steps: Option<usize>,
    pub step_name: Option<String>,
    pub step_desc: Option<String>,
    pub message: Option<String>,
    /// `true` only after a build that reached [`CoreEvent::BuildComplete`].
    pub success: bool,
    pub error: Option<String>,
    /// Absolute ISO path reported by [`CoreEvent::BuildOutput`], cleared when a new run starts.
    pub output: Option<String>,
    /// How many log lines have arrived; the log list itself stays in the UI.
    pub log_lines: usize,
}

impl BuildSnapshot {
    pub fn new() -> Self {
        Self {
            status: "idle".to_string(),
            ..Default::default()
        }
    }

    /// Folds one event into the snapshot. Log and test events only bump counters.
    pub fn apply(&mut self, event: &CoreEvent) {
        match event {
            CoreEvent::BuildStatus { status, .. } => {
                self.status = status.clone();
                if status == "starting" {
                    // A new run starts from a clean slate, including the previous error.
                    self.percent = 0;
                    self.step_index = None;
                    self.step_name = None;
                    self.step_desc = None;
                    self.message = None;
                    self.error = None;
                    self.success = false;
                    self.output = None;
                    self.log_lines = 0;
                }
            }
            CoreEvent::BuildStep {
                index, name, desc, ..
            } => {
                self.step_index = Some(*index);
                self.step_name = Some(name.clone());
                self.step_desc = Some(desc.clone());
                self.mark_running();
            }
            CoreEvent::BuildProgress {
                percent,
                step_index,
                total_steps,
                message,
                detail,
            } => {
                self.percent = (*percent).min(100);
                if step_index.is_some() {
                    self.step_index = *step_index;
                }
                if total_steps.is_some() {
                    self.total_steps = *total_steps;
                }
                if message.is_some() {
                    self.message = message.clone();
                }
                if let Some(detail) = detail {
                    self.step_desc = Some(detail.clone());
                }
                self.mark_running();
            }
            CoreEvent::BuildLog { .. } => {
                self.log_lines += 1;
            }
            CoreEvent::BuildComplete { success } => {
                self.success = *success;
                self.status = if *success { "complete" } else { "error" }.to_string();
                if *success {
                    self.percent = 100;
                }
            }
            CoreEvent::BuildOutput { path } => {
                self.output = Some(path.clone());
            }
            CoreEvent::BuildError { message } => {
                self.error = Some(message.clone());
                self.status = "error".to_string();
            }
            CoreEvent::TestLog { .. } => {}
            CoreEvent::TestStatus { .. } => {}
            CoreEvent::TestResult { .. } => {}
        }
    }

    /// A step or progress event means work is happening. The engine only sends
    /// `starting` / `cancelled` / `error` / `complete`, so `running` is derived here and
    /// never overrides a terminal state.
    fn mark_running(&mut self) {
        if matches!(self.status.as_str(), "idle" | "starting" | "running") {
            self.status = "running".to_string();
        }
    }

    /// Convenience for a UI that drains the queue once per frame:
    /// folds every event and returns the final snapshot.
    pub fn apply_all(&mut self, events: &[CoreEvent]) {
        for event in events {
            self.apply(event);
        }
    }
}
