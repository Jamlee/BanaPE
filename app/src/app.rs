// Application state and behaviour for the GPUI front end. Ported from the
// Vue `<script setup>` block; behaviour matches the Tauri app screen for screen.
use crate::data::{self, COMPONENT_COUNT, COMPONENTS, MB_PER_COMPONENT, PresetDef};
use crate::i18n::Locale;
use banape_core::events::CoreEvent;
use banape_core::session::{BuildSnapshot, EventQueue};
use gpui::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone)]
pub struct ComponentState {
    pub id: &'static str,
    pub enabled: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    Info,
    Success,
    Error,
}

#[derive(Clone)]
pub struct LogEntry {
    pub time: String,
    pub text: String,
    pub kind: LogKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    Iso,
    Usb,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Aux {
    Settings,
    About,
    Test,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WimInfo {
    pub filename: String,
    /// The version line of the install image (`10.0.26100`), or a dash when its header could
    /// not be read.
    pub version: String,
    /// The install image size, formatted for the card (`3.57 GB`).
    pub size: String,
    pub images: u32,
}

// ===== Step 1: installation source =====

/// Where step 1 stands: nothing chosen, a folder dialog open, or a folder probed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceState {
    /// No folder chosen yet; the drop card invites a pick.
    Empty,
    /// A folder dialog is open. `fallback` is what a dismissed dialog returns to.
    Picking { fallback: Box<SourceState> },
    /// A folder was chosen and probed; see [`SourceReady`].
    Ready(SourceReady),
}

/// A chosen folder and what probing it found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceReady {
    /// The folder the user chose.
    pub folder: PathBuf,
    /// What probing `folder` found or missed.
    pub probe: SourceProbe,
}

/// Outcome of probing a chosen folder: what the engine needs, or what the folder lacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceProbe {
    /// Both files are there: `install.wim` at `image` and `sources\boot.wim`.
    /// `boot_images` is the image count of `sources\boot.wim`, which is what the
    /// "Image N / M" control counts (SPEC 6.1); it is `1` when that file's header cannot be
    /// read, so the control cannot switch.
    Found {
        image: PathBuf,
        boot_images: u32,
        /// `version` from the install image's own XML, empty when the header did not parse.
        version: String,
        /// Size of `install.wim` in bytes, `0` when it could not be stat-ed.
        install_bytes: u64,
    },
    /// The folder is unusable; `reason` names what is missing.
    Missing(SourceMissing),
}

/// What a chosen folder lacks. Both WIMs are required at step 1 (SPEC 6.1): the engine
/// opens `<src_folder>\sources\boot.wim` at step 2 and returns `boot.wim not found` when it
/// is absent (`banape_core::engine::builder`), and `sources\install.wim` is the image the
/// wizard promises to find. A folder missing either fails here, not at step 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceMissing {
    /// The path is not a directory (drive unplugged, mount removed).
    NotAFolder,
    /// `sources\boot.wim` is there; `sources\install.wim` is missing.
    NoInstallImage,
    /// `sources\install.wim` is there; `sources\boot.wim` is missing.
    NoBootImage,
    /// Neither `sources\install.wim` nor `sources\boot.wim` exists.
    MissingBoth,
    /// The chosen `.iso` could not be attached, so there is no root to probe (SPEC 6.1).
    MountFailed,
    /// Windows asked for an administrator token and the answer was no; nothing was attached.
    MountCancelled,
    /// Windows attached the image but never handed out a drive letter; it was detached again.
    MountNoLetter,
}

impl SourceMissing {
    /// Copy key for the error card; every text names the file(s) that are missing.
    pub fn notice_key(self) -> &'static str {
        match self {
            SourceMissing::NotAFolder => "wizard.sourceMissingFolder",
            SourceMissing::NoInstallImage => "wizard.sourceMissing",
            SourceMissing::NoBootImage => "wizard.sourceMissingBoot",
            SourceMissing::MissingBoth => "wizard.sourceMissingBoth",
            SourceMissing::MountFailed => "wizard.sourceMountFailed",
            SourceMissing::MountCancelled => "wizard.sourceMountCancelled",
            SourceMissing::MountNoLetter => "wizard.sourceMountNoLetter",
        }
    }
}

/// Maps one mount failure onto the step-1 notice shown to the user. Kept separate from the
/// GPUI update so the cancelled-prompt notice can be checked without a window.
fn source_missing_for_mount(error: &crate::iso::MountError) -> SourceMissing {
    match error {
        crate::iso::MountError::Cancelled => SourceMissing::MountCancelled,
        crate::iso::MountError::NoLetter => SourceMissing::MountNoLetter,
        crate::iso::MountError::Failed(_) => SourceMissing::MountFailed,
    }
}

/// The values the step-1 view reads: the ready card shows `wim`, the error notice shows
/// when `wim_error` is set, and the path field shows `folder`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceSnapshot {
    pub folder: String,
    pub wim: Option<WimInfo>,
    pub wim_error: bool,
}

/// Step 1's three-state machine: empty -> picking -> ready (found or missing), with a
/// dismissed dialog returning to whatever it covered. No gpui types here, so every
/// transition is unit-testable without a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceMachine {
    state: SourceState,
}

impl Default for SourceMachine {
    fn default() -> Self {
        Self {
            state: SourceState::Empty,
        }
    }
}

impl SourceMachine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> &SourceState {
        &self.state
    }

    /// True while a folder dialog is open.
    pub fn is_picking(&self) -> bool {
        matches!(self.state, SourceState::Picking { .. })
    }

    /// Opens the dialog over the settled state. Returns `false` when one is already open.
    pub fn begin_pick(&mut self) -> bool {
        if self.is_picking() {
            return false;
        }
        let fallback = std::mem::replace(&mut self.state, SourceState::Empty);
        self.state = SourceState::Picking {
            fallback: Box::new(fallback),
        };
        true
    }

    /// The dialog closed: `None` restores what it covered, `Some(folder)` probes `folder`.
    /// Ignored when no dialog is open.
    pub fn finish_pick(&mut self, choice: Option<PathBuf>) {
        let SourceState::Picking { fallback } =
            std::mem::replace(&mut self.state, SourceState::Empty)
        else {
            return;
        };
        self.state = match choice {
            Some(folder) => SourceState::Ready(probe_folder(folder)),
            None => *fallback,
        };
    }

    /// The dialog returned a path, but it could not become a root: an `.iso` that Windows did
    /// not attach (SPEC 6.1). The state settles on the notice instead of a half-chosen source.
    pub fn finish_pick_failed(&mut self, chosen: PathBuf, reason: SourceMissing) {
        let SourceState::Picking { .. } = self.state else {
            return;
        };
        self.state = SourceState::Ready(SourceReady {
            folder: chosen,
            probe: SourceProbe::Missing(reason),
        });
    }

    /// The values the step-1 view reads.
    pub fn snapshot(&self) -> SourceSnapshot {
        self.state.snapshot()
    }
}

impl SourceState {
    /// The step-1 view values for this state. `Picking` shows what the dialog covers, so
    /// the card does not flicker while a modal dialog is up.
    pub fn snapshot(&self) -> SourceSnapshot {
        match self {
            SourceState::Empty => SourceSnapshot::default(),
            SourceState::Picking { fallback } => fallback.snapshot(),
            SourceState::Ready(ready) => match &ready.probe {
                SourceProbe::Found {
                    boot_images,
                    version,
                    install_bytes,
                    ..
                } => SourceSnapshot {
                    folder: ready.folder.display().to_string(),
                    wim: Some(WimInfo {
                        filename: "install.wim".to_string(),
                        version: if version.is_empty() {
                            "—".to_string()
                        } else {
                            version.clone()
                        },
                        size: if *install_bytes == 0 {
                            "—".to_string()
                        } else {
                            format_size(*install_bytes)
                        },
                        images: *boot_images,
                    }),
                    wim_error: false,
                },
                SourceProbe::Missing(_) => SourceSnapshot {
                    folder: ready.folder.display().to_string(),
                    wim: None,
                    wim_error: true,
                },
            },
        }
    }
}

/// Probes a chosen folder: both `sources\install.wim` and `sources\boot.wim` must exist.
fn probe_folder(folder: PathBuf) -> SourceReady {
    let probe = match find_install_wim(&folder) {
        Ok(image) => match probe_boot_wim(&folder) {
            Ok(boot_images) => {
                let (version, install_bytes) = read_install_image(&image).unwrap_or_default();
                SourceProbe::Found {
                    image,
                    boot_images,
                    version,
                    install_bytes,
                }
            }
            Err(reason) => SourceProbe::Missing(reason),
        },
        Err(reason) => SourceProbe::Missing(reason),
    };
    SourceReady { folder, probe }
}

/// What the install image says about itself, read once at probe time: its `version` line and
/// its size. Both are best effort — a file whose header does not parse leaves an empty version
/// so the card shows a dash instead of a made-up build number.
fn read_install_image(image: &Path) -> Option<(String, u64)> {
    let path = image.to_path_buf().into_os_string().into_string().ok()?;
    let info = banape_core::engine::wim_meta::read(&path).ok()?;
    let version = info.version.or(info.build).unwrap_or_default();
    let bytes = std::fs::metadata(image).map(|meta| meta.len()).unwrap_or(0);
    Some((version, bytes))
}

/// A byte count as the card shows it: one decimal for GB, whole MB below that.
fn format_size(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * MB;
    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{} MB", bytes / MB)
    } else {
        format!("{} KB", bytes / 1024)
    }
}

/// Locates `<folder>\sources\install.wim`. The folder itself must be the media root that
/// holds `sources\`, because that root is what the engine joins (`sources\boot.wim` at
/// step 2, `sources\install.wim` at step 4), so a `sources` folder picked directly is not
/// a usable root.
pub fn find_install_wim(folder: &Path) -> Result<PathBuf, SourceMissing> {
    if !folder.is_dir() {
        return Err(SourceMissing::NotAFolder);
    }
    let sources = folder.join("sources");
    let image = sources.join("install.wim");
    if image.is_file() {
        return Ok(image);
    }
    Err(if sources.join("boot.wim").is_file() {
        SourceMissing::NoInstallImage
    } else {
        SourceMissing::MissingBoth
    })
}

/// Requires `<folder>\sources\boot.wim` and counts its images from the file header
/// in-process: a stock machine has neither `wimlib-imagex` nor an unelevated `dism` (M17).
/// The count falls back to `1` when the header is unreadable, which disables switching in
/// the "Image N / M" control.
fn probe_boot_wim(folder: &Path) -> Result<u32, SourceMissing> {
    let sources = folder.join("sources");
    let boot = sources.join("boot.wim");
    if !boot.is_file() {
        return Err(if sources.join("install.wim").is_file() {
            SourceMissing::NoBootImage
        } else {
            SourceMissing::MissingBoth
        });
    }
    let Ok(path) = boot.into_os_string().into_string() else {
        return Ok(1);
    };
    Ok(match banape_core::engine::wim_meta::read(&path) {
        Ok(info) => info.image_count.unwrap_or(1).max(1),
        Err(_) => 1,
    })
}

/// Copy key for the step-1 warning shown after a silent detach was refused. Design owns the
/// copy; until the key ships in the locale tables the warning stays hidden.
pub const DETACH_PENDING_KEY: &str = "wizard.sourceDetachPending";

/// Records what a silent detach reported: a refusal (`StillMounted`) raises the step-1
/// warning, a success clears it. It cannot fail the switch — the new source was committed
/// before the detach ran and is never rolled back because an old image stayed attached.
pub fn record_detach(pending: &mut bool, outcome: &Result<(), crate::iso::StillMounted>) {
    *pending = outcome.is_err();
}

/// Step-1 warning text for an image that stayed attached, or `None` when nothing is pending
/// or the locale does not carry `wizard.sourceDetachPending`: a missing key hides the bar
/// instead of printing the raw key.
pub fn detach_pending_text(locale: Locale, pending: bool) -> Option<String> {
    if !pending {
        return None;
    }
    let text = locale.tr(DETACH_PENDING_KEY);
    (text != DETACH_PENDING_KEY).then_some(text)
}

/// Running-phase caption: "Step 6 / 11 · Keep BanaPE open" in the active locale. `step_index` is
/// the engine's zero-based index and stays negative until the first step starts, so the caption
/// names step 1 while the engine is still warming up (SPEC 6.4).
pub fn build_phase_text(locale: Locale, step_index: i32, total: usize) -> String {
    let current = (step_index.max(0) + 1).to_string();
    let total = total.to_string();
    locale.trf(
        "wizard.buildPhase",
        &[("current", current.as_str()), ("total", total.as_str())],
    )
}

pub struct BanaPe {
    pub locale: Locale,
    /// True while the language menu is on `locale.followSystem`; picking a concrete
    /// language clears it (SPEC 8.12 makes following the OS the first-launch default).
    pub locale_follow_system: bool,
    pub locale_open: bool,
    /// A press on the language pill already toggled its menu, so the click that follows that
    /// same press must not toggle it back. Cleared by the first click after the press.
    pub locale_press_opened: bool,
    /// Keyboard-highlighted language-menu row: 0 is follow-system, 1..=5 are the five languages.
    pub locale_highlight: usize,
    /// Focus target of the language pill, restored when the menu closes via Esc or selection.
    pub locale_pill_focus: FocusHandle,
    /// Focus targets for the six language-menu rows, in menu order.
    pub locale_row_focus: Vec<FocusHandle>,
    pub step: usize,
    pub aux: Option<Aux>,
    pub test_from_settings: bool,
    pub components: Vec<ComponentState>,
    pub presets: Vec<PresetDef>,
    pub output_mode: OutputMode,
    pub output_path: String,
    pub source_folder: String,
    /// The `.iso` this session attached, if the source came from an image (SPEC 6.1). Detached
    /// when the source is replaced and when the window closes.
    pub mounted_iso: Option<PathBuf>,
    /// True after a replaced `.iso` refused the silent detach: the image is still attached and
    /// step 1 shows `wizard.sourceDetachPending`. Cleared when a later detach succeeds.
    pub detach_pending: bool,
    pub adk_path: String,
    pub wim: Option<WimInfo>,
    pub wim_error: bool,
    pub show_advanced: bool,
    pub boot_index: u32,
    pub show_custom: bool,
    pub selected: Option<&'static str>,
    pub search: String,
    pub search_focus: FocusHandle,
    /// Holds the focus while a popover is open, so `Esc` reaches the root dismisser (SPEC 5.2).
    pub root_focus: FocusHandle,
    pub expanded: HashSet<&'static str>,
    pub building: bool,
    /// True while the UAC prompt raised by a build press is open: a second press is ignored
    /// (`elevation::build_gate`). Cleared when the prompt is declined or the launch fails.
    pub relaunch_pending: bool,
    pub build_done: bool,
    pub progress: u32,
    pub build_step: i32,
    pub logs: Vec<LogEntry>,
    /// Engine events delivered from the core runtime threads; drained on the UI thread.
    pub core_events: EventQueue,
    /// Fold of the engine events: `status` / `percent` / `step_index` as the engine sent them.
    pub build_snapshot: BuildSnapshot,
    /// Real ISO path reported by `CoreEvent::BuildOutput`; completion copy and logs use this,
    /// never the folder string chosen in step 3.
    pub reported_output: Option<String>,
    /// Conclusion shown in the command bar when the last run failed: the engine's last error
    /// log event's first line with the `[FAILED]` prefix removed. Never composed by the UI.
    pub build_failure: Option<String>,
    /// Scroll handle for the build log body, used for failure auto-scroll and keyboard review.
    pub build_log_scroll: ScrollHandle,
    /// Focus target for the build log body after a failure event arrives.
    pub build_log_focus: FocusHandle,
    /// Set when a failure event arrives; the next build render moves focus to the log card.
    pub build_log_focus_pending: bool,
    /// Step-1 state machine; `source_folder`, `wim` and `wim_error` mirror its snapshot.
    pub source: SourceMachine,
    /// Dev-only: render the three shipped weights side by side (BANAPE_DEV_SCREEN=weights).
    pub weights_demo: bool,
    pub test_iso: String,
    pub test_boot: u32,
    pub test_timeout: String,
    pub test_running: bool,
    pub test_params_open: bool,
    pub test_logs: Vec<LogEntry>,
    pub version: String,
}

/// Version badge text: `v0.1.0` when no build stamp was injected at compile time, otherwise
/// `v0.1.0 · <stamp>`. The stamp comes only from an explicitly set, non-empty
/// `BANAPE_BUILD_STAMP` via `option_env!`; the build script never reads the clock, so a local
/// build that should carry a timestamp must set `BANAPE_BUILD_STAMP=MMDD.HHmm` itself.
pub const APP_VERSION_BADGE: &str = concat!("v", env!("CARGO_PKG_VERSION"));

pub fn version_badge(stamp: Option<&str>) -> String {
    match stamp.map(str::trim).filter(|value| !value.is_empty()) {
        Some(stamp) => format!("{APP_VERSION_BADGE} · {stamp}"),
        None => APP_VERSION_BADGE.to_string(),
    }
}

/// Menu order required by SPEC 5.2: follow system, English, 简体中文, 日本語, 한국어, Русский.
/// A new locale is appended at the end; the existing order is never reshuffled.
pub const LOCALE_MENU_ORDER: [Locale; 5] =
    [Locale::En, Locale::ZhCn, Locale::Ja, Locale::Ko, Locale::Ru];
/// One row per shipped locale plus the "follow system" row. Derived, so adding a locale to
/// the order above cannot leave the row count behind.
pub const LOCALE_MENU_ROWS: usize = LOCALE_MENU_ORDER.len() + 1;

/// What one language-menu key press means. Kept pure so the SPEC 5.2 key table is testable
/// without opening a window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LocaleMenuAction {
    Open,
    Cycle(isize),
    Move(usize),
    Choose(usize),
    CloseAndFocusPill,
    CloseAndPassTab,
    Ignore,
}

/// Maps a key press against the language pill/menu to one action.
///
/// Closed pill: Enter / Space / Alt+Down open the menu on the current language; Up / Down switch
/// the language directly (wrapping) without opening. Open menu: Up / Down wrap the highlight,
/// Home / End jump to the ends, Enter / Space choose the highlighted row, Esc closes and returns
/// focus to the pill, Tab / Shift+Tab close first and then pass the key to normal traversal.
pub fn locale_menu_action(
    open: bool,
    highlight: usize,
    key: &str,
    alt: bool,
    shift: bool,
    modified: bool,
) -> LocaleMenuAction {
    let _ = shift;
    if open {
        if key == "tab" || key == "shift-tab" {
            return LocaleMenuAction::CloseAndPassTab;
        }
        if modified {
            return LocaleMenuAction::Ignore;
        }
        match key {
            "up" => LocaleMenuAction::Move((highlight + LOCALE_MENU_ROWS - 1) % LOCALE_MENU_ROWS),
            "down" => LocaleMenuAction::Move((highlight + 1) % LOCALE_MENU_ROWS),
            "home" => LocaleMenuAction::Move(0),
            "end" => LocaleMenuAction::Move(LOCALE_MENU_ROWS - 1),
            "enter" | "space" => LocaleMenuAction::Choose(highlight.min(LOCALE_MENU_ROWS - 1)),
            "escape" => LocaleMenuAction::CloseAndFocusPill,
            _ => LocaleMenuAction::Ignore,
        }
    } else {
        if alt && key == "down" {
            return LocaleMenuAction::Open;
        }
        if modified {
            return LocaleMenuAction::Ignore;
        }
        match key {
            "enter" | "space" => LocaleMenuAction::Open,
            "down" => LocaleMenuAction::Cycle(1),
            "up" => LocaleMenuAction::Cycle(-1),
            _ => LocaleMenuAction::Ignore,
        }
    }
}

/// Accessible description of one language-menu row. Rows are `Button`s with an
/// `AccessibleAction::Click` (UIA InvokePattern comes from gpui's `on_click`), and the current
/// row carries selected and toggled state so a screen reader announces the selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocaleRowA11y {
    pub role: Role,
    pub label: String,
    pub selected: bool,
    pub toggled: Toggled,
    pub invoke: AccessibleAction,
}

pub fn locale_row_a11y(language: &str, name: &str, selected: bool) -> LocaleRowA11y {
    LocaleRowA11y {
        role: Role::Button,
        label: format!("{language}: {name}"),
        selected,
        toggled: if selected {
            Toggled::True
        } else {
            Toggled::False
        },
        invoke: AccessibleAction::Click,
    }
}

impl BanaPe {
    /// `resume` is the wizard state an elevated copy inherits from the press that relaunched it
    /// (`elevation::RESUME_FLAG` on this command line); `None` opens the ordinary first frame.
    pub fn with_resume(cx: &mut Context<Self>, resume: Option<PathBuf>) -> Self {
        let mut expanded: HashSet<&'static str> = HashSet::new();
        for c in data::CATEGORIES {
            expanded.insert(c.key);
        }
        for s in data::SUBGROUP_ORDER {
            expanded.insert(s);
        }
        // SPEC 4.6: resolve the language before the first frame, so the window never opens
        // in English and then flips. `"language": null` in `prefs.json` means "follow the OS" (M6).
        let pinned = banape_core::prefs::load_language();
        let locale = Locale::resolve(pinned.as_deref());
        let mut app = Self {
            locale,
            locale_follow_system: pinned.is_none(),
            locale_open: false,
            locale_press_opened: false,
            locale_highlight: 0,
            locale_pill_focus: cx.focus_handle(),
            locale_row_focus: (0..LOCALE_MENU_ROWS).map(|_| cx.focus_handle()).collect(),
            step: 0,
            aux: None,
            test_from_settings: false,
            components: COMPONENTS
                .iter()
                .map(|c| ComponentState {
                    id: c.id,
                    enabled: c.enabled_by_default,
                })
                .collect(),
            presets: data::presets(),
            output_mode: OutputMode::Iso,
            output_path: String::new(),
            source_folder: String::new(),
            mounted_iso: None,
            detach_pending: false,
            adk_path: String::new(),
            wim: None,
            wim_error: false,
            show_advanced: false,
            // 1-based WIM image index; image 1 is the PE on retail media, 2 is Windows Setup.
            boot_index: 1,
            show_custom: false,
            selected: None,
            search: String::new(),
            search_focus: cx.focus_handle(),
            root_focus: cx.focus_handle(),
            expanded,
            building: false,
            relaunch_pending: false,
            build_done: false,
            progress: 0,
            build_step: -1,
            logs: Vec::new(),
            core_events: EventQueue::new(),
            build_snapshot: BuildSnapshot::new(),
            reported_output: None,
            build_failure: None,
            build_log_scroll: ScrollHandle::new(),
            build_log_focus: cx.focus_handle(),
            build_log_focus_pending: false,
            source: SourceMachine::new(),
            weights_demo: false,
            // No baked-in path: the old default pointed at `e:\iso`, a drive this machine never had.
            test_iso: String::new(),
            test_boot: 1,
            test_timeout: "300".to_string(),
            test_running: false,
            test_params_open: false,
            test_logs: Vec::new(),
            version: version_badge(option_env!("BANAPE_BUILD_STAMP")),
        };
        app.apply_dev_hooks();
        // An elevated copy restores the wizard the press saved and stops on step 3; the user
        // confirms and presses the build button again. Resume before the screenshot hooks run,
        // so a resumed window never mixes with a dev screen.
        if let Some(path) = resume {
            app.resume_build(path, cx);
            return app;
        }
        // Screenshot hook: take a real `.iso` through the same path the picker uses, so step 1
        // can be looked at without driving a native file dialog. It runs before the build hook,
        // because a build started first would have no source to read.
        if let Ok(path) = std::env::var("BANAPE_DEV_SOURCE_ISO") {
            let chosen = PathBuf::from(path);
            let mounted: Option<Result<PathBuf, crate::iso::MountError>> =
                crate::iso::is_iso(&chosen).then(|| crate::iso::mount(&chosen));
            app.source.begin_pick();
            app.finish_source_pick(Some(chosen), mounted, cx);
        }
        // Screenshot hook: drive one real engine build instead of the canned one.
        if std::env::var("BANAPE_DEV_AUTOBUILD").is_ok() {
            app.step = 3;
            app.building = false;
            app.start_build(cx);
        }
        app
    }

    /// Developer hook used by the screenshot harness: start on a specific screen
    /// instead of step 1. Driven by `BANAPE_DEV_SCREEN` and `BANAPE_DEV_LOCALE`.
    fn apply_dev_hooks(&mut self) {
        if let Ok(code) = std::env::var("BANAPE_DEV_LOCALE")
            && let Some(loc) = Locale::from_code(&code)
        {
            self.locale = loc;
            self.locale_follow_system = false;
        }
        // Dev-only checks of the config write path (`config.json`): pin or clear `locale`
        // exactly the way the language menu does, then exit through the screenshot harness.
        if let Ok(code) = std::env::var("BANAPE_DEV_PIN_LOCALE")
            && let Some(loc) = Locale::from_code(&code)
        {
            self.pin_locale(loc);
        }
        if std::env::var("BANAPE_DEV_LOCALE_OPEN").is_ok() {
            self.locale_open = true;
        }
        if std::env::var("BANAPE_DEV_FOLLOW_LOCALE").is_ok() {
            self.follow_system_locale();
        }
        // Dev-only: a build now requires an output folder, so a hook-driven build names it here
        // instead of going through the native folder picker.
        if let Ok(dir) = std::env::var("BANAPE_DEV_OUTPUT") {
            self.output_path = dir;
        }

        let Ok(screen) = std::env::var("BANAPE_DEV_SCREEN") else {
            return;
        };
        let needs_source = matches!(
            screen.as_str(),
            "step2" | "step2tree" | "review" | "build" | "buildrun" | "builddone"
        );
        if needs_source {
            self.source_folder = "E:\\sources\\Win11_25H2".to_string();
            self.output_path = "E:\\sources\\BanaPE_Out".to_string();
            self.wim = Some(WimInfo {
                filename: "install.wim".to_string(),
                version: "Windows 11 25H2 x64".to_string(),
                size: "4.7 GB".to_string(),
                images: 5,
            });
        }

        match screen.as_str() {
            "step2" => self.step = 1,
            "step2tree" => {
                self.step = 1;
                self.show_custom = true;
                self.selected = Some("ime_zhcn");
            }
            "review" => self.step = 2,
            "weights" => self.weights_demo = true,
            "build" => self.step = 3,
            "buildrun" => {
                self.step = 3;
                self.building = true;
                self.progress = 13;
                self.build_step = 0;
                self.push_log(self.locale.tr("log.buildStarted"), LogKind::Info);
                let count = self.enabled_count().to_string();
                let text = self
                    .locale
                    .trf("log.componentInfo", &[("count", count.as_str())]);
                self.push_log(text, LogKind::Info);
                let name = self.locale.step_name(0);
                let total = crate::theme::BUILD_STEPS.to_string();
                let text = self.locale.trf(
                    "log.step",
                    &[
                        ("current", "1"),
                        ("total", total.as_str()),
                        ("name", name.as_str()),
                    ],
                );
                self.push_log(text, LogKind::Info);
            }
            "builddone" => {
                self.step = 3;
                self.build_done = true;
                self.progress = 100;
                self.build_step = crate::theme::BUILD_STEPS as i32 - 1;
                self.push_log(self.locale.tr("log.buildStarted"), LogKind::Info);
                self.push_log(self.locale.tr("log.buildComplete"), LogKind::Success);
            }
            "settings" => self.aux = Some(Aux::Settings),
            "about" => self.aux = Some(Aux::About),
            "test" => self.aux = Some(Aux::Test),
            _ => {}
        }
    }

    // ===== Derived readouts =====

    pub fn enabled_count(&self) -> usize {
        self.components.iter().filter(|c| c.enabled).count()
    }

    pub fn estimated_mb(&self) -> usize {
        self.enabled_count() * MB_PER_COMPONENT
    }

    pub fn total_count(&self) -> usize {
        COMPONENT_COUNT
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.components.iter().any(|c| c.id == id && c.enabled)
    }

    pub fn matched_preset(&self) -> &'static str {
        for preset in &self.presets {
            let preset_on: HashSet<&str> = preset.ids.iter().copied().collect();
            let current_on: HashSet<&str> = self
                .components
                .iter()
                .filter(|c| c.enabled)
                .map(|c| c.id)
                .collect();
            if preset_on == current_on {
                return preset.id;
            }
        }
        "custom"
    }

    pub fn plan_label(&self) -> String {
        let id = self.matched_preset();
        if id == "custom" {
            self.locale.tr("wizard.planCustomTitle")
        } else {
            self.locale.tr(&format!("wizard.plan_{id}"))
        }
    }

    pub fn can_advance(&self) -> bool {
        match self.step {
            0 => self.wim.is_some(),
            1 => self.enabled_count() > 0,
            2 => !self.output_path.is_empty(),
            _ => false,
        }
    }

    pub fn can_build(&self) -> bool {
        !self.source_folder.is_empty() && self.wim.is_some() && !self.output_path.is_empty()
    }

    /// The wizard state an elevated copy resumes from: exactly what step 3 shows and what
    /// `build_config` reads.
    fn resume_state(&self) -> crate::elevation::Resume {
        crate::elevation::Resume {
            src_folder: self.source_folder.clone(),
            output_path: self.output_path.clone(),
            output_mode: self.mode_key().to_string(),
            boot_index: self.boot_index,
            adk_path: self.adk_path.clone(),
            locale: Some(self.locale.code().to_string()),
            components: self
                .components
                .iter()
                .map(|component| (component.id.to_string(), component.enabled))
                .collect(),
        }
    }

    /// Write the wizard state to the resume file and hand the app to one UAC prompt, then close
    /// this window: the elevated copy restores the same wizard on step 3 and waits for the user
    /// to confirm with another press. A declined prompt or a failed launch leaves this window
    /// where it was and says why in the log.
    fn relaunch_for_build(&mut self, cx: &mut Context<Self>) {
        self.relaunch_pending = true;
        let Some(path) = crate::elevation::resume_path() else {
            self.relaunch_pending = false;
            let message = self.locale.tr("log.adminUnavailable");
            self.push_log(message, LogKind::Error);
            cx.notify();
            return;
        };
        if let Err(error) = crate::elevation::write_resume(&path, &self.resume_state()) {
            self.relaunch_pending = false;
            self.push_log(error, LogKind::Error);
            cx.notify();
            return;
        }
        let required = self.locale.tr("log.adminRequired");
        self.push_log(required, LogKind::Info);
        cx.notify();
        match crate::elevation::relaunch_elevated(&path) {
            Ok(()) => cx.quit(),
            Err(error) => {
                self.relaunch_pending = false;
                let message = self
                    .locale
                    .trf("log.adminDeclined", &[("error", error.as_str())]);
                self.push_log(message, LogKind::Error);
                cx.notify();
            }
        }
    }

    /// Restore the wizard an elevated copy was relaunched with and stop on step 3. The user
    /// confirms the restored source, output and boot index, then presses the build button again;
    /// this path never starts the build automatically. `take_resume` claims and deletes the file,
    /// so a later ordinary start never resumes a stale wizard.
    fn resume_build(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let resume = match crate::elevation::take_resume(&path) {
            Ok(resume) => resume,
            Err(error) => {
                self.push_log(error, LogKind::Error);
                return;
            }
        };
        if let Some(locale) = resume.locale.as_deref().and_then(Locale::from_code) {
            self.locale = locale;
            self.locale_follow_system = false;
        }
        self.output_mode = match resume.output_mode.as_str() {
            "usb" => OutputMode::Usb,
            _ => OutputMode::Iso,
        };
        self.output_path = resume.output_path;
        self.boot_index = resume.boot_index;
        self.adk_path = resume.adk_path;
        for component in self.components.iter_mut() {
            if let Some((_, enabled)) = resume
                .components
                .iter()
                .find(|(id, _)| id.as_str() == component.id)
            {
                component.enabled = *enabled;
            }
        }
        if !resume.src_folder.is_empty() {
            self.source.begin_pick();
            self.finish_source_pick(Some(PathBuf::from(&resume.src_folder)), None, cx);
        }
        self.step = 3;
        let source = self.source_folder.clone();
        let output = self.output_path.clone();
        let boot = self.boot_index.to_string();
        let resumed = self.locale.trf(
            "log.adminResumeDetails",
            &[
                ("source", source.as_str()),
                ("output", output.as_str()),
                ("boot", boot.as_str()),
            ],
        );
        self.push_log(resumed, LogKind::Info);
        if !self.can_build() {
            // The source did not survive the restart (a folder that moved, an image that is no
            // longer attached), so open step 1: a step 3 whose button does nothing explains
            // nothing, and the source screen shows what is missing.
            self.step = 0;
            let missing = self.locale.tr("log.wimFailed");
            self.push_log(missing, LogKind::Error);
        }
    }

    pub fn step_reachable(&self, i: usize) -> bool {
        if self.building {
            return i == self.step;
        }
        i == 0 || self.wim.is_some()
    }

    pub fn build_idle(&self) -> bool {
        !self.building && !self.build_done && self.build_failure.is_none()
    }

    pub fn build_desc(&self) -> String {
        if self.build_done {
            self.locale.tr("wizard.buildDescDone")
        } else if self.building {
            self.locale.tr("wizard.buildDescRunning")
        } else {
            self.locale.tr("wizard.buildDescIdle")
        }
    }

    pub fn build_hint(&self) -> String {
        if self.building {
            // SPEC 6.4 / 8: while the engine runs, the card names the step it is on. The count is
            // the one the grid draws, and the engine sends the same number in `total_steps`.
            build_phase_text(self.locale, self.build_step, crate::theme::BUILD_STEPS)
        } else if self.build_done {
            let path = self.reported_output.as_deref().unwrap_or("");
            self.locale.trf("wizard.doneHint", &[("path", path)])
        } else {
            self.locale.tr("wizard.readyHint")
        }
    }

    pub fn build_action_label(&self) -> String {
        if self.building {
            let p = self.progress.to_string();
            self.locale.trf("wizard.building", &[("progress", &p)])
        } else if self.step == 3 && self.build_done {
            self.locale.tr("wizard.rebuild")
        } else {
            self.locale.tr("wizard.startBuild")
        }
    }

    pub fn cmd_hint(&self) -> String {
        if self.aux.is_some() || self.building {
            return String::new();
        }
        if self.step == 0 && self.wim.is_none() {
            return self.locale.tr("wizard.blockedSource");
        }
        String::new()
    }

    pub fn command_status(&self) -> String {
        if self.building {
            return format!(
                "{} · {}%",
                self.locale.step_name(self.build_step.max(0) as usize),
                self.progress
            );
        }
        if self.aux.is_some() {
            return self.locale.tr("wizard.auxStatus");
        }
        match self.step {
            0 => match self.wim.as_ref() {
                Some(w) => self
                    .locale
                    .trf("wizard.statusSource", &[("version", w.version.as_str())]),
                None => self.locale.tr("wizard.statusNoSource"),
            },
            1 => {
                let plan = self.plan_label();
                let count = self.enabled_count().to_string();
                self.locale.trf(
                    "wizard.statusPlan",
                    &[("plan", plan.as_str()), ("count", count.as_str())],
                )
            }
            2 => {
                if self.output_path.is_empty() {
                    self.locale.tr("wizard.statusNoOutput")
                } else {
                    self.locale
                        .trf("wizard.statusOutput", &[("path", &self.output_path)])
                }
            }
            _ => {
                if self.build_done {
                    self.locale.tr("wizard.buildDone")
                } else if let Some(line) = &self.build_failure {
                    line.clone()
                } else {
                    let count = self.enabled_count().to_string();
                    self.locale
                        .trf("wizard.statusReady", &[("count", count.as_str())])
                }
            }
        }
    }

    pub fn mode_key(&self) -> &'static str {
        match self.output_mode {
            OutputMode::Iso => "iso",
            OutputMode::Usb => "usb",
        }
    }

    pub fn titlebar_folio(&self) -> String {
        if self.aux.is_some() {
            "—".to_string()
        } else {
            format!("{:02} / 04", self.step + 1)
        }
    }

    pub fn titlebar_chapter(&self) -> String {
        match self.aux {
            Some(Aux::Settings) => self.locale.tr("toolbar.settings"),
            Some(Aux::About) => self.locale.tr("toolbar.about"),
            Some(Aux::Test) => self.locale.tr("pages.test.title"),
            None => self.locale.tr([
                "wizard.stepSource",
                "wizard.stepComponents",
                "wizard.stepOutput",
                "wizard.stepBuild",
            ][self.step]),
        }
    }

    // ===== Navigation =====

    pub fn go_step(&mut self, i: usize, cx: &mut Context<Self>) {
        if !self.step_reachable(i) {
            return;
        }
        self.aux = None;
        self.step = i;
        cx.notify();
    }

    pub fn next_step(&mut self, cx: &mut Context<Self>) {
        if !self.can_advance() || self.step >= 3 {
            return;
        }
        self.step += 1;
        cx.notify();
    }

    pub fn prev_step(&mut self, cx: &mut Context<Self>) {
        if self.step > 0 {
            self.step -= 1;
            cx.notify();
        }
    }

    pub fn open_aux(&mut self, view: Aux, cx: &mut Context<Self>) {
        if self.aux == Some(view) {
            self.aux = None;
            self.test_from_settings = false;
        } else {
            self.test_from_settings = false;
            self.aux = Some(view);
        }
        self.locale_open = false;
        cx.notify();
    }

    pub fn open_test(&mut self, cx: &mut Context<Self>) {
        self.test_from_settings = true;
        self.aux = Some(Aux::Test);
        cx.notify();
    }

    pub fn close_aux(&mut self, cx: &mut Context<Self>) {
        if self.aux == Some(Aux::Test) && self.test_from_settings {
            self.aux = Some(Aux::Settings);
        } else {
            self.aux = None;
        }
        self.test_from_settings = false;
        cx.notify();
    }

    /// Primary button on step 3 jumps straight into the build page and starts it.
    pub fn primary_build_action(&mut self, cx: &mut Context<Self>) {
        if self.building || !self.can_build() {
            return;
        }
        if self.step == 2 {
            self.step = 3;
            self.aux = None;
        }
        self.start_build(cx);
    }

    // ===== Catalogue edits =====

    pub fn apply_preset(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(preset) = self.presets.iter().find(|p| p.id == id) else {
            return;
        };
        let on: HashSet<&str> = preset.ids.iter().copied().collect();
        for c in &mut self.components {
            c.enabled = on.contains(c.id);
        }
        cx.notify();
    }

    pub fn toggle_component(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(c) = self.components.iter_mut().find(|c| c.id == id) {
            c.enabled = !c.enabled;
            cx.notify();
        }
    }

    /// Enable/disable every leaf under a category key or a system subgroup key.
    pub fn set_branch_enabled(&mut self, key: &str, enabled: bool, cx: &mut Context<Self>) {
        let is_category = data::CATEGORIES.iter().any(|c| c.key == key);
        for c in &mut self.components {
            let def = COMPONENTS.iter().find(|d| d.id == c.id).unwrap();
            let hit = if is_category {
                def.category == key
            } else {
                data::subgroup_of(def.category, def.id) == Some(key)
            };
            if hit {
                c.enabled = enabled;
            }
        }
        cx.notify();
    }

    pub fn set_all_filtered(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let query = self.search.trim().to_lowercase();
        let ids: Vec<&'static str> = self
            .components
            .iter()
            .filter(|c| self.matches(c.id, &query))
            .map(|c| c.id)
            .collect();
        for c in &mut self.components {
            if ids.contains(&c.id) {
                c.enabled = enabled;
            }
        }
        cx.notify();
    }

    pub fn matches(&self, id: &str, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        id.to_lowercase().contains(query)
            || self.locale.comp_name(id).to_lowercase().contains(query)
            || self.locale.comp_desc(id).to_lowercase().contains(query)
    }

    pub fn branch_state(&self, key: &str) -> (usize, usize) {
        let is_category = data::CATEGORIES.iter().any(|c| c.key == key);
        let mut on = 0;
        let mut total = 0;
        for c in &self.components {
            let def = COMPONENTS.iter().find(|d| d.id == c.id).unwrap();
            let hit = if is_category {
                def.category == key
            } else {
                data::subgroup_of(def.category, def.id) == Some(key)
            };
            if hit {
                total += 1;
                if c.enabled {
                    on += 1;
                }
            }
        }
        (on, total)
    }

    pub fn is_branch_open(&self, key: &str) -> bool {
        !self.search.trim().is_empty() || self.expanded.contains(key)
    }

    pub fn toggle_branch(&mut self, key: &'static str, cx: &mut Context<Self>) {
        if !self.expanded.remove(key) {
            self.expanded.insert(key);
        }
        cx.notify();
    }

    pub fn expand_all(&mut self, cx: &mut Context<Self>) {
        self.expanded = data::CATEGORIES
            .iter()
            .map(|c| c.key)
            .chain(data::SUBGROUP_ORDER.iter().copied())
            .collect();
        cx.notify();
    }

    pub fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.expanded.clear();
        cx.notify();
    }

    pub fn select_component(&mut self, id: &'static str, cx: &mut Context<Self>) {
        self.selected = Some(id);
        cx.notify();
    }

    // ===== Source selection =====

    /// Opens the folder dialog. The state moves to `Picking` before the dialog is shown, so
    /// a second click cannot stack a second dialog; the answer arrives asynchronously.
    pub fn pick_source_folder(&mut self, cx: &mut Context<Self>) {
        if !self.source.begin_pick() {
            return;
        }
        self.sync_source_snapshot();
        cx.notify();
        let prompt: SharedString = self.locale.tr("pages.source.title").into();
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            // SPEC 6.1: an `.iso` file, an attached drive root, or an unpacked media folder are
            // all valid answers; the dialog has to offer files as well as directories.
            files: true,
            directories: true,
            multiple: false,
            prompt: Some(prompt),
        });
        cx.spawn(async move |this, cx| {
            let choice = match receiver.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                // Dismissed, failed, or the channel closed: the source stays as it was.
                _ => None,
            };
            // Attaching an image starts an elevated PowerShell child and takes seconds, so it
            // runs off the UI thread; the window keeps painting while it happens.
            let mounted = match choice.as_deref() {
                Some(path) if crate::iso::is_iso(path) => {
                    let iso = path.to_path_buf();
                    let task = cx
                        .background_executor()
                        .spawn(async move { crate::iso::mount(&iso) });
                    Some(task.await)
                }
                _ => None,
            };
            this.update(cx, |app, cx| {
                app.finish_source_pick(choice, mounted, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The dialog closed: `None` is a dismissal, `Some(path)` is probed as a media root once a
    /// root exists. `mounted` carries the result of attaching an `.iso` off the UI thread;
    /// `None` means the path was a folder. Probing leaves the source ready (found) or in the
    /// error notice (missing, with reason). `cx` lets the replaced image's silent detach report
    /// back into `detach_pending` without holding up the switch.
    fn finish_source_pick(
        &mut self,
        choice: Option<PathBuf>,
        mounted: Option<Result<PathBuf, crate::iso::MountError>>,
        cx: &mut Context<Self>,
    ) {
        if !self.source.is_picking() {
            return;
        }
        let Some(chosen) = choice else {
            self.source.finish_pick(None);
            self.sync_source_snapshot();
            return;
        };
        let root = match mounted {
            Some(Ok(root)) => {
                // Re-picking the same file must not detach what was just reused.
                if self.mounted_iso.as_deref() != Some(chosen.as_path()) {
                    self.release_mounted_iso(cx);
                }
                self.mounted_iso = Some(chosen.clone());
                root
            }
            Some(Err(error)) => {
                // Each failure carries its own truth, so the notice names it: a declined consent
                // prompt, an image Windows attached but never lettered, or a Windows failure
                // whose own wording goes to the log.
                let missing = source_missing_for_mount(&error);
                self.source.finish_pick_failed(chosen.clone(), missing);
                self.sync_source_snapshot();
                let text = format!("{}: {error}", self.locale.tr(missing.notice_key()));
                self.push_log(text, LogKind::Error);
                return;
            }
            // A folder (or a drive root) replaces any image this session attached.
            None => {
                self.release_mounted_iso(cx);
                chosen
            }
        };
        self.source.finish_pick(Some(root));
        self.sync_source_snapshot();
        match self.source.state() {
            SourceState::Ready(SourceReady {
                probe: SourceProbe::Found { image, .. },
                ..
            }) => {
                if self.output_path.is_empty() && !self.source_folder.is_empty() {
                    let trimmed = self.source_folder.trim_end_matches(['\\', '/']);
                    self.output_path = format!("{trimmed}\\BanaPE_Out");
                }
                let text = format!(
                    "{} ({})",
                    self.locale.tr("log.wimDetected"),
                    image.display()
                );
                self.push_log(text, LogKind::Success);
            }
            SourceState::Ready(SourceReady {
                probe: SourceProbe::Missing(_),
                ..
            }) => {
                let text = format!(
                    "{}: {}",
                    self.locale.tr("log.wimFailed"),
                    self.source_notice()
                );
                self.push_log(text, LogKind::Error);
            }
            _ => {}
        }
    }

    /// Detaches the image this session attached, if any. Called when the source is replaced,
    /// so an old ISO never keeps a drive letter behind. Detaching costs a PowerShell start, so
    /// it happens off the UI thread, and the switch does not wait for it: the outcome only
    /// flips `detach_pending`, which step 1 renders as `wizard.sourceDetachPending`. Both this
    /// path and `Drop` detach silently (`Elevation::Silent`): neither raises a UAC prompt, and
    /// a refusal leaves the image attached.
    fn release_mounted_iso(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.mounted_iso.take() {
            cx.spawn(async move |this, cx| {
                let outcome = cx
                    .background_executor()
                    .spawn(async move { crate::iso::unmount(&path, crate::iso::Elevation::Silent) })
                    .await;
                this.update(cx, |app, cx| {
                    record_detach(&mut app.detach_pending, &outcome);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// Step-1 warning text for an image that stayed attached after a source change, or `None`
    /// when nothing is pending or the locale does not ship `wizard.sourceDetachPending` yet.
    pub fn detach_notice(&self) -> Option<String> {
        detach_pending_text(self.locale, self.detach_pending)
    }

    /// Notice text for the step-1 error card: names the file(s) the chosen folder lacks.
    /// `view.rs` renders this whenever `wim_error` is set.
    pub fn source_notice(&self) -> String {
        let key = match self.source.state() {
            SourceState::Ready(SourceReady {
                probe: SourceProbe::Missing(reason),
                ..
            }) => reason.notice_key(),
            _ => "wizard.sourceMissing",
        };
        self.locale.tr(key)
    }

    /// Copies the machine's snapshot into the fields `view.rs` reads. Every transition ends
    /// here, so the view can never show a source the machine no longer holds.
    fn sync_source_snapshot(&mut self) {
        let snapshot = self.source.snapshot();
        self.source_folder = snapshot.folder;
        self.wim = snapshot.wim;
        self.wim_error = snapshot.wim_error;
    }

    pub fn pick_output_folder(&mut self, cx: &mut Context<Self>) {
        let title = self.locale.tr("wizard.path");
        if let Some(path) = rfd::FileDialog::new().set_title(title).pick_folder() {
            self.output_path = path.to_string_lossy().to_string();
            cx.notify();
        }
    }

    pub fn pick_adk_folder(&mut self, cx: &mut Context<Self>) {
        let title = self.locale.tr("pages.source.adkTitle");
        if let Some(path) = rfd::FileDialog::new().set_title(title).pick_folder() {
            self.adk_path = path.to_string_lossy().to_string();
            cx.notify();
        }
    }

    // ===== Logging =====

    pub fn push_log(&mut self, text: String, kind: LogKind) {
        self.logs.push(LogEntry {
            time: now_hms(),
            text,
            kind,
        });
    }

    pub fn copy_log(&mut self, cx: &mut Context<Self>) {
        let text = self
            .logs
            .iter()
            .map(|l| format!("{} {}", l.time, l.text))
            .collect::<Vec<_>>()
            .join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let msg = self.locale.tr("log.logsCopied");
        self.push_log(msg, LogKind::Success);
        cx.notify();
    }

    pub fn clear_log(&mut self, cx: &mut Context<Self>) {
        self.logs.clear();
        cx.notify();
    }

    /// Keyboard review on the focused build log body (up/down/page/home/end).
    pub fn scroll_build_log_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        if ev.keystroke.modifiers.modified() {
            return;
        }
        match ev.keystroke.key.as_str() {
            "up" => self.scroll_build_log_by(42.0, cx),
            "down" => self.scroll_build_log_by(-42.0, cx),
            "pageup" => self.scroll_build_log_by(160.0, cx),
            "pagedown" => self.scroll_build_log_by(-160.0, cx),
            "home" => {
                let offset = self.build_log_scroll.offset();
                self.build_log_scroll.set_offset(point(offset.x, px(0.)));
                cx.notify();
            }
            "end" => {
                self.build_log_scroll.scroll_to_bottom();
                cx.notify();
            }
            _ => {}
        }
    }

    fn scroll_build_log_by(&mut self, delta_y: f32, cx: &mut Context<Self>) {
        let offset = self.build_log_scroll.offset();
        let max = self.build_log_scroll.max_offset();
        let next_y = (offset.y + px(delta_y)).clamp(-max.y, px(0.));
        self.build_log_scroll.set_offset(point(offset.x, next_y));
        cx.notify();
    }

    // ===== Build (simulated until the engine bridge lands) =====

    pub fn start_build(&mut self, cx: &mut Context<Self>) {
        if !self.can_build() || self.building {
            return;
        }
        // Mounting the image and loading its registry hives need an administrator token, and the
        // engine refuses such a command before spawning it. An ordinary session therefore
        // relaunches elevated instead of failing inside step 3 (`elevation.rs`).
        match crate::elevation::build_gate(banape_core::api::is_elevated(), self.relaunch_pending) {
            crate::elevation::BuildGate::Run => {}
            crate::elevation::BuildGate::Ignore => return,
            crate::elevation::BuildGate::Relaunch => {
                self.relaunch_for_build(cx);
                return;
            }
        }
        self.building = true;
        self.build_done = false;
        self.progress = 0;
        // No step is active until the engine's first `BuildStep` event arrives.
        self.build_step = -1;
        self.build_snapshot = BuildSnapshot::new();
        self.reported_output = None;
        self.build_failure = None;
        self.build_log_focus_pending = false;
        self.build_log_scroll = ScrollHandle::new();
        self.logs.clear();
        let started = self.locale.tr("log.buildStarted");
        self.push_log(started, LogKind::Info);
        let src = self
            .locale
            .trf("log.sourceInfo", &[("path", &self.source_folder)]);
        self.push_log(src, LogKind::Info);
        let count = self.enabled_count().to_string();
        let comp = self
            .locale
            .trf("log.componentInfo", &[("count", count.as_str())]);
        self.push_log(comp, LogKind::Info);
        let mode = self.locale.tr(&format!("wizard.mode_{}", self.mode_key()));
        let target = self.locale.trf(
            "log.targetInfo",
            &[("drive", &self.output_path), ("type", mode.as_str())],
        );
        self.push_log(target, LogKind::Info);
        cx.notify();

        // Real engine: `build_start` spawns on the core runtime and pushes `CoreEvent`s
        // into `core_events`; the pump drains them on the UI thread and repaints.
        let config = self.build_config();
        let sink = self.core_events.sink();
        match banape_core::api::build_start(config, sink) {
            Ok(()) => {}
            Err(message) => {
                self.building = false;
                self.build_step = -1;
                self.push_log(message, LogKind::Error);
            }
        }
        cx.notify();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let running = match this.update(cx, |app, cx| {
                    app.drain_core_events();
                    cx.notify();
                    app.building
                }) {
                    Ok(running) => running,
                    Err(_) => break,
                };
                if !running {
                    break;
                }
            }
        })
        .detach();
    }

    /// Map the UI state onto `banape_core::engine::config::AppConfig`.
    fn build_config(&self) -> banape_core::engine::config::AppConfig {
        let mut components = serde_json::Map::new();
        for c in &self.components {
            components.insert(c.id.to_string(), serde_json::Value::Bool(c.enabled));
        }
        let mut options = serde_json::Map::new();
        options.insert(
            "output_mode".to_string(),
            serde_json::Value::String(self.mode_key().to_string()),
        );
        options.insert(
            "preset".to_string(),
            serde_json::Value::String(self.matched_preset().to_string()),
        );
        banape_core::engine::config::AppConfig {
            src_folder: self.source_folder.clone(),
            boot_index: self.boot_index,
            adk_path: self.adk_path.clone(),
            components,
            options,
            output_dir: self.output_path.clone(),
            locale: Some(self.locale.code().to_string()),
        }
    }

    /// Fold engine events into the build screen state; runs on the UI thread only.
    ///
    /// The queue is folded by `banape_core::session::BuildSnapshot`, so `status`, `percent`
    /// and `step_index` stay the engine's own values (SPEC 6.4): while step k runs the ring
    /// shows the completed-weight sum the engine emitted (the cumulative start of step k);
    /// step 6, applying patches, interpolates 18 -> 78 by patch ordinal inside the engine.
    /// The screen never derives a percentage from the step index and never adds animation.
    pub fn drain_core_events(&mut self) {
        let events = self.core_events.drain();
        if events.is_empty() {
            return;
        }
        let mut saw_failure = false;
        for event in &events {
            match event {
                // The engine already writes `[Step N/11] <name>` as a log line, so the cursor
                // moves without the UI adding a second numbered line of its own.
                CoreEvent::BuildStep { .. } => {}
                CoreEvent::BuildProgress {
                    message: Some(message),
                    ..
                } => {
                    self.push_log(message.clone(), LogKind::Info);
                }
                CoreEvent::BuildLog { text, level, .. } => {
                    let kind = match level.as_str() {
                        "error" => LogKind::Error,
                        "success" => LogKind::Success,
                        _ => LogKind::Info,
                    };
                    self.push_log(text.clone(), kind);
                    // Bottom-bar conclusion: the last engine error event's first line, with the
                    // `[FAILED]` prefix stripped. Later error events overwrite earlier ones.
                    if level == "error" {
                        let conclusion = failure_conclusion(text);
                        if !conclusion.is_empty() {
                            self.build_failure = Some(conclusion);
                            saw_failure = true;
                        }
                    }
                }
                CoreEvent::BuildError { message } => {
                    self.push_log(message.clone(), LogKind::Error);
                    // Fallback only when no error log line was seen; `Cancelled` is not a failure.
                    if self.build_failure.is_none() && message != "Cancelled" {
                        let conclusion = failure_conclusion(message);
                        if !conclusion.is_empty() {
                            self.build_failure = Some(conclusion);
                            saw_failure = true;
                        }
                    }
                }
                _ => {}
            }
        }
        if saw_failure {
            // SPEC 6.4: the log body jumps to its bottom on failure so `[FAILED]` and its
            // continuation lines are visible, and the next render hands it keyboard focus.
            self.build_log_scroll.scroll_to_bottom();
            self.build_log_focus_pending = true;
        }
        self.build_snapshot.apply_all(&events);
        self.sync_build_view();
    }

    /// Copies the engine snapshot into the fields the build screen renders.
    fn sync_build_view(&mut self) {
        let view = project_build(&self.build_snapshot);
        self.building = view.building;
        self.build_done = view.done;
        self.progress = view.percent;
        self.build_step = view.step;
        // Only the path the engine reported back may be shown as the saved artifact.
        self.reported_output = self.build_snapshot.output.clone();
    }
    // ===== Self-test panel =====

    pub fn run_tests(&mut self, cx: &mut Context<Self>) {
        if self.test_running {
            return;
        }
        self.aux = Some(Aux::Test);
        self.test_logs.clear();
        self.test_running = true;
        self.test_logs.push(LogEntry {
            time: now_hms(),
            text: "Automated test runner is not connected to the Rust engine in this build."
                .to_string(),
            kind: LogKind::Error,
        });
        self.test_running = false;
        cx.notify();
    }
}

/// The build-screen values, derived from the engine snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildView {
    /// A run is in flight (`starting` or `running`).
    pub building: bool,
    /// The last run ended with `BuildComplete { success: true }`.
    pub done: bool,
    /// `BuildProgress.percent` as the engine sent it, capped at 100.
    pub percent: u32,
    /// Zero-based index of the active step; `-1` before the first `BuildStep` arrives.
    pub step: i32,
}

/// Bottom-bar conclusion from one engine error payload: its first line, with a leading
/// `[FAILED]` prefix removed and surrounding whitespace trimmed.
///
/// Keeping this pure makes the "last error, first line, prefix stripped" rule testable without
/// a running build; the view only prints what this returns.
pub fn failure_conclusion(text: &str) -> String {
    let first = text.lines().next().unwrap_or("");
    let body = first.trim_start().strip_prefix("[FAILED]").unwrap_or(first);
    body.trim().to_string()
}

/// Project the engine snapshot onto the fields the build screen renders (SPEC 6.4).
///
/// `percent` passes through untouched: the engine sends the completed-weight sum of the
/// running step (cumulative start 0 / 2 / 5 / 15 / 16 / 18 / 78 / 80 / 81 / 91 / 96), and
/// only step 6 interpolates 18 -> 78 by patch ordinal. A `BuildStep` without a progress
/// event moves the active tile and leaves the ring where it was; completion is reported by
/// `status == "complete"`, not by moving the cursor to a virtual last step.
pub fn project_build(snapshot: &BuildSnapshot) -> BuildView {
    BuildView {
        building: matches!(snapshot.status.as_str(), "starting" | "running"),
        done: snapshot.status == "complete" && snapshot.success,
        percent: snapshot.percent.min(100),
        step: snapshot.step_index.map_or(-1, |index| index as i32),
    }
}

fn now_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

/// Handle typed characters for the minimal in-app search field.
pub fn apply_search_key(app: &mut BanaPe, ev: &KeyDownEvent, cx: &mut Context<BanaPe>) {
    let key = ev.keystroke.key.as_str();
    match key {
        "backspace" => {
            app.search.pop();
        }
        "escape" => {
            app.search.clear();
        }
        _ => {
            if let Some(ch) = ev.keystroke.key_char.as_ref()
                && !ev.keystroke.modifiers.control
                && !ev.keystroke.modifiers.platform
            {
                app.search.push_str(ch);
            }
        }
    }
    cx.notify();
}

impl BanaPe {
    /// Screen headline for the active locale. Korean titles otherwise break inside a
    /// word (the text pipeline treats every Hangul syllable as a break opportunity), so
    /// the last space becomes a hard line break: `기능 세트 / 선택` instead of `… 선 / 택`.
    pub fn headline(&self, key: &str) -> gpui::SharedString {
        let text = self.locale.tr(key).to_string();
        if self.locale.code() == "ko"
            && let Some(idx) = text.rfind(' ')
        {
            let (head, tail) = text.split_at(idx);
            return format!("{head}\n{}", tail.trim_start()).into();
        }
        text.into()
    }
}
impl BanaPe {
    /// Label of the language pill: always the resolved language (SPEC 4.6 — the pill shows
    /// 简体中文 even while following the OS, never the words "follow system").
    pub fn locale_label(&self) -> String {
        self.locale.native_name().to_string()
    }

    /// Follow the OS language again: clear `language` in prefs.json and re-resolve.
    pub fn follow_system_locale(&mut self) {
        self.locale = Locale::resolve(None);
        self.locale_follow_system = true;
        self.persist_locale(None);
    }

    /// Pin a concrete language: remember it in prefs.json, so the choice survives restarts.
    pub fn pin_locale(&mut self, loc: Locale) {
        self.locale = loc;
        self.locale_follow_system = false;
        self.persist_locale(Some(loc.code().to_string()));
    }

    /// Write the `language` preference: `Some(tag)` pins it, `None` stores `null` so the
    /// next launch follows the system again (M6).
    fn persist_locale(&self, value: Option<String>) {
        // A failed save must not break the switch; the next launch just falls back to the OS.
        let _ = banape_core::prefs::save_language(value.as_deref());
    }

    /// Row index of the current language choice in the menu (0 = follow system).
    pub fn locale_current_row(&self) -> usize {
        if self.locale_follow_system {
            0
        } else {
            LOCALE_MENU_ORDER
                .iter()
                .position(|loc| *loc == self.locale)
                .map(|index| index + 1)
                .unwrap_or(1)
        }
    }

    /// Opens the menu on the current language and moves keyboard focus into that row.
    pub fn open_locale_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.locale_open = true;
        self.locale_highlight = self.locale_current_row();
        if let Some(handle) = self.locale_row_focus.get(self.locale_highlight) {
            window.focus(handle, cx);
        }
        cx.notify();
    }

    /// Closes the menu without moving focus (outside click keeps the clicked control's focus).
    pub fn dismiss_locale_menu(&mut self, cx: &mut Context<Self>) {
        self.locale_open = false;
        self.locale_press_opened = false;
        cx.notify();
    }

    /// Closes the menu and returns focus to the language pill (Esc and selection).
    pub fn close_locale_menu_to_pill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.locale_open = false;
        self.locale_press_opened = false;
        window.focus(&self.locale_pill_focus, cx);
        cx.notify();
    }

    /// Chooses one menu row: 0 follows the system, 1..=5 pin a language. Shared by pointer
    /// `on_click` and keyboard Enter/Space so both paths run the same handler.
    pub fn choose_locale_row(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        if row == 0 {
            self.follow_system_locale();
        } else if let Some(loc) = LOCALE_MENU_ORDER.get(row - 1) {
            self.pin_locale(*loc);
        }
        self.close_locale_menu_to_pill(window, cx);
    }

    /// Closed-pill Up/Down: switch to the adjacent language immediately without opening.
    fn cycle_locale_closed(&mut self, delta: isize) {
        let count = LOCALE_MENU_ORDER.len() as isize;
        let current = LOCALE_MENU_ORDER
            .iter()
            .position(|loc| *loc == self.locale)
            .unwrap_or(0) as isize;
        let next = (current + delta).rem_euclid(count) as usize;
        let loc = LOCALE_MENU_ORDER[next];
        self.pin_locale(loc);
    }

    /// Moves the menu highlight and keyboard focus together.
    fn move_locale_highlight(&mut self, next: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.locale_highlight = next.min(LOCALE_MENU_ROWS - 1);
        if let Some(handle) = self.locale_row_focus.get(self.locale_highlight) {
            window.focus(handle, cx);
        }
        cx.notify();
    }

    /// Handles one key press for the closed pill or the open menu. Returns true when the key was
    /// consumed; Tab closes first and returns false so normal focus traversal continues.
    pub fn handle_locale_menu_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let modifiers = ev.keystroke.modifiers;
        let action = locale_menu_action(
            self.locale_open,
            self.locale_highlight,
            ev.keystroke.key.as_str(),
            modifiers.alt,
            modifiers.shift,
            modifiers.modified(),
        );
        match action {
            LocaleMenuAction::Ignore => false,
            LocaleMenuAction::Open => {
                self.locale_press_opened = false;
                self.open_locale_menu(window, cx);
                true
            }
            LocaleMenuAction::Cycle(delta) => {
                self.cycle_locale_closed(delta);
                cx.notify();
                true
            }
            LocaleMenuAction::Move(next) => {
                self.move_locale_highlight(next, window, cx);
                true
            }
            LocaleMenuAction::Choose(row) => {
                self.choose_locale_row(row, window, cx);
                true
            }
            LocaleMenuAction::CloseAndFocusPill => {
                self.close_locale_menu_to_pill(window, cx);
                true
            }
            LocaleMenuAction::CloseAndPassTab => {
                // Close onto the pill first: the row that owned focus is about to disappear, so
                // normal Tab traversal must start from a control that still exists.
                self.locale_open = false;
                self.locale_press_opened = false;
                window.focus(&self.locale_pill_focus, cx);
                cx.notify();
                false
            }
        }
    }

    /// Serif family for the active locale: `ko` needs the KR subset, the other four
    /// languages use the SC subset (SPEC 3.2 groups the families by language).
    pub fn serif_family(&self) -> &'static str {
        crate::theme::serif_family(self.locale.code())
    }

    /// Sans family for the active locale, same grouping as `serif_family`.
    pub fn sans_family(&self) -> &'static str {
        crate::theme::sans_family(self.locale.code())
    }
}

impl Drop for BanaPe {
    /// Closing the window detaches an image this session attached, silently: an exit action
    /// never raises a UAC prompt. A refused detach leaves the drive attached and is warned
    /// about in `iso::unmount`; there is no UI left to show it.
    fn drop(&mut self) {
        if let Some(path) = self.mounted_iso.take() {
            let _ = crate::iso::unmount(&path, crate::iso::Elevation::Silent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    // `gpui::*` re-exports an attribute macro named `test`; naming the standard one keeps
    // these plain synchronous unit tests on the built-in `#[test]`.
    use std::prelude::v1::test;

    /// Scratch directory: `A:\tmp` by default (overridable with `BANAPE_TEST_TMP`), never the
    /// system temp directory on C:. The guard owns the directory and removes it on drop; the
    /// directory name carries the process id so concurrent test runners cannot delete each
    /// other's scratch directories.
    struct Scratch(PathBuf);

    impl Scratch {
        fn in_base(base: &Path, tag: &str, pid: u32) -> Self {
            let dir = base.join(format!("banape-app-{tag}-{pid}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap_or_else(|error| {
                panic!(
                    "cannot create test scratch folder {}: {error}",
                    dir.display()
                )
            });
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl std::ops::Deref for Scratch {
        type Target = Path;

        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl AsRef<Path> for Scratch {
        fn as_ref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn prepare_scratch_root(base: &Path) -> Result<(), String> {
        std::fs::create_dir_all(base).map_err(|error| {
            format!(
                "cannot create the test scratch root {}: {error}; point BANAPE_TEST_TMP at a writable folder when the work drive is absent (never fall back to the C: drive)",
                base.display()
            )
        })
    }

    fn scratch(tag: &str) -> Scratch {
        let base = std::env::var_os("BANAPE_TEST_TMP")
            .map(PathBuf::from)
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| PathBuf::from(r"A:\tmp"));
        prepare_scratch_root(&base).unwrap_or_else(|reason| panic!("{reason}"));
        Scratch::in_base(&base, tag, std::process::id())
    }

    /// Premise: a file occupies the path chosen as the test scratch root, so it cannot be
    /// created as a directory.
    /// Expect: `prepare_scratch_root` reports the path and a `BANAPE_TEST_TMP` remedy; it never
    /// falls back to the system temp directory on C:.
    /// Failure means a missing scratch drive turns into silent C: writes or an unexplained panic.
    #[test]
    fn a_test_scratch_root_that_cannot_be_created_fails_with_a_reason() {
        let holder = scratch("root-reason");
        let blocker = holder.join("not-a-directory");
        std::fs::write(&blocker, b"blocker").unwrap();
        let error = prepare_scratch_root(&blocker).expect_err("a file must block the root");
        assert!(error.contains(&blocker.display().to_string()), "{error}");
        assert!(error.contains("BANAPE_TEST_TMP"), "{error}");
        assert!(error.contains("never fall back to the C: drive"), "{error}");
    }

    /// A folder shaped like media: `<dir>\sources\` holding whichever WIMs are asked for.
    /// `stub` content is not a real WIM, which is fine: presence is what the probe checks.
    fn media(tag: &str, install: bool, boot: bool) -> Scratch {
        let dir = scratch(tag);
        let sources = dir.join("sources");
        std::fs::create_dir_all(&sources).unwrap();
        if install {
            std::fs::write(sources.join("install.wim"), b"stub").unwrap();
        }
        if boot {
            std::fs::write(sources.join("boot.wim"), b"stub").unwrap();
        }
        dir
    }

    /// Premise: two test processes with different pids create the same scratch tag under one
    /// base directory.
    /// Expect: their directory names differ by pid, dropping one guard removes only its own
    /// directory, and dropping the second removes the other.
    /// Failure means concurrent test runs can collide on scratch or delete each other's files.
    #[test]
    fn scratch_directories_keep_pids_separate_and_clean_up_on_drop() {
        let base = scratch("guard-base");
        let pid = std::process::id();
        let other_pid = pid.wrapping_add(1);
        let first = Scratch::in_base(base.path(), "shared", pid);
        let second = Scratch::in_base(base.path(), "shared", other_pid);
        assert_ne!(first.path(), second.path());
        assert!(first.path().is_dir());
        assert!(second.path().is_dir());

        drop(first);
        assert!(!base.join(format!("banape-app-shared-{pid}")).exists());
        assert!(second.path().is_dir());

        drop(second);
        assert!(!base.join(format!("banape-app-shared-{other_pid}")).exists());
    }

    /// Minimal WIM: 208-byte `MSWIM` header pointing at a verbatim UTF-16LE XML resource
    /// that lists two images (PE + Setup), the retail `boot.wim` shape.
    fn write_boot_wim(path: &Path) {
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-16\"?><WIM>\
                   <IMAGE INDEX=\"1\"><NAME>Microsoft Windows PE (x64)</NAME><ARCH>0x9</ARCH>\
                   <LANGUAGE>en-US</LANGUAGE><VERSION><BUILD>26100</BUILD></VERSION></IMAGE>\
                   <IMAGE INDEX=\"2\"><NAME>Microsoft Windows Setup (x64)</NAME><ARCH>0x9</ARCH>\
                   <LANGUAGE>en-US</LANGUAGE><VERSION><BUILD>26100</BUILD></VERSION></IMAGE>\
                   </WIM>";
        let xml_bytes: Vec<u8> = xml
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        let mut header = vec![0u8; 208];
        header[0..8].copy_from_slice(b"MSWIM\0\0\0");
        header[12..16].copy_from_slice(&0x010D00u32.to_le_bytes());
        header[44..48].copy_from_slice(&2u32.to_le_bytes());
        let entry = &mut header[72..96];
        entry[0..8].copy_from_slice(&(xml_bytes.len() as u64).to_le_bytes());
        entry[8..16].copy_from_slice(&208u64.to_le_bytes());
        entry[16..24].copy_from_slice(&(xml_bytes.len() as u64).to_le_bytes());
        let mut file = std::fs::File::create(path).unwrap();
        file.write_all(&header).unwrap();
        file.write_all(&xml_bytes).unwrap();
    }

    fn status(status: &str) -> CoreEvent {
        CoreEvent::BuildStatus {
            status: status.to_string(),
            timestamp: String::new(),
        }
    }

    fn step(index: usize) -> CoreEvent {
        CoreEvent::BuildStep {
            index,
            name: format!("step {index}"),
            desc: String::new(),
            timestamp: String::new(),
        }
    }

    fn progress(percent: u32, step_index: Option<usize>) -> CoreEvent {
        CoreEvent::BuildProgress {
            percent,
            step_index,
            total_steps: Some(11),
            message: None,
            detail: None,
        }
    }

    /// Fold events the way `drain_core_events` does and project them for the build screen.
    fn fold(events: &[CoreEvent]) -> BuildView {
        let mut snapshot = BuildSnapshot::new();
        snapshot.apply_all(events);
        project_build(&snapshot)
    }

    // ===== Step 1: source state machine =====

    /// Premise: a fresh machine has neither a folder nor an error.
    /// Expect: Empty state, empty snapshot, and an idle build view (no step, 0 %).
    /// Failure means the first frame would render a source nobody chose.
    #[test]
    fn a_fresh_machine_is_empty_and_clears_its_snapshot() {
        let machine = SourceMachine::new();
        assert_eq!(*machine.state(), SourceState::Empty);
        assert_eq!(machine.snapshot(), SourceSnapshot::default());
        let idle = project_build(&BuildSnapshot::new());
        assert_eq!(
            idle,
            BuildView {
                building: false,
                done: false,
                percent: 0,
                step: -1
            }
        );
    }

    /// Premise: a media root holds both `sources\install.wim` and `sources\boot.wim`, plus a
    /// stray `install.wim` in the root.
    /// Expect: the `sources\` copy is the one reported; the root-level decoy is ignored.
    /// Failure means the probe could pick a file the engine never reads (`builder.rs` joins
    /// `sources\` under the chosen folder).
    #[test]
    fn find_install_wim_reads_the_sources_subfolder_only() {
        let root = media("prefer", true, true);
        std::fs::write(root.join("install.wim"), b"decoy").unwrap();
        assert_eq!(
            find_install_wim(&root),
            Ok(root.join("sources").join("install.wim"))
        );
    }

    /// Premise: the user picked the `sources` folder itself instead of the media root above it.
    /// Expect: rejected as `MissingBoth`, because the engine joins `sources\` under whatever
    /// folder is chosen and would look for `sources\sources\boot.wim`.
    /// Failure means step 1 would show "source ready" and the build would fail at step 2.
    #[test]
    fn a_sources_folder_picked_directly_is_not_a_usable_root() {
        let root = media("direct", true, true);
        let sources = root.join("sources");
        assert_eq!(find_install_wim(&sources), Err(SourceMissing::MissingBoth));
        assert_eq!(
            probe_folder(sources).probe,
            SourceProbe::Missing(SourceMissing::MissingBoth)
        );
    }

    /// Premise: a media root with `sources\boot.wim` but no `sources\install.wim`.
    /// Expect: `NoInstallImage`, naming install.wim.
    /// Failure means the ready card would appear for a folder the wizard says is incomplete.
    #[test]
    fn find_install_wim_reports_a_folder_without_an_image() {
        let root = media("noimage", false, true);
        assert_eq!(find_install_wim(&root), Err(SourceMissing::NoInstallImage));
        assert_eq!(
            SourceMissing::NoInstallImage.notice_key(),
            "wizard.sourceMissing"
        );
    }

    /// Premise: a media root with `sources\install.wim` but no `sources\boot.wim`; the engine
    /// returns `boot.wim not found` at step 2 for exactly this folder.
    /// Expect: step 1 fails with `NoBootImage`, whose own copy names boot.wim.
    /// Failure means the user sees "source ready" and only learns at step 2 that boot.wim is
    /// missing.
    #[test]
    fn a_folder_without_boot_wim_is_reported_with_its_own_reason() {
        let root = media("noboot", true, false);
        assert_eq!(
            probe_folder(root.to_path_buf()).probe,
            SourceProbe::Missing(SourceMissing::NoBootImage)
        );
        assert_eq!(
            SourceMissing::NoBootImage.notice_key(),
            "wizard.sourceMissingBoot"
        );
    }

    /// Premise: a folder with an empty `sources\` (an ISO root that was never extracted).
    /// Expect: `MissingBoth`, whose copy names both files.
    /// Failure means only one of the two missing files would be named.
    #[test]
    fn a_folder_without_either_wim_is_reported_as_missing_both() {
        let root = media("neither", false, false);
        assert_eq!(
            probe_folder(root.to_path_buf()).probe,
            SourceProbe::Missing(SourceMissing::MissingBoth)
        );
        assert_eq!(
            SourceMissing::MissingBoth.notice_key(),
            "wizard.sourceMissingBoth"
        );
    }

    /// Premise: every `SourceMissing` variant, in every shipped locale.
    /// Expect: each notice key resolves to real copy (a missing key falls back to the key
    /// itself) and the copy for the two file reasons is distinct.
    /// Failure means the error card would print a raw key like `wizard.sourceMissingBoot`.
    #[test]
    fn every_notice_key_resolves_in_every_locale() {
        let reasons = [
            SourceMissing::NotAFolder,
            SourceMissing::NoInstallImage,
            SourceMissing::NoBootImage,
            SourceMissing::MissingBoth,
            SourceMissing::MountFailed,
            SourceMissing::MountCancelled,
            SourceMissing::MountNoLetter,
        ];
        for reason in reasons {
            let key = reason.notice_key();
            for locale in crate::i18n::Locale::ALL {
                let text = locale.tr(key);
                assert_ne!(text, key, "{key} missing for {}", locale.code());
            }
        }
        assert_ne!(
            crate::i18n::Locale::En.tr(SourceMissing::NoBootImage.notice_key()),
            crate::i18n::Locale::En.tr(SourceMissing::NoInstallImage.notice_key())
        );
    }

    /// Premise: the user declines the Windows administrator prompt, so `iso::mount` returns
    /// `MountError::Cancelled`.
    /// Expect: step 1 maps it to `SourceMissing::MountCancelled`, whose notice key is
    /// `wizard.sourceMountCancelled` and whose English copy names the declined prompt rather than
    /// a generic mount failure.
    /// Failure means clicking No on UAC shows "The ISO could not be mounted" instead of the
    /// cancelled notice.
    #[test]
    fn a_cancelled_mount_shows_the_cancelled_notice() {
        let missing = source_missing_for_mount(&crate::iso::MountError::Cancelled);
        assert_eq!(missing, SourceMissing::MountCancelled);
        assert_eq!(missing.notice_key(), "wizard.sourceMountCancelled");
        let text = crate::i18n::Locale::En.tr(missing.notice_key());
        assert!(
            text.contains("administrator prompt was declined"),
            "unexpected notice copy: {text}"
        );
    }

    /// Premise: the chosen path is gone (drive unplugged, mount removed) or is a file.
    /// Expect: `NotAFolder` for both, which is a different reason than "no image inside".
    /// Failure means an unplugged drive would be reported as a folder missing install.wim.
    #[test]
    fn find_install_wim_reports_a_path_that_is_not_a_folder() {
        let root = media("gone", true, true);
        let missing = root.join("unplugged-drive");
        assert_eq!(find_install_wim(&missing), Err(SourceMissing::NotAFolder));
        let file = root.join("sources").join("install.wim");
        assert_eq!(find_install_wim(&file), Err(SourceMissing::NotAFolder));
        assert_eq!(
            SourceMissing::NotAFolder.notice_key(),
            "wizard.sourceMissingFolder"
        );
    }

    /// Premise: a folder dialog is open (`begin_pick`), then a usable folder is chosen.
    /// Expect: Picking first, then Ready with the found image, `wim` set, no error, and the
    /// folder string the view shows; a boot.wim whose header is a stub counts as 1 image.
    /// Failure means step 1 never leaves the empty card or reports a bogus image count.
    #[test]
    fn a_chosen_usable_folder_reaches_ready_with_the_found_image() {
        let root = media("ready", true, true);
        let mut machine = SourceMachine::new();
        assert!(machine.begin_pick());
        assert!(machine.is_picking());
        // While the dialog is up the card keeps showing what it covered: still empty here.
        assert_eq!(machine.snapshot(), SourceSnapshot::default());

        machine.finish_pick(Some(root.to_path_buf()));
        let image = root.join("sources").join("install.wim");
        assert_eq!(
            *machine.state(),
            SourceState::Ready(SourceReady {
                folder: root.to_path_buf(),
                probe: SourceProbe::Found {
                    image,
                    boot_images: 1,
                    version: String::new(),
                    install_bytes: 0,
                },
            })
        );
        assert_eq!(
            machine.snapshot(),
            SourceSnapshot {
                folder: root.display().to_string(),
                wim: Some(WimInfo {
                    filename: "install.wim".to_string(),
                    version: "—".to_string(),
                    size: "—".to_string(),
                    images: 1,
                }),
                wim_error: false,
            }
        );
    }

    /// Premise: the ready card renders whatever size the probe measured for `install.wim`.
    /// Expect: gigabytes keep two decimals, megabytes are whole numbers, small files read KB.
    /// Failure means the card would show a raw byte count or a unit that overflows the field.
    #[test]
    fn an_image_size_is_formatted_for_the_card() {
        assert_eq!(format_size(3_835_913_093), "3.57 GB");
        assert_eq!(format_size(1024 * 1024 * 1024), "1.00 GB");
        assert_eq!(format_size(505 * 1024 * 1024), "505 MB");
        assert_eq!(format_size(4096), "4 KB");
    }

    /// Premise: the build card shows the step the engine is on, out of the eleven it runs.
    /// Expect: the index is one-based, the total is the grid's own count, and a negative index
    /// (engine still warming up) reads as step 1 rather than step 0.
    /// Failure means the running card contradicts the grid beside it, or shows "Step 0 / 11".
    #[test]
    fn the_running_card_names_the_step_out_of_eleven() {
        let total = crate::theme::BUILD_STEPS;
        assert_eq!(total, 11);
        assert_eq!(
            build_phase_text(Locale::En, 5, total),
            "Step 6 / 11 · Keep BanaPE open"
        );
        assert_eq!(
            build_phase_text(Locale::En, -1, total),
            "Step 1 / 11 · Keep BanaPE open"
        );
        assert_eq!(
            build_phase_text(Locale::ZhCn, 10, total),
            "第 11 / 11 步 · 保持 BanaPE 打开"
        );
    }

    /// Premise: a folder with a real-shaped `boot.wim` header listing two images.
    /// Expect: the probe's `boot_images` is 2, so the "Image N / M" control can switch.
    /// Failure means the control would be stuck on image 1 (Setup unreachable) or invent a count.
    #[test]
    fn a_readable_boot_wim_sets_the_image_count() {
        let root = media("bootcount", true, false);
        write_boot_wim(&root.join("sources").join("boot.wim"));
        let ready = probe_folder(root.to_path_buf());
        assert_eq!(
            ready.probe,
            SourceProbe::Found {
                image: root.join("sources").join("install.wim"),
                boot_images: 2,
                version: String::new(),
                install_bytes: 0,
            }
        );
        assert_eq!(ready.folder, root.to_path_buf());
    }

    /// Premise: the chosen folder has `sources\boot.wim` but no `sources\install.wim`.
    /// Expect: Ready with `Missing(NoInstallImage)`, `wim_error` set, `wim` none, and the
    /// folder still recorded so the user sees what failed.
    /// Failure means the notice would not show, or a stale ready card would stay up.
    #[test]
    fn a_folder_without_an_image_reaches_ready_with_the_reason() {
        let root = media("missing", false, true);
        let mut machine = SourceMachine::new();
        machine.begin_pick();
        machine.finish_pick(Some(root.to_path_buf()));
        assert_eq!(
            *machine.state(),
            SourceState::Ready(SourceReady {
                folder: root.to_path_buf(),
                probe: SourceProbe::Missing(SourceMissing::NoInstallImage),
            })
        );
        let snapshot = machine.snapshot();
        assert_eq!(snapshot.wim, None);
        assert!(snapshot.wim_error);
        assert_eq!(snapshot.folder, root.display().to_string());
    }

    /// Premise: the dialog is opened from the empty card and then dismissed.
    /// Expect: back to Empty with the snapshot cleared (no folder, no error, no wim).
    /// Failure means a cancelled first pick would leave a path or an error notice behind.
    #[test]
    fn dismissing_from_empty_returns_to_empty_and_clears_the_snapshot() {
        let mut machine = SourceMachine::new();
        machine.begin_pick();
        machine.finish_pick(None);
        assert_eq!(*machine.state(), SourceState::Empty);
        assert_eq!(machine.snapshot(), SourceSnapshot::default());
    }

    /// Premise: a ready source is shown, the user opens the dialog and dismisses it.
    /// Expect: the ready source survives untouched, and the snapshot never leaves it while
    /// the dialog is up (no flicker of the empty card behind the dialog).
    /// Failure means cancelling "Change" would throw away the working source.
    #[test]
    fn dismissing_a_change_keeps_the_ready_source() {
        let root = media("change", true, true);
        let mut machine = SourceMachine::new();
        machine.begin_pick();
        machine.finish_pick(Some(root.to_path_buf()));
        let ready_snapshot = machine.snapshot();

        machine.begin_pick();
        assert!(machine.is_picking());
        assert_eq!(machine.snapshot(), ready_snapshot);
        machine.finish_pick(None);
        assert!(matches!(*machine.state(), SourceState::Ready(_)));
        assert_eq!(machine.snapshot(), ready_snapshot);
    }

    /// Premise: a dialog is already open and the pick is requested again.
    /// Expect: the second request is refused and the first dialog's fallback is kept.
    /// Failure means two dialogs could stack and a cancel would land on the wrong state.
    #[test]
    fn a_second_pick_while_picking_is_ignored() {
        let root = media("twice", true, true);
        let mut machine = SourceMachine::new();
        assert!(machine.begin_pick());
        assert!(!machine.begin_pick());
        assert_eq!(
            *machine.state(),
            SourceState::Picking {
                fallback: Box::new(SourceState::Empty)
            }
        );
        machine.finish_pick(Some(root.to_path_buf()));
        assert_eq!(
            *machine.state(),
            SourceState::Ready(SourceReady {
                folder: root.to_path_buf(),
                probe: SourceProbe::Found {
                    image: root.join("sources").join("install.wim"),
                    boot_images: 1,
                    version: String::new(),
                    install_bytes: 0,
                },
            })
        );
    }

    /// Premise: the dialog result arrives when no dialog was open.
    /// Expect: the state stays Empty; a stray answer cannot fabricate a source.
    /// Failure means a late dialog reply could resurrect a dismissed pick.
    #[test]
    fn a_result_without_an_open_dialog_is_ignored() {
        let root = media("stray", true, true);
        let mut machine = SourceMachine::new();
        machine.finish_pick(Some(root.to_path_buf()));
        assert_eq!(*machine.state(), SourceState::Empty);
        assert_eq!(machine.snapshot(), SourceSnapshot::default());
    }

    // ===== ISO detach warning =====

    /// Premise: the replaced `.iso` refuses the silent detach (the stub stands in for
    /// `iso::unmount`, which an unelevated process usually cannot finish for an image an
    /// elevated child attached) while the user has already picked a new source folder.
    /// Expect: the switch has landed (`Ready` on the new root) before and regardless of the
    /// detach outcome; the refusal raises the step-1 warning flag; the notice text appears
    /// only when the locale ships `wizard.sourceDetachPending`; a later successful detach
    /// clears flag and notice.
    /// Failure means a leaked drive letter stays invisible, or a stale image blocks the switch.
    #[test]
    fn a_still_mounted_iso_raises_the_step1_warning_and_the_switch_continues() {
        let refuse = |_iso: &Path| -> Result<(), crate::iso::StillMounted> {
            Err(crate::iso::StillMounted("Access is denied".to_string()))
        };
        let new_root = media("detach-warning", true, true);
        let mut machine = SourceMachine::new();
        machine.begin_pick();
        machine.finish_pick(Some(new_root.to_path_buf()));
        assert!(matches!(*machine.state(), SourceState::Ready(_)));

        let mut pending = false;
        record_detach(&mut pending, &refuse(Path::new(r"F:\win11.iso")));
        assert!(pending);
        let key = DETACH_PENDING_KEY;
        let shipped = Locale::En.tr(key) != key;
        assert_eq!(detach_pending_text(Locale::En, pending).is_some(), shipped);

        record_detach(&mut pending, &Ok(()));
        assert!(!pending);
        assert_eq!(detach_pending_text(Locale::En, pending), None);
    }

    // ===== Build events (SPEC 6.4) =====

    /// Premise: the engine starts the run and reports step 6 (index 5) as active, with no
    /// progress event yet.
    /// Expect: the ring stays at 0 %; only the active tile moves to step 6.
    /// Failure means the screen would compute progress from the step index itself.
    #[test]
    fn a_step_event_moves_the_active_tile_but_not_the_ring() {
        let view = fold(&[status("starting"), step(5)]);
        assert_eq!(
            view,
            BuildView {
                building: true,
                done: false,
                percent: 0,
                step: 5
            }
        );
    }

    /// Premise: step 6 (index 5) runs; the engine sends 18 (weight already completed), then
    /// interpolates inside its weight 60 by patch ordinal (18 -> 78).
    /// Expect: every value reaches the screen exactly as sent: 18, 48, 78.
    /// Failure means the ring would jump to the step's end (78) or skip the interpolation.
    #[test]
    fn the_running_step_shows_the_completed_weight_sum_the_engine_sent() {
        let mut snapshot = BuildSnapshot::new();
        snapshot.apply_all(&[status("starting"), step(5), progress(18, Some(5))]);
        assert_eq!(project_build(&snapshot).percent, 18);
        snapshot.apply(&progress(48, Some(5)));
        assert_eq!(project_build(&snapshot).percent, 48);
        snapshot.apply(&progress(78, Some(5)));
        assert_eq!(project_build(&snapshot).percent, 78);
        assert_eq!(project_build(&snapshot).step, 5);
    }

    /// Premise: a percent that does not sit on a step boundary, and one above 100.
    /// Expect: 30 stays 30 (no snapping into the 18..78 band), 130 is capped at 100.
    /// Failure means the screen would re-map the engine's percentage on its own.
    #[test]
    fn percent_is_passed_through_and_capped_at_100() {
        let view = fold(&[status("starting"), step(5), progress(30, Some(5))]);
        assert_eq!(view.percent, 30);
        let view = fold(&[status("starting"), step(3), progress(130, Some(3))]);
        assert_eq!(view.percent, 100);
    }

    /// Premise: an 11-step run reaches the end: the last step (index 10) is reported, the
    /// ring reaches 100 with no step index, then the run completes.
    /// Expect: building false, done true, ring 100, cursor stays on step 10 — there is no
    /// "complete" step 12 to jump to, and the successful end state does not hide a step.
    /// Failure means the done screen would show a phantom cursor or a half-filled ring.
    #[test]
    fn completion_clears_building_and_keeps_the_last_step() {
        let view = fold(&[
            status("starting"),
            step(5),
            progress(18, Some(5)),
            progress(78, Some(5)),
            step(10),
            progress(96, Some(10)),
            progress(100, None),
            status("complete"),
            CoreEvent::BuildComplete { success: true },
        ]);
        assert_eq!(
            view,
            BuildView {
                building: false,
                done: true,
                percent: 100,
                step: 10
            }
        );
        // The layout grid (theme::BUILD_STEPS) and the engine must agree on the step count.
        assert_eq!(
            crate::theme::BUILD_STEPS,
            banape_core::api::build_steps().len()
        );
    }

    /// Premise: the run fails mid-step: the engine reports status `error` plus a message.
    /// Expect: building stops, done stays false, and ring and cursor stay where the engine
    /// stopped (30 %, step 5); a failure must not look like a finished build.
    /// Failure means the done screen could appear over a failed build.
    #[test]
    fn an_error_stops_building_and_keeps_the_ring_where_it_stopped() {
        let view = fold(&[
            status("starting"),
            step(5),
            progress(30, Some(5)),
            status("error"),
            CoreEvent::BuildError {
                message: "failed".to_string(),
            },
        ]);
        assert_eq!(
            view,
            BuildView {
                building: false,
                done: false,
                percent: 30,
                step: 5
            }
        );
    }

    /// Premise: the user cancels: the engine reports status `cancelled`.
    /// Expect: building stops and the run is not marked done.
    /// Failure means a cancelled build would leave the pump spinning or show the done card.
    #[test]
    fn a_cancelled_status_stops_building() {
        let view = fold(&[
            status("starting"),
            step(2),
            progress(5, Some(2)),
            status("cancelled"),
        ]);
        assert_eq!(
            view,
            BuildView {
                building: false,
                done: false,
                percent: 5,
                step: 2
            }
        );
    }

    /// Premise: a run finished, then the engine starts the next one.
    /// Expect: `starting` resets the fold: percent 0, no step yet, done cleared, building set.
    /// Failure means a second run would open on the previous run's ring and cursor.
    #[test]
    fn a_new_run_resets_the_snapshot() {
        let mut snapshot = BuildSnapshot::new();
        snapshot.apply_all(&[
            status("starting"),
            step(10),
            progress(100, None),
            status("complete"),
            CoreEvent::BuildComplete { success: true },
        ]);
        assert!(project_build(&snapshot).done);
        snapshot.apply(&status("starting"));
        assert_eq!(
            project_build(&snapshot),
            BuildView {
                building: true,
                done: false,
                percent: 0,
                step: -1
            }
        );
    }

    /// Premise: the engine's failure log line carries the `[FAILED]` prefix and continuation
    /// lines after its first line (the five-line hive load error).
    /// Expect: the conclusion is the first line with `[FAILED]` stripped; continuation lines are
    /// dropped, not joined into the bottom bar.
    /// Failure means the bottom bar could show a continuation line or keep the raw prefix.
    #[test]
    fn failure_conclusion_takes_the_first_line_without_the_failed_prefix() {
        let text =
            "[FAILED] 加载注册表: Failed to load hive HKLM\\Tmp_DEFAULT\nline two\nline three";
        assert_eq!(
            failure_conclusion(text),
            "加载注册表: Failed to load hive HKLM\\Tmp_DEFAULT"
        );
    }

    /// Premise: an early configuration error is logged at error level without a `[FAILED]`
    /// prefix, while a later step failure carries the prefix.
    /// Expect: both yield their first line as plain text, and the caller's overwrite order makes
    /// the last engine error win.
    /// Failure means an unprefixed error would be lost or a later error could not replace it.
    #[test]
    fn failure_conclusion_handles_unprefixed_and_later_errors() {
        let early = "缺少 output_dir：未选择输出文件夹，构建没有开始。";
        assert_eq!(failure_conclusion(early), early);
        let first = failure_conclusion("[FAILED] 第一步: broken");
        let last = failure_conclusion("[FAILED] 第二部: still broken\nmore");
        assert_eq!(first, "第一步: broken");
        assert_eq!(last, "第二部: still broken");
    }

    /// Premise: the build stamp is a compile-time environment variable, optional in local builds.
    /// Expect: unset or blank shows only the version; a stamped build appends ` · MMDD.HHmm` in
    /// the same badge string.
    /// Failure means the badge invents a timestamp or leaves a dangling separator.
    #[test]
    fn version_badge_uses_only_an_injected_stamp() {
        assert_eq!(version_badge(None), "v0.1.0");
        assert_eq!(version_badge(Some("")), "v0.1.0");
        assert_eq!(version_badge(Some("   ")), "v0.1.0");
        assert_eq!(version_badge(Some("0101.1704")), "v0.1.0 · 0101.1704");
    }

    /// Premise: the language menu is built from `LOCALE_MENU_ORDER`, and five locales exist today
    /// (`Locale::ALL`); a sixth is appended, never inserted.
    /// Expect: the order is exactly follow-system's five, English first, then 简体中文, 日本語,
    /// 한국어, Русский - the order SPEC 5.2 fixed.
    /// Failure means a locale was moved or a new one was put in the middle/front: the menu then
    /// reshuffles under every user who had learnt where their language sat. When Arabic lands,
    /// extend this list to six instead of deleting the assertion.
    #[test]
    fn a_new_locale_is_appended_to_the_menu_and_never_inserted() {
        assert_eq!(
            LOCALE_MENU_ORDER,
            [Locale::En, Locale::ZhCn, Locale::Ja, Locale::Ko, Locale::Ru],
            "append new locales at the end; the existing order is never reshuffled"
        );
        // Arabic is not in `Locale` yet (i18n.rs lists five), so the rule is pinned against the
        // five that exist. This line fails the moment a sixth locale is added without extending
        // the expectation above, which is the reminder to append rather than insert.
        assert_eq!(LOCALE_MENU_ORDER.len(), Locale::ALL.len());
        assert_eq!(LOCALE_MENU_ROWS, LOCALE_MENU_ORDER.len() + 1);
    }
}
