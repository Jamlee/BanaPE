//! BanaPE core library: build engine, TOML patch system, WIM/ISO tooling and the
//! self-test suite, with no dependency on Tauri or any windowing layer.
//!
//! The UI talks to this crate through [`api`] (one plain function per former
//! `#[tauri::command]`) and receives asynchronous updates as [`events::CoreEvent`]
//! values delivered to an [`events::EventSink`].

pub mod api;
pub mod engine;
pub mod events;
pub mod patches;
pub mod paths;
pub mod prefs;
pub mod selftest;
pub mod session;

pub use api::AppState;
pub use events::{CoreEvent, EventSink};
pub use session::{BuildSnapshot, EventQueue};
