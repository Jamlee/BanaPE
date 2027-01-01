use crate::engine::tool_runner::{decode_exit, tool_timeout, RunsCommands};
use crate::events::{now_hms, CoreEvent, EventSink};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResult {
    pub name: String,
    pub passed: bool,
    pub message: String,
    pub duration_ms: u64,
    pub category: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSuiteResult {
    pub total: u32,
    pub passed: u32,
    pub failed: u32,
    pub skipped: u32,
    pub duration_ms: u64,
    pub tests: Vec<TestResult>,
    pub iso_path: String,
    pub mount_dir: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestConfig {
    pub iso_path: String,
    pub boot_index: u32,
    pub timeout_seconds: u64,
    pub categories: Vec<String>,
    #[serde(default)]
    pub skip_cleanup: bool,
}

impl Default for TestConfig {
    fn default() -> Self {
        Self {
            // No machine path is baked in: the fixture is whatever the caller sets. Empty means
            // "not set", which SKIPs every case with the reason instead of failing inside them.
            iso_path: std::env::var(TEST_ISO_ENV).unwrap_or_default(),
            boot_index: 1,
            timeout_seconds: 300,
            categories: vec![
                "mount".to_string(),
                "filesystem".to_string(),
                "registry".to_string(),
                "components".to_string(),
                "winrm".to_string(),
                "network".to_string(),
            ],
            skip_cleanup: false,
        }
    }
}

/// Environment variable naming the Windows ISO the suite mounts. A skipped case is not a pass and
/// the report must carry both the count and this reason.
pub const TEST_ISO_ENV: &str = "BANAPE_TEST_ISO";

/// Resolves the fixture ISO, or explains why the suite cannot run.
///
/// Pure: no mount, no child process. An empty value means nobody set the variable, and a path that
/// is not a file means the variable points somewhere stale; both are SKIP reasons, never a pass.
fn resolve_test_iso(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!(
            "{TEST_ISO_ENV} is not set: the suite needs the path of a Windows ISO to mount"
        ));
    }
    let path = PathBuf::from(trimmed);
    if !path.is_file() {
        return Err(format!(
            "{TEST_ISO_ENV} points at a file that does not exist: {}",
            path.display()
        ));
    }
    Ok(path)
}

/// One-line preview of tool output for a case's detail message.
///
/// Counts characters, not bytes: the output is Chinese on a Chinese machine, and slicing bytes
/// either panics on a character boundary or splits a character in half.
fn preview(text: &str, limit: usize) -> String {
    let flat = text.replace('\r', "").replace('\n', " ");
    let mut out: String = flat.chars().take(limit).collect();
    if flat.chars().count() > limit {
        out.push('…');
    }
    out
}

/// The one line of a tool's message a person can act on.
///
/// `ToolRunner` puts its own summary first ("Command failed: `reg unload ...` (exit 1)") and the
/// tool's words after it; the tool's words are the reason, and on a Chinese or Japanese machine
/// they are the only line that says what went wrong. The repeats that follow are dropped.
fn first_line(text: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next().unwrap_or("");
    let is_engine_summary = first.starts_with("Command failed:")
        || first.starts_with("Command timed out after")
        || first.starts_with("Failed to start command:");
    if !is_engine_summary {
        return first.to_string();
    }
    lines.next().unwrap_or(first).to_string()
}

/// Verdict of loading and unloading the test hive.
///
/// The exit code of `reg unload` decides. A case that returns "loaded and unloaded successfully"
/// while the unload failed leaves `HKLM\BanaPE_Test_*` on the machine and reports a pass, which is
/// the worst of both: the residue is invisible and the report says clean.
fn hive_roundtrip_outcome(key: &str, unload: Result<(), String>) -> Result<String, String> {
    match unload {
        Ok(()) => Ok(format!("{key} loaded and unloaded")),
        Err(error) => Err(format!(
            "{key} was loaded but could not be unloaded: {}",
            first_line(&error)
        )),
    }
}

/// Load the offline `SYSTEM` hive under `key`, unload it, and decide the case by exit codes.
///
/// The body of the "Load PE SYSTEM hive (offline)" case, split out so the commands run through
/// [`RunsCommands`]: a test can then inject a `reg unload` that fails, which a case holding a
/// concrete `ToolRunner` could never show without an administrator token and a real hive.
fn hive_roundtrip(
    tools: &dyn RunsCommands,
    key: &str,
    hive: &std::path::Path,
) -> Result<String, String> {
    let load = vec![
        "load".to_string(),
        key.to_string(),
        hive.to_string_lossy().to_string(),
    ];
    match tools.run_for_code("reg", &load, true, tool_timeout()) {
        Ok((Some(0), _)) => {}
        Ok((code, output)) => {
            return Err(format!(
                "Failed to load SYSTEM hive (exit {})\n{}",
                decode_exit(code),
                first_line(&output)
            ));
        }
        Err(error) => return Err(format!("Failed to load SYSTEM hive: {error}")),
    }
    let unload = vec!["unload".to_string(), key.to_string()];
    match tools.run_for_code("reg", &unload, true, tool_timeout()) {
        Ok((Some(0), _)) => hive_roundtrip_outcome(key, Ok(())),
        Ok((code, output)) => {
            let failure = format!(
                "Command failed: reg unload {key} (exit {})\n{output}",
                decode_exit(code)
            );
            hive_roundtrip_outcome(key, Err(failure))
        }
        Err(error) => hive_roundtrip_outcome(key, Err(error)),
    }
}

/// The body of the `winrm enumerate` case: the exit code decides, the text is the detail line.
///
/// Split out of the closure for the same reason as [`hive_roundtrip`]: the case has to be provable
/// against an injected failure, including one whose message is not English.
fn winrm_enumerate(tools: &dyn RunsCommands, exe: &std::path::Path) -> Result<String, String> {
    let args = vec![
        "enumerate".to_string(),
        "wmic/root/cimv2".to_string(),
        "?".to_string(),
    ];
    match tools.run_for_code(&exe.to_string_lossy(), &args, false, tool_timeout()) {
        Ok((Some(0), out)) if out.trim().is_empty() => {
            Ok("winrm enumerate accepted (exit 0, no output)".to_string())
        }
        Ok((Some(0), out)) => Ok(format!(
            "winrm enumerate accepted (exit 0): {}",
            preview(out.trim(), 100)
        )),
        Ok((code, out)) => Err(format!(
            "winrm enumerate failed (exit {}): {}",
            decode_exit(code),
            first_line(&out)
        )),
        Err(error) => Err(format!("winrm enumerate failed: {error}")),
    }
}

/// The body of the `winrm get` case, on the same rule: exit code first, text only as the message.
fn winrm_wmi(tools: &dyn RunsCommands, exe: &std::path::Path) -> Result<String, String> {
    let args = vec![
        "get".to_string(),
        "wmic/root/cimv2/Win32_OperatingSystem?".to_string(),
    ];
    match tools.run_for_code(&exe.to_string_lossy(), &args, false, tool_timeout()) {
        Ok((Some(0), out)) if out.trim().is_empty() => {
            Ok("WMI OS query returned exit 0 with no output".to_string())
        }
        Ok((Some(0), out)) => Ok(format!(
            "WMI OS query successful (exit 0): {}",
            preview(out.trim(), 120)
        )),
        Ok((code, out)) => Err(format!(
            "winrm WMI query failed (exit {}): {}",
            decode_exit(code),
            first_line(&out)
        )),
        Err(error) => Err(format!("winrm WMI query failed: {error}")),
    }
}

/// The build number a `reg query ... /v CurrentBuild` answer carries, or why the case fails.
///
/// The exit code already said the query ran, so this is data extraction and not a verdict on
/// success. A `CurrentBuild` without a `REG_SZ` value means the number is not readable, and a case
/// named "query the PE build version" that read no version has not passed.
fn build_from_query(stdout: &str) -> Result<String, String> {
    for line in stdout.lines() {
        let mut fields = line.split_whitespace();
        let name = fields.next();
        let kind = fields.next();
        let value = fields.next();
        if name == Some("CurrentBuild") && kind == Some("REG_SZ") {
            if let Some(value) = value {
                return Ok(value.to_string());
            }
        }
    }
    Err(format!(
        "the query returned no CurrentBuild value: {}",
        preview(stdout, 120)
    ))
}

static TEST_RUNNING: AtomicBool = AtomicBool::new(false);

pub fn is_test_running() -> bool {
    TEST_RUNNING.load(Ordering::Relaxed)
}

fn set_test_running(val: bool) {
    TEST_RUNNING.store(val, Ordering::Relaxed)
}

/// Root of the self-test's own folders: `<work_dir>\banape\_Factory_`, the transient work root and
/// never the folder the journal and the config live in. A test asks for it directly, so moving the
/// production root cannot stay green.
fn factory_root() -> std::path::PathBuf {
    crate::paths::work_dir().join("banape").join("_Factory_")
}

/// `%SystemRoot%`, else `C:\Windows`: the folder Windows is actually installed in. A literal
/// `C:\Windows` reported a false alarm on a machine whose system drive is not `C:`, because the
/// cleanup phase treats a missing host file as contamination.
fn system_root() -> std::path::PathBuf {
    match std::env::var("SystemRoot") {
        Ok(root) if !root.trim().is_empty() => std::path::PathBuf::from(root),
        _ => std::path::PathBuf::from(r"C:\Windows"),
    }
}

/// The host files the cleanup phase must leave untouched, resolved against the given Windows
/// folder. Split from [`system_root`] so a test can pin the layout instead of only ever running
/// against the machine's own install folder.
fn critical_host_paths(root: &std::path::Path) -> [std::path::PathBuf; 2] {
    [
        root.join(r"System32\config\SYSTEM"),
        root.join(r"System32\drivers\etc\hosts"),
    ]
}

pub async fn run_test_suite(
    events: &EventSink,
    config: TestConfig,
) -> Result<TestSuiteResult, String> {
    if is_test_running() {
        return Err("Test suite already running".to_string());
    }
    set_test_running(true);

    // The suite's own folders are transient work files, so they live under the work root
    // instead of being guessed from the process working directory: a suite started from another
    // folder used to leave its mount and temp folders in whatever folder that was.
    let factory_dir = factory_root();
    let test_mount_dir = factory_dir.join("test").join("mounted");
    let test_tmp_dir = factory_dir.join("test").join("tmp");
    let test_iso_cache = factory_dir.join("test").join("iso_cache");

    let events_for_log = events.clone();
    let log_event = move |level: &str, msg: &str| {
        events_for_log.send(CoreEvent::TestLog {
            text: msg.to_string(),
            level: level.to_string(),
            timestamp: now_hms(),
        });
    };

    let result = run_test_suite_inner(
        &config,
        &test_mount_dir,
        &test_tmp_dir,
        &test_iso_cache,
        &log_event,
        events,
        // Resolved once, before anything is created: a missing fixture turns every case below
        // into a SKIP that names the reason, so nothing runs against a path that does not exist.
        resolve_test_iso(&config.iso_path).err(),
    )
    .await;

    set_test_running(false);

    result
}

/// Runs single test cases, logging each one and counting the outcomes.
struct CaseRunner<'a> {
    log_event: &'a dyn Fn(&str, &str),
    passed: std::cell::Cell<u32>,
    failed: std::cell::Cell<u32>,
    skipped: std::cell::Cell<u32>,
    /// When set, every case is reported as skipped with this reason and its body never runs.
    skip_reason: Option<&'a str>,
}

impl<'a> CaseRunner<'a> {
    fn new(log_event: &'a dyn Fn(&str, &str)) -> Self {
        Self {
            log_event,
            passed: std::cell::Cell::new(0),
            failed: std::cell::Cell::new(0),
            skipped: std::cell::Cell::new(0),
            skip_reason: None,
        }
    }

    /// A runner whose cases keep their names and bodies but are all reported as skipped, so the
    /// report shows what was not checked instead of hiding it behind one setup failure.
    fn skipping(log_event: &'a dyn Fn(&str, &str), reason: &'a str) -> Self {
        Self {
            skip_reason: Some(reason),
            ..Self::new(log_event)
        }
    }

    fn run<F>(&self, name: &str, category: &str, test_fn: F) -> TestResult
    where
        F: FnOnce() -> Result<String, String>,
    {
        if let Some(reason) = self.skip_reason {
            (self.log_event)("warning", &format!("[SKIP] {} :: {}", name, reason));
            self.skipped.set(self.skipped.get() + 1);
            return TestResult {
                name: name.to_string(),
                passed: false,
                message: format!("SKIP: {reason}"),
                duration_ms: 0,
                category: category.to_string(),
            };
        }

        let t_start = std::time::Instant::now();
        (self.log_event)("info", &format!("[TEST] {} :: Running...", name));
        match test_fn() {
            Ok(msg) => {
                let dur = t_start.elapsed().as_millis() as u64;
                (self.log_event)(
                    "success",
                    &format!("[PASS] {} :: {} ({}ms)", name, msg, dur),
                );
                self.passed.set(self.passed.get() + 1);
                TestResult {
                    name: name.to_string(),
                    passed: true,
                    message: msg,
                    duration_ms: dur,
                    category: category.to_string(),
                }
            }
            Err(e) => {
                let dur = t_start.elapsed().as_millis() as u64;
                (self.log_event)("error", &format!("[FAIL] {} :: {} ({}ms)", name, e, dur));
                self.failed.set(self.failed.get() + 1);
                TestResult {
                    name: name.to_string(),
                    passed: false,
                    message: e,
                    duration_ms: dur,
                    category: category.to_string(),
                }
            }
        }
    }
}

async fn run_test_suite_inner(
    config: &TestConfig,
    mount_dir: &Path,
    tmp_dir: &Path,
    iso_cache: &Path,
    log_event: &(dyn Fn(&str, &str) + Sync),
    events: &EventSink,
    skip_reason: Option<String>,
) -> Result<TestSuiteResult, String> {
    let mut all_results: Vec<TestResult> = Vec::new();

    log_event("info", "=== BanaPE Test Suite Started ===");
    log_event("info", &format!("ISO: {}", config.iso_path));
    log_event("info", &format!("Mount Dir: {}", mount_dir.display()));
    log_event("info", &format!("Categories: {:?}", config.categories));
    if let Some(reason) = &skip_reason {
        log_event("warning", &format!("=== Suite SKIPPED: {} ===", reason));
    }

    events.send(CoreEvent::TestStatus {
        status: "running".to_string(),
    });

    let start = std::time::Instant::now();
    let cases = match &skip_reason {
        Some(reason) => CaseRunner::skipping(log_event, reason),
        None => CaseRunner::new(log_event),
    };
    let runner = crate::engine::ToolRunner::new();
    let _wim_manager = crate::engine::WimManager::new();

    // ===== Phase 1: ISO & Mount Tests =====
    if config.categories.contains(&"mount".to_string()) {
        all_results.push(cases.run("ISO file exists", "mount", || {
            let iso = PathBuf::from(&config.iso_path);
            if !iso.exists() {
                return Err(format!("ISO not found: {}", config.iso_path));
            }
            let meta = std::fs::metadata(&iso).map_err(|e| e.to_string())?;
            let size_mb = meta.len() / (1024 * 1024);
            Ok(format!("ISO exists, size: {} MB", size_mb))
        }));

        all_results.push(cases.run("Extract boot.wim from ISO", "mount", || {
            crate::paths::prepare_dir(iso_cache)?;

            use sevenz_rust::decompress_file_with_extract_fn;

            let iso_path = PathBuf::from(&config.iso_path);
            let extracted = iso_cache.join("sources").join("boot.wim");
            let dest_boot_wim = iso_cache.join("boot.wim");

            if !dest_boot_wim.exists() {
                let mut found = false;
                decompress_file_with_extract_fn(&iso_path, iso_cache, |entry, _reader, _dst| {
                    let name = entry.name().replace('/', "\\").to_lowercase();
                    let wanted = name.ends_with("sources\\boot.wim");
                    found |= wanted;
                    Ok(wanted)
                })
                .map_err(|e| format!("Failed to extract boot.wim: {}", e))?;

                if !found {
                    return Err("boot.wim not found in ISO".to_string());
                }
                if extracted.exists() {
                    std::fs::rename(&extracted, &dest_boot_wim)
                        .map_err(|e| format!("Cannot move extracted boot.wim: {}", e))?;
                }
            }

            let meta = std::fs::metadata(&dest_boot_wim).map_err(|e| e.to_string())?;
            let size_mb = meta.len() / (1024 * 1024);
            Ok(format!("boot.wim extracted, size: {} MB", size_mb))
        }));

        all_results.push(cases.run("Create isolated mount directory", "mount", || {
            if mount_dir.exists() {
                std::fs::remove_dir_all(mount_dir)
                    .map_err(|e| format!("Cannot clean old mount dir: {}", e))?;
            }
            crate::paths::prepare_dir(mount_dir)?;
            crate::paths::prepare_dir(tmp_dir)?;

            let abs_path = std::fs::canonicalize(mount_dir).map_err(|e| e.to_string())?;
            Ok(format!("Mount dir ready: {}", abs_path.display()))
        }));

        all_results.push(cases.run("Mount boot.wim via DISM", "mount", || {
            let boot_wim = iso_cache.join("boot.wim");
            if !boot_wim.exists() {
                return Err("boot.wim not extracted yet".to_string());
            }

            let wm = crate::engine::WimManager::new();
            let mut wim_mgr = wm;
            wim_mgr.mount(
                &boot_wim.to_string_lossy(),
                config.boot_index,
                &mount_dir.to_string_lossy(),
            )?;

            Ok(format!("WIM mounted at index {}", config.boot_index))
        }));

        all_results.push(
            cases.run("Verify mounted PE directory structure", "mount", || {
                let windows_dir = mount_dir.join("Windows");
                let system32_dir = windows_dir.join("System32");

                if !windows_dir.exists() {
                    return Err(format!(
                        "Windows dir not found in mount: {}",
                        windows_dir.display()
                    ));
                }
                if !system32_dir.exists() {
                    return Err(format!("System32 not found: {}", system32_dir.display()));
                }

                let key_files = ["cmd.exe", "winrm.exe", "wscript.exe", "reg.exe"];
                let mut found = Vec::new();
                for f in &key_files {
                    let fp = system32_dir.join(f);
                    if fp.exists() {
                        found.push(f.to_string());
                    }
                }

                Ok(format!(
                    "{}/{} key files verified ({:?})",
                    found.len(),
                    key_files.len(),
                    found
                ))
            }),
        );
    }

    // ===== Phase 2: File System Tests (inside mount) =====
    if config.categories.contains(&"filesystem".to_string()) {
        let sys32 = mount_dir.join("Windows").join("System32");
        let drivers_dir = mount_dir.join("Windows").join("System32").join("drivers");

        all_results.push(
            cases.run("PE System32 is read-only safe", "filesystem", || {
                let test_file = sys32.join("__banape_test_probe__.tmp");
                match std::fs::write(&test_file, "probe") {
                    Ok(_) => {
                        std::fs::remove_file(&test_file).ok();
                        Err("Mount dir should NOT be writable for safety!".to_string())
                    }
                    Err(_) => Ok("Correctly read-only (or protected)".to_string()),
                }
            }),
        );

        all_results.push(cases.run("List PE system files", "filesystem", || {
            if !sys32.exists() {
                return Err("System32 not found".to_string());
            }
            let count = std::fs::read_dir(&sys32)
                .map_err(|e| e.to_string())?
                .count();
            Ok(format!("{} items in System32", count))
        }));

        all_results.push(cases.run("Verify drivers directory", "filesystem", || {
            if !drivers_dir.exists() {
                return Err("Drivers dir not found".to_string());
            }
            let driver_count = std::fs::read_dir(&drivers_dir)
                .map_err(|e| e.to_string())?
                .count();
            Ok(format!("{} driver files present", driver_count))
        }));

        all_results.push(
            cases.run("Check PE registry hives exist", "filesystem", || {
                let config_dir = sys32.join("config");
                if !config_dir.exists() {
                    return Err("config dir not found".to_string());
                }
                let hives = ["SYSTEM", "SOFTWARE", "DEFAULT", "SAM", "SECURITY"];
                let mut found_hives = Vec::new();
                for hive in &hives {
                    let hive_path = config_dir.join(hive);
                    if hive_path.exists() {
                        found_hives.push(hive.to_string());
                    }
                }
                if found_hives.is_empty() {
                    return Err("No registry hives found in config dir".to_string());
                }
                Ok(format!("Registry hives: {:?}", found_hives))
            }),
        );
    }

    // ===== Phase 3: Registry Tests =====
    if config.categories.contains(&"registry".to_string()) {
        all_results.push(cases.run("Load PE SYSTEM hive (offline)", "registry", || {
            let system_hive = mount_dir
                .join("Windows")
                .join("System32")
                .join("config")
                .join("SYSTEM");
            if !system_hive.exists() {
                return Err(format!("SYSTEM hive not found: {}", system_hive.display()));
            }

            let test_key = "HKLM\\BanaPE_Test_Suite";
            // The load-and-unload pair lives in one function so its exit-code decision is testable
            // against an injected failure; the unload's code, not a `let _ =`, decides the case.
            hive_roundtrip(&runner, test_key, &system_hive)
        }));

        all_results.push(
            cases.run("Query PE build version from registry", "registry", || {
                let system_hive = mount_dir
                    .join("Windows")
                    .join("System32")
                    .join("config")
                    .join("SYSTEM");
                if !system_hive.exists() {
                    return Err("SYSTEM hive not found".to_string());
                }

                let test_key = "HKLM\\BanaPE_Test_Query";
                // Same load/unload rule as the case above, so a refused unload cannot leave this
                // key behind either.
                hive_roundtrip(&runner, test_key, &system_hive)?;

                let query_args = vec![
                    "query".to_string(),
                    format!("{}\\Microsoft\\Windows NT\\CurrentVersion", test_key),
                    "v".to_string(),
                    "CurrentBuild".to_string(),
                ];
                let output = runner.run(
                    "reg",
                    &query_args,
                    crate::engine::tool_runner::RunOptions {
                        admin: true,
                        ignore_error: false,
                    },
                )?;

                build_from_query(&output.stdout).map(|build| format!("PE Build: {build}"))
            }),
        );
    }

    // ===== Phase 4: Component Verification Tests =====
    if config.categories.contains(&"components".to_string()) {
        let pe_windows = mount_dir.join("Windows");
        let pe_sys32 = pe_windows.join("System32");

        all_results.push(
            cases.run("Verify Explorer.exe presence (Shell)", "components", || {
                let explorer = pe_windows.join("explorer.exe");
                if explorer.exists() {
                    let meta = std::fs::metadata(&explorer).map_err(|e| e.to_string())?;
                    Ok(format!("Explorer.exe present ({} bytes)", meta.len()))
                } else {
                    Ok("Explorer.exe not included (optional component)".to_string())
                }
            }),
        );

        all_results.push(cases.run("Verify PowerShell presence", "components", || {
            let ps1 = pe_sys32
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe");
            let ps_core = pe_sys32.join("pwsh.exe");
            if ps1.exists() {
                Ok("PowerShell 5.1 present".to_string())
            } else if ps_core.exists() {
                Ok("PowerShell Core present".to_string())
            } else {
                Ok("PowerShell not included (optional component)".to_string())
            }
        }));

        all_results.push(
            cases.run("Verify network stack components", "components", || {
                let network_files = [
                    ("dhcpcore.dll", "DHCP client"),
                    ("dnsapi.dll", "DNS resolver"),
                    ("winhttp.dll", "HTTP client"),
                    ("mswsock.dll", "Winsock"),
                ];
                let mut found = Vec::new();
                for (file, desc) in &network_files {
                    if pe_sys32.join(file).exists() {
                        found.push(*desc);
                    }
                }
                Ok(format!(
                    "Network components: {:?} ({}/4)",
                    found,
                    found.len()
                ))
            }),
        );

        all_results.push(cases.run("Verify audio components", "components", || {
            let audio_files = [
                ("audiosrv.dll", "Audio service"),
                ("mmdevapi.dll", "MMDevice API"),
                ("wasapi.dll", "WASAPI"),
            ];
            let mut found = Vec::new();
            for (file, desc) in &audio_files {
                if pe_sys32.join(file).exists() {
                    found.push(*desc);
                }
            }
            Ok(format!("Audio: {:?} ({}/3)", found, found.len()))
        }));

        all_results.push(cases.run("Count total PE binaries", "components", || {
            let exe_count = std::fs::read_dir(&pe_sys32)
                .map_err(|e| e.to_string())?
                .filter_map(|e| e.ok())
                .filter(|e| {
                    e.path()
                        .extension()
                        .map(|ext| ext == "exe" || ext == "dll" || ext == "sys")
                        .unwrap_or(false)
                })
                .count();
            let dll_count = std::fs::read_dir(&pe_sys32)
                .map_err(|e| e.to_string())?
                .filter_map(|e| e.ok())
                .filter(|e| e.path().extension().map(|ex| ex == "dll").unwrap_or(false))
                .count();
            Ok(format!(
                "{} EXEs + {} DLLs in System32",
                exe_count, dll_count
            ))
        }));
    }

    // ===== Phase 5: WinRM Tests =====
    if config.categories.contains(&"winrm".to_string()) {
        let winrm_exe = mount_dir.join("Windows").join("System32").join("winrm.exe");

        all_results.push(cases.run("winrm.exe exists in PE", "winrm", || {
            if !winrm_exe.exists() {
                return Err(format!("winrm.exe not found at {}", winrm_exe.display()));
            }
            let meta = std::fs::metadata(&winrm_exe).map_err(|e| e.to_string())?;
            Ok(format!("winrm.exe present ({} bytes)", meta.len()))
        }));

        all_results.push(cases.run("winrm version check", "winrm", || {
            if !winrm_exe.exists() {
                return Err("winrm.exe not found".to_string());
            }
            let args = [
                winrm_exe.to_string_lossy().to_string(),
                "-version".to_string(),
            ];
            match runner.run_from_path(
                &args[0],
                &args[1..],
                crate::engine::tool_runner::RunOptions::default(),
            ) {
                Ok(out) => Ok(if out.stdout.is_empty() {
                    "winrm executable (no version flag)"
                } else {
                    out.stdout.trim()
                }
                .to_string()),
                Err(e) => Err(format!("winrm execution error: {}", e)),
            }
        }));

        all_results.push(cases.run("winrm enumerate (dry-run syntax)", "winrm", || {
            if !winrm_exe.exists() {
                return Err("winrm.exe not found".to_string());
            }
            // The verdict is the exit code, and it lives in one testable function: the text only
            // fills in the detail line. It used to decide this case, so a refusal whose words were
            // not English counted as a pass.
            winrm_enumerate(&runner, &winrm_exe)
        }));

        all_results.push(cases.run("winrm get wmi OS info", "winrm", || {
            if !winrm_exe.exists() {
                return Err("winrm.exe not found".to_string());
            }
            // Same rule as the enumerate case: exit code decides. This used to pass whenever the
            // output contained "Caption"/"Version"/"BuildNumber", so a localized winrm answer could
            // never satisfy it - and a localized refusal could.
            winrm_wmi(&runner, &winrm_exe)
        }));
    }

    // ===== Phase 6: Network Tests =====
    if config.categories.contains(&"network".to_string()) {
        all_results.push(cases.run("Check network adapter files", "network", || {
            let net_dir = mount_dir
                .join("Windows")
                .join("System32")
                .join("drivers")
                .join("etc");
            let hosts = net_dir.join("hosts");
            let services = net_dir.join("services");
            let networks = net_dir.join("networks");
            let mut present = Vec::new();
            if hosts.exists() {
                present.push("hosts");
            }
            if services.exists() {
                present.push("services");
            }
            if networks.exists() {
                present.push("networks");
            }
            Ok(format!("Net config files: {:?} (expected 3)", present))
        }));

        all_results.push(cases.run("Check TCP/IP config files", "network", || {
            let tcpip_dir = mount_dir
                .join("Windows")
                .join("System32")
                .join("drivers")
                .join("etc");
            let files = ["hosts", "lmhosts", "protocol", "services"];
            let mut found = 0;
            for f in &files {
                if tcpip_dir.join(f).exists() {
                    found += 1;
                }
            }
            Ok(format!(
                "{}/{} TCP/IP config files found",
                found,
                files.len()
            ))
        }));
    }

    // ===== Cleanup Phase =====
    log_event("info", "--- Cleanup Phase ---");

    all_results.push(cases.run("Unmount WIM image safely", "cleanup", || {
        let mut wim_mgr = crate::engine::WimManager::new();
        let target = mount_dir.to_string_lossy().to_string();
        match wim_mgr.unmount(&target, false) {
            Ok(()) => Ok("WIM unmounted (discarded changes)".to_string()),
            // One retry, on this one mount directory and nothing else. The machine-wide cleanup
            // (`dism /Cleanup-Mountpoints`) is retired: it repairs mounts this suite never made.
            Err(first) => match wim_mgr.unmount(&target, false) {
                Ok(()) => Ok(format!("WIM unmounted on retry (first attempt: {first})")),
                Err(second) => Err(format!(
                    "cannot discard our own mount {target}: {first}; retry: {second}"
                )),
            },
        }
    }));

    all_results.push(cases.run("Remove temp mount directory", "cleanup", || {
        if mount_dir.exists() {
            std::fs::remove_dir_all(mount_dir).map_err(|e| e.to_string())?;
        }
        Ok("Temp mount directory removed".to_string())
    }));

    all_results.push(
        cases.run("Verify local directories untouched", "cleanup", || {
            let critical_paths = critical_host_paths(&system_root());
            for p in &critical_paths {
                if !p.exists() {
                    return Err(format!(
                        "CRITICAL: Local path missing (should never happen): {}",
                        p.display()
                    ));
                }
            }
            Ok("All local system paths intact - no cross-contamination".to_string())
        }),
    );

    let total_duration = start.elapsed().as_millis() as u64;
    let total = all_results.len() as u32;

    let suite_result = TestSuiteResult {
        total,
        passed: cases.passed.get(),
        failed: cases.failed.get(),
        skipped: cases.skipped.get(),
        duration_ms: total_duration,
        tests: all_results.clone(),
        iso_path: config.iso_path.clone(),
        mount_dir: mount_dir.to_string_lossy().to_string(),
    };

    log_event(
        "info",
        &format!(
            "=== Test Suite Complete: {}/{} passed, {} failed, {} skipped ({}ms) ===",
            cases.passed.get(),
            total,
            cases.failed.get(),
            cases.skipped.get(),
            total_duration
        ),
    );

    events.send(CoreEvent::TestResult {
        result: suite_result.clone(),
    });
    events.send(CoreEvent::TestStatus {
        status: "complete".to_string(),
    });

    Ok(suite_result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Premise: nothing named the fixture, which is how the suite runs on a machine that has no
    /// Windows ISO.
    /// Expectation: a reason naming `BANAPE_TEST_ISO`, so the report says what is missing.
    /// A failure here means the suite runs against a path that does not exist and reports a
    /// failed case instead of a skip.
    #[test]
    fn an_unset_fixture_names_the_variable() {
        let reason = resolve_test_iso("   ").unwrap_err();
        assert!(reason.contains(TEST_ISO_ENV), "{reason}");
    }

    /// Premise: a case quotes tool output that is Chinese, or longer than the limit.
    /// Expectation: the preview counts characters - no panic on a byte boundary - flattens newlines
    /// and marks what it cut.
    /// A failure here means a Chinese message can panic the suite or report half a character.
    #[test]
    fn a_preview_counts_characters_not_bytes() {
        let long = "找不到指定的注册表项".repeat(20);
        let text = preview(&long, 120);
        assert_eq!(
            text.chars().count(),
            121,
            "120 kept plus the cut mark: {text}"
        );
        assert!(text.ends_with('…'), "{text}");
        assert_eq!(preview("a\r\nb", 10), "a b");
        assert_eq!(preview("短", 10), "短");
    }

    /// Premise: the variable points at a path this machine no longer has.
    /// Expectation: a reason quoting the path, not a silent empty fixture.
    /// A failure here means a stale variable mounts nothing and the suite guesses why.
    #[test]
    fn a_stale_fixture_names_the_path() {
        let missing = r"A:\tmp\banape-no-such-fixture.iso";
        let reason = resolve_test_iso(missing).unwrap_err();
        assert!(reason.contains(missing), "{reason}");
        assert!(reason.contains("does not exist"), "{reason}");
    }

    /// Premise: the variable points at a real file.
    /// Expectation: that exact path comes back, trimmed of surrounding spaces.
    /// A failure here means a correct fixture is still skipped.
    #[test]
    fn a_real_fixture_is_used_verbatim() {
        let dir = crate::engine::scratch::root("selftest");
        let iso = dir.join("fixture.iso");
        std::fs::write(&iso, b"x").unwrap();

        let resolved = resolve_test_iso(&format!("  {}  ", iso.display())).unwrap();

        assert_eq!(resolved, iso);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Premise: the suite's own folders are asked for directly, with no explicit folder in between.
    /// Expectation: they sit under `<work_dir>\banape\_Factory_`, the transient work root, and not
    /// under the folder the journal and the config live in.
    /// A failure here means a suite run leaves mounts and extracted images in the data folder or the
    /// system temp folder, and nothing else in the suite would notice: every case passes its own
    /// folder, so the production root could move and stay green.
    #[test]
    fn the_self_test_folders_live_under_the_work_root() {
        let root = factory_root();
        assert_eq!(
            root,
            crate::paths::work_dir().join("banape").join("_Factory_")
        );
        assert!(
            !root.starts_with(crate::paths::state_dir()),
            "{}",
            root.display()
        );
    }

    /// Premise: the case runner is asked to skip, which is what a missing fixture produces.
    /// Expectation: the case keeps its name, is counted as skipped, and its body never runs.
    /// A failure here means a skip is counted as a pass, or the body still touches the machine.
    #[test]
    fn a_skipped_case_keeps_its_name_and_does_not_run() {
        let log = |_: &str, _: &str| {};
        let cases = CaseRunner::skipping(&log, "BANAPE_TEST_ISO is not set");
        let mut ran = false;

        let result = cases.run("ISO file exists", "mount", || {
            ran = true;
            Ok("should not reach here".to_string())
        });

        assert!(!ran);
        assert_eq!(cases.skipped.get(), 1);
        assert_eq!(cases.passed.get(), 0);
        assert_eq!(cases.failed.get(), 0);
        assert!(!result.passed);
        assert_eq!(result.name, "ISO file exists");
        assert!(result.message.starts_with("SKIP:"), "{}", result.message);
    }

    /// Premise: the hive loaded, and the `reg unload` that follows is refused (the key is held
    /// open, or the token is not elevated enough), with a Chinese first line and an English stack
    /// of repeats below it.
    /// Expectation: the case fails and quotes the first line; nothing says the key came off.
    /// A failure here means a case reports PASS while `HKLM\BanaPE_Test_Suite` stays loaded: the
    /// residue is invisible to whoever reads the report.
    #[test]
    fn an_unload_that_fails_is_not_reported_as_a_success() {
        let refused = "Command failed: reg unload HKLM\\BanaPE_Test_Suite (exit 1)\n找不到指定的注册表项。\n再次失败";

        let outcome = hive_roundtrip_outcome("HKLM\\BanaPE_Test_Suite", Err(refused.to_string()));

        let reason = outcome.unwrap_err();
        assert!(reason.contains("找不到指定的注册表项"), "{reason}");
        assert!(
            !reason.contains("再次失败"),
            "one line, not the repeat: {reason}"
        );
        assert!(!reason.contains("successfully"), "{reason}");
    }

    /// Premise: the load and the unload both returned 0.
    /// Expectation: the case passes and names the key it proved clean.
    /// A failure here means a working unload is reported as a failure.
    #[test]
    fn an_unload_that_works_reports_the_key() {
        let text = hive_roundtrip_outcome("HKLM\\BanaPE_Test_Suite", Ok(())).unwrap();
        assert!(text.contains("HKLM\\BanaPE_Test_Suite"), "{text}");
    }

    /// Premise: `reg query ... /v CurrentBuild` exited 0 but printed no `REG_SZ` value - the key
    /// exists without the value, or the answer was truncated.
    /// Expectation: the case fails, quoting what came back, instead of "build info may vary".
    /// A failure here means the case never checks the thing its name claims, so a broken hive
    /// reads as a pass.
    #[test]
    fn a_query_without_a_build_number_fails_instead_of_hedging() {
        for empty_answer in [
            "",
            "    CurrentBuild    REG_BINARY    AABB",
            "ERROR: 值不存在",
        ] {
            let reason = build_from_query(empty_answer).unwrap_err();
            assert!(reason.contains("no CurrentBuild value"), "{reason}");
        }
    }

    /// Premise: the query printed the value the case is named after.
    /// Expectation: the number comes back, from the `REG_SZ` line only.
    /// A failure here means a good answer is reported as a failure.
    #[test]
    fn a_query_with_a_build_number_returns_it() {
        let answer = "HKEY_LOCAL_MACHINE\\BanaPE_Test_Query\\Microsoft\\Windows NT\\CurrentVersion\r\n    CurrentBuild    REG_SZ    26100\r\n\r\n";
        assert_eq!(build_from_query(answer).unwrap(), "26100");
    }

    /// Stands in for `reg` / `winrm`: one canned answer per command, and every call recorded, so a
    /// test can prove what reached the machine and what the case made of the answer.
    #[derive(Default)]
    struct FakeTools {
        /// Answers for `reg load`, `reg unload`, `winrm enumerate`, `winrm get`, in that order.
        answers: std::cell::RefCell<Vec<(Option<i32>, &'static str)>>,
        calls: std::cell::RefCell<Vec<String>>,
    }

    impl FakeTools {
        fn with_answers(answers: Vec<(Option<i32>, &'static str)>) -> Self {
            Self {
                answers: std::cell::RefCell::new(answers),
                calls: std::cell::RefCell::new(Vec::new()),
            }
        }
    }

    impl RunsCommands for FakeTools {
        fn run_for_code(
            &self,
            tool: &str,
            args: &[String],
            _admin: bool,
            _timeout: std::time::Duration,
        ) -> Result<(Option<i32>, String), String> {
            self.calls
                .borrow_mut()
                .push(format!("{tool} {}", args.join(" ")));
            let mut answers = self.answers.borrow_mut();
            match answers.is_empty() {
                true => Err(format!("no answer prepared for `{tool}`")),
                false => {
                    let (code, output) = answers.remove(0);
                    Ok((code, output.to_string()))
                }
            }
        }

        fn run_script(&self, script: &str) -> Result<(), String> {
            Err(format!("no script expected: {script}"))
        }
    }

    /// Premise: `reg load` exits 0 but `reg unload` is refused - the hive is loaded and will not
    /// come off, which is the state the old `let _ =` reported as "loaded and unloaded successfully".
    /// Expectation: the case fails with the tool's own first line; every call is a `reg` call, and
    /// no wording of success appears anywhere in the answer.
    /// A failure here means the case passes while `HKLM\BanaPE_Test_*` is still loaded.
    #[test]
    fn a_roundtrip_whose_unload_is_refused_fails_at_the_call_site() {
        let tools = FakeTools::with_answers(vec![
            (Some(0), ""),
            (Some(1), "错误: 无法删除该注册表项。\n第二次尝试"),
        ]);
        let hive = crate::engine::scratch::root("selftest").join("SYSTEM");

        let reason = hive_roundtrip(&tools, "HKLM\\BanaPE_Test_Suite", &hive).unwrap_err();

        assert!(reason.contains("无法删除该注册表项"), "{reason}");
        assert!(!reason.contains("successfully"), "{reason}");
        assert!(!reason.contains("成功"), "{reason}");
        assert_eq!(
            *tools.calls.borrow(),
            vec![
                format!("reg load HKLM\\BanaPE_Test_Suite {}", hive.display()),
                "reg unload HKLM\\BanaPE_Test_Suite".to_string(),
            ],
            "load then unload, nothing else"
        );
    }

    /// Premise: the hive loads and unloads cleanly.
    /// Expectation: the case passes and names the key.
    /// A failure here means a working roundtrip is reported as broken.
    #[test]
    fn a_roundtrip_that_works_passes_at_the_call_site() {
        let tools = FakeTools::with_answers(vec![(Some(0), ""), (Some(0), "")]);
        let hive = crate::engine::scratch::root("selftest").join("SYSTEM");

        let text = hive_roundtrip(&tools, "HKLM\\BanaPE_Test_Suite", &hive).unwrap();
        assert!(text.contains("HKLM\\BanaPE_Test_Suite"), "{text}");
    }

    /// Premise: `winrm enumerate` fails with a message that is not English ("错误: ..." has no
    /// `error`), which is what a Chinese Windows prints.
    /// Expectation: the case fails on the exit code; the localized text never earns a pass.
    /// A failure here means every refusal on a non-English Windows is reported as accepted.
    #[test]
    fn a_winrm_failure_whose_text_is_not_english_still_fails() {
        let enumerate = FakeTools::with_answers(vec![(Some(1), "错误: 无法完成操作。")]);
        let exe = std::path::Path::new(r"X:\Windows\System32\winrm.exe");
        let reason = winrm_enumerate(&enumerate, exe).unwrap_err();
        assert!(reason.contains("exit 1"), "{reason}");
        assert!(reason.contains("无法完成操作"), "{reason}");

        let wmi = FakeTools::with_answers(vec![(Some(1), "错误: 拒绝访问。")]);
        let reason = winrm_wmi(&wmi, exe).unwrap_err();
        assert!(reason.contains("exit 1"), "{reason}");
        assert!(reason.contains("拒绝访问"), "{reason}");
    }

    /// Premise: both winrm queries exit 0 and answer with output.
    /// Expectation: both cases pass, and the answer becomes the detail line.
    /// A failure here means a machine whose winrm works reports failures.
    #[test]
    fn a_winrm_answer_that_worked_passes() {
        let exe = std::path::Path::new(r"X:\Windows\System32\winrm.exe");
        let enumerate = FakeTools::with_answers(vec![(Some(0), "OS: Windows")]);
        let text = winrm_enumerate(&enumerate, exe).unwrap();
        assert!(text.contains("Windows"), "{text}");

        let wmi = FakeTools::with_answers(vec![(Some(0), "Caption=Windows")]);
        let text = winrm_wmi(&wmi, exe).unwrap();
        assert!(text.contains("exit 0"), "{text}");
    }

    /// Premise: Windows is installed somewhere other than `C:`, so `%SystemRoot%` is that folder.
    /// Expectation: the host files the cleanup phase checks are resolved under the given folder.
    /// A failure here means a literal `C:\Windows` is back: on such a machine the suite reports
    /// "CRITICAL: Local path missing" and blames the build for a path it never touched.
    #[test]
    fn the_critical_host_files_follow_the_windows_folder() {
        let paths = critical_host_paths(std::path::Path::new(r"D:\Windows"));
        assert_eq!(
            paths[0],
            std::path::PathBuf::from(r"D:\Windows\System32\config\SYSTEM")
        );
        assert_eq!(
            paths[1],
            std::path::PathBuf::from(r"D:\Windows\System32\drivers\etc\hosts")
        );
    }
}
