//! Direct-call API for the native UI layer.
//!
//! Every function replaces one `#[tauri::command]` from the retired shell and keeps the
//! old command name, so UI call sites map 1:1:
//!
//! | old Tauri command | replacement |
//! |---|---|
//! | `wim_get_info(state, path)` | [`wim_get_info`]`(&state, path)` |
//! | `wim_mount(state, ...)` | [`wim_mount`]`(&state, ...)` |
//! | `wim_unmount(state, ...)` | [`wim_unmount`]`(&state, ...)` |
//! | `wim_get_state(state)` | [`wim_get_state`]`(&state)` |
//! | `wim_cleanup_mount_points(state)` | retired: no replacement (see [`wim_unmount_own_mount`]) |
//! | `build_start(app, state, config)` | [`build_start`]`(config, events)` |
//! | `build_cancel()` | [`build_cancel`]`()` |
//! | `build_cleanup(state, config)` | [`wim_unmount_own_mount`]`(&state)` |
//! | `dialog_browse_folder(app)` | [`dialog_browse_folder`]`()` |
//! | `dialog_browse_file(app, filters)` | [`dialog_browse_file`]`(filters)` |
//! | `config_load(state)` | [`config_load`]`()` |
//! | `config_save(state, config)` | [`config_save`]`(config)` |
//! | `patches_get_list()` | [`patches_get_list`]`()` / [`patches_list_in`]`(dir)` |
//! | `patches_get_by_category(c)` | [`patches_get_by_category`]`(c)` / [`patches_by_category_in`] |
//! | `patches_get_by_id(id)` | [`patches_get_by_id`]`(id)` / [`patches_by_id_in`] |
//! | `test_start(app, config)` | [`test_start`]`(events, config).await` |
//! | `test_is_running()` | [`test_is_running`]`()` |
//! | `test_get_default_config()` | [`test_get_default_config`]`()` |

use crate::engine::builder;
use crate::engine::config::{AppConfig, ConfigManager};
use crate::engine::wim_manager::{MountState, WimImageInfo, WimManager};
use crate::events::{now_hms, CoreEvent, EventSink};
use crate::patches::{PatchConfig, PatchLoader};
use crate::selftest::{self, TestConfig, TestSuiteResult};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::Mutex as TokioMutex;

/// Default directory that holds the `patches/**/*.toml` definitions.
///
/// `BANAPE_PATCHES_DIR` wins when set; otherwise `patches` relative to the working
/// directory (the layout the old shell used). A packaged app should call
/// [`patches_list_in`] and friends with its own resource directory instead.
pub const DEFAULT_PATCHES_DIR: &str = "patches";

/// Process-wide state shared by the WIM commands (the old `AppState`).
pub struct AppState {
    pub wim_manager: Mutex<WimManager>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            wim_manager: Mutex::new(WimManager::new()),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

// ===== Build flow =====

struct BuildState {
    cancelled: Arc<AtomicBool>,
    is_building: Arc<AtomicBool>,
}

fn build_slot() -> &'static Mutex<Option<BuildState>> {
    static SLOT: OnceLock<Mutex<Option<BuildState>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// Own Tokio runtime so `build_start` works from any caller thread (a GPUI window, a
/// plain `main`, tests) without requiring the UI to run a runtime itself.
fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("banape-core")
            .build()
            .expect("failed to start banape-core runtime")
    })
}

/// Starts an event-driven build in the background. Events are delivered to `events` on
/// the core runtime's threads; the function returns as soon as the task is spawned.
pub fn build_start(config: AppConfig, events: EventSink) -> Result<(), String> {
    let cancelled = {
        let mut slot = build_slot().lock().map_err(|e| e.to_string())?;
        if slot.is_some() {
            return Err("Build already in progress".to_string());
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        *slot = Some(BuildState {
            cancelled: cancelled.clone(),
            is_building: Arc::new(AtomicBool::new(true)),
        });
        cancelled
    };

    events.send(CoreEvent::BuildStatus {
        status: "starting".to_string(),
        timestamp: now_hms(),
    });
    events.send(CoreEvent::BuildLog {
        text: "=== BanaPE Build Started ===".to_string(),
        level: "info".to_string(),
        timestamp: now_hms(),
    });

    runtime().spawn(async move {
        let wim_manager = Arc::new(TokioMutex::new(WimManager::new()));

        // One call runs the whole pipeline. Steps, progress and per-step logs come from the
        // engine itself; this function only decides which terminal event to send.
        let outcome =
            builder::execute_build(events.clone(), config, &wim_manager, cancelled.clone()).await;

        if cancelled.load(Ordering::Relaxed) {
            events.send(CoreEvent::BuildLog {
                text: "Build cancelled by user".to_string(),
                level: "warning".to_string(),
                timestamp: now_hms(),
            });
            events.send(CoreEvent::BuildStatus {
                status: "cancelled".to_string(),
                timestamp: now_hms(),
            });
            events.send(CoreEvent::BuildError {
                message: "Cancelled".to_string(),
            });
        } else {
            match outcome {
                Err(message) => {
                    events.send(CoreEvent::BuildStatus {
                        status: "error".to_string(),
                        timestamp: now_hms(),
                    });
                    events.send(CoreEvent::BuildError { message });
                }
                Ok(iso_path) => {
                    events.send(CoreEvent::BuildProgress {
                        percent: 100,
                        step_index: None,
                        total_steps: Some(builder::get_build_steps().len()),
                        message: None,
                        detail: None,
                    });
                    events.send(CoreEvent::BuildLog {
                        text: "[OK] Build completed successfully!".to_string(),
                        level: "success".to_string(),
                        timestamp: now_hms(),
                    });
                    // Always present on success: the engine verified the file exists before it
                    // returned, so the interface can show this path and open exactly it. There is
                    // no separate "saved to" text for the interface to invent.
                    events.send(CoreEvent::BuildOutput { path: iso_path });
                    events.send(CoreEvent::BuildStatus {
                        status: "complete".to_string(),
                        timestamp: now_hms(),
                    });
                    events.send(CoreEvent::BuildComplete { success: true });
                }
            }
        }

        if let Ok(mut slot) = build_slot().lock() {
            if let Some(state) = slot.take() {
                state.is_building.store(false, Ordering::Relaxed);
            }
        }
    });

    Ok(())
}

/// Requests cancellation of the running build. The build task stops at the next step
/// boundary and emits `BuildStatus { status: "cancelled" }` + `BuildError`.
pub fn build_cancel() -> Result<(), String> {
    let slot = build_slot().lock().map_err(|e| e.to_string())?;
    match slot.as_ref() {
        Some(state) => {
            state.cancelled.store(true, Ordering::Relaxed);
            Ok(())
        }
        None => Err("No build in progress".to_string()),
    }
}

/// True while a build task is registered (from `build_start` until it finishes).
pub fn build_is_running() -> bool {
    build_slot()
        .lock()
        .map(|slot| {
            slot.as_ref()
                .map(|s| s.is_building.load(Ordering::Relaxed))
                .unwrap_or(false)
        })
        .unwrap_or(false)
}

/// Locale-independent lookup of the steps returned by [`builder::get_build_steps`].
pub fn build_steps() -> Vec<builder::StepInfo> {
    builder::get_build_steps()
}

/// Dismounts the one image the shared WIM manager mounted. Named for what it does: this is not a
/// machine-wide cleanup, and other mounts, drives and hives stay untouched - they belong to the
/// journal, entry by entry.
///
/// Retries nothing. A failed dismount comes back as an error instead of being reported as success,
/// because the manager has already forgotten the mount and cannot try again honestly.
pub fn wim_unmount_own_mount(state: &AppState) -> Result<(), String> {
    let mut wim_manager = state.wim_manager.lock().map_err(|e| e.to_string())?;
    wim_manager.unmount_own_mount()?;
    Ok(())
}

// ===== WIM management =====

pub fn wim_get_info(state: &AppState, wim_path: &str) -> Result<WimImageInfo, String> {
    let wim_manager = state.wim_manager.lock().map_err(|e| e.to_string())?;
    wim_manager.get_info(wim_path)
}

pub fn wim_mount(
    state: &AppState,
    wim_path: &str,
    index: u32,
    mount_dir: &str,
) -> Result<(), String> {
    let mut wim_manager = state.wim_manager.lock().map_err(|e| e.to_string())?;
    wim_manager.mount(wim_path, index, mount_dir)
}

pub fn wim_unmount(state: &AppState, mount_dir: &str, commit: bool) -> Result<(), String> {
    let mut wim_manager = state.wim_manager.lock().map_err(|e| e.to_string())?;
    wim_manager.unmount(mount_dir, commit)
}

pub fn wim_get_state(state: &AppState) -> Result<MountState, String> {
    let wim_manager = state.wim_manager.lock().map_err(|e| e.to_string())?;
    Ok(wim_manager.get_state().clone())
}

// ===== Configuration =====

pub fn config_load() -> Result<AppConfig, String> {
    Ok(ConfigManager::new()?.load())
}

pub fn config_save(config: AppConfig) -> Result<(), String> {
    ConfigManager::new()?.save(&config)
}

// ===== Patch definitions =====

/// Directory used by the no-argument patch helpers.
pub fn default_patches_dir() -> PathBuf {
    std::env::var_os("BANAPE_PATCHES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_PATCHES_DIR))
}

pub fn patches_get_list() -> Result<Vec<PatchConfig>, String> {
    patches_list_in(&default_patches_dir())
}

pub fn patches_get_by_category(category: String) -> Result<Vec<PatchConfig>, String> {
    patches_by_category_in(&default_patches_dir(), &category)
}

pub fn patches_get_by_id(id: String) -> Result<PatchConfig, String> {
    patches_by_id_in(&default_patches_dir(), &id)
}

/// Same as [`patches_get_list`] but reads from an explicit directory, for packaged
/// apps that resolve the resource directory themselves.
pub fn patches_list_in(patches_dir: &Path) -> Result<Vec<PatchConfig>, String> {
    PatchLoader::new(&patches_dir.to_string_lossy()).load_all_patches()
}

pub fn patches_by_category_in(
    patches_dir: &Path,
    category: &str,
) -> Result<Vec<PatchConfig>, String> {
    PatchLoader::new(&patches_dir.to_string_lossy()).get_patches_by_category(category)
}

pub fn patches_by_id_in(patches_dir: &Path, id: &str) -> Result<PatchConfig, String> {
    PatchLoader::new(&patches_dir.to_string_lossy()).load_patch_by_id(id)
}

// ===== Native dialogs =====

pub async fn dialog_browse_folder() -> Result<Option<String>, String> {
    let folder = rfd::AsyncFileDialog::new().pick_folder().await;
    Ok(folder.map(|f| f.path().to_string_lossy().to_string()))
}

pub async fn dialog_browse_file(
    filters: Option<Vec<(String, Vec<String>)>>,
) -> Result<Option<String>, String> {
    let mut dialog = rfd::AsyncFileDialog::new();
    if let Some(filter_list) = filters {
        for (name, extensions) in filter_list {
            dialog = dialog.add_filter(&name, &extensions);
        }
    }
    let file = dialog.pick_file().await;
    Ok(file.map(|f| f.path().to_string_lossy().to_string()))
}

// ===== Self-test suite =====

/// Runs the self-test suite. Log/status/result events are sent to `events` while the
/// suite runs; the final report is also returned directly.
pub async fn test_start(
    events: EventSink,
    config: Option<TestConfig>,
) -> Result<TestSuiteResult, String> {
    let cfg = config.unwrap_or_default();
    selftest::run_test_suite(&events, cfg).await
}

pub fn test_is_running() -> bool {
    selftest::is_test_running()
}

pub fn test_get_default_config() -> TestConfig {
    TestConfig::default()
}

// ===== Elevation =====

/// Whether the process already holds administrator rights.
///
/// Every `dism /Mount-Wim`, `reg load HKLM\...` and `wimlib mount` call needs it; the UI uses
/// this to warn before a build instead of failing in step 3.
pub fn is_elevated() -> bool {
    crate::engine::tool_runner::is_elevated()
}

/// Relaunch this executable through the Windows UAC prompt and exit the caller.
///
/// The engine cannot elevate itself: `NSudoC` needs an elevated parent and reports nothing when
/// it is not, so the only real path is a `runas` launch the user confirms once.
#[cfg(target_os = "windows")]
pub fn relaunch_elevated() -> Result<(), String> {
    use std::ffi::c_void;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            op: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> *mut c_void;
    }

    const SW_SHOWNORMAL: i32 = 1;

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = exe
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    let op = wide("runas");
    let file = wide(&exe.display().to_string());
    let params = wide(&args.join(" "));
    let dir = wide(&dir);

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            dir.as_ptr(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW returns a value greater than 32 on success; anything else is an error code.
    let code = result as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW(runas) failed with code {code}"))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn relaunch_elevated() -> Result<(), String> {
    Err("elevation is a Windows-only concept".to_string())
}
