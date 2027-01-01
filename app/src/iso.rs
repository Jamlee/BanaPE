//! ISO sources for step 1 (SPEC 6.1). The engine reads a media root and joins
//! `sources\boot.wim`, so an `.iso` has to become a drive first. Windows only attaches an
//! image from an administrator token, so attaching runs through one elevated, hidden
//! PowerShell child. Detaching never does: switching the source and closing the window are
//! user actions that must not raise a UAC prompt, so `unmount` with `Elevation::Silent` runs
//! `Dismount-DiskImage` unelevated and reports an image it could not detach instead of asking
//! again. Everything else in step 1 — probing, counting images, the notice copy — stays
//! in-process and testable without a window.

use banape_core::engine::decode_console_output;
use banape_core::engine::journal::{Journal, Kind, build_session_id};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Windows PowerShell 5.1: present on every supported Windows, unlike `pwsh`.
const POWERSHELL: &str = "powershell.exe";
/// Hard ceiling for one unelevated PowerShell helper. A missing DLL error dialog used to block
/// the parent forever; the child is killed and the caller gets a clear error at this deadline.
const POWERSHELL_TIMEOUT: Duration = Duration::from_secs(90);
/// Deadline inside the elevated wrapper. Once running, it owns its work child and kills it by
/// PID; UAC confirmation happens before this clock starts, so the outer timeout can still fire
/// first and the outer kill reaches only the outer PowerShell, leaving the wrapper's scratch
/// files for it to finish safely.
const ELEVATED_WORK_TIMEOUT: Duration = Duration::from_secs(60);
/// Windows error code returned when the user declines a UAC consent prompt.
const ERROR_CANCELLED: i32 = 1223;
/// Total budget for waiting for a volume letter after an attach.
const MOUNT_POLL_BUDGET_MS: u64 = 20_000;
/// Shorter budget when an attach race may already have left a letter behind.
const MOUNT_POLL_RACE_BUDGET_MS: u64 = 5_000;
/// Backoff schedule: 100 ms, 250 ms, then 500 ms until the budget is spent.
const MOUNT_POLL_BACKOFF_MS: [u64; 3] = [100, 250, 500];
/// How long Windows gets to open a lettered volume root before it is treated as shut.
const MOUNT_ROOT_ATTEMPTS: u32 = 40;
const MOUNT_ROOT_SLEEP_MS: u64 = 100;

/// The interpreter the elevated child runs. `Start-Process -FilePath` does not expand
/// environment variables, so the path is built from `SystemRoot` here instead of travelling as
/// `%SystemRoot%\...` (which fails with "cannot find the file specified").
fn powershell_exe() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe")
}

/// True for a path whose extension is `.iso` in any case: an image, not a folder.
pub fn is_iso(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("iso"))
}

/// Runs one script and returns its trimmed stdout. Non-interactive stdin, no console window,
/// and a hard timeout: a spawned child that hangs is killed and reported instead of freezing
/// the UI. A non-zero exit with no output is an error carrying whatever the child wrote.
fn run(script: &str) -> Result<String, String> {
    run_with_timeout(script, POWERSHELL_TIMEOUT)
}

/// A failed script run: Windows exit code, when a process existed, plus the text for the log.
struct ScriptFailure {
    message: String,
    exit_code: Option<i32>,
}

fn run_with_timeout(script: &str, timeout: Duration) -> Result<String, String> {
    run_with_status(script, timeout).map_err(|failure| failure.message)
}

fn run_with_status(script: &str, timeout: Duration) -> Result<String, ScriptFailure> {
    let mut command = Command::new(POWERSHELL);
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|error| ScriptFailure {
        message: format!("{POWERSHELL}: {error}"),
        exit_code: None,
    })?;
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = stdout_pipe {
            let _ = std::io::Read::read_to_end(&mut pipe, &mut bytes);
        }
        bytes
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = stderr_pipe {
            let _ = std::io::Read::read_to_end(&mut pipe, &mut bytes);
        }
        bytes
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ScriptFailure {
                        message: format!(
                            "{POWERSHELL} timed out after {:.1} s; the child was killed",
                            timeout.as_secs_f64()
                        ),
                        exit_code: None,
                    });
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ScriptFailure {
                    message: format!("{POWERSHELL}: {error}"),
                    exit_code: None,
                });
            }
        }
    };
    let stdout_bytes = stdout_reader.join().unwrap_or_default();
    let stderr_bytes = stderr_reader.join().unwrap_or_default();
    let stdout = decode_console_output(&stdout_bytes).trim().to_string();
    if status.success() {
        return Ok(stdout);
    }
    let stderr = decode_console_output(&stderr_bytes).trim().to_string();
    Err(ScriptFailure {
        message: if stderr.is_empty() { stdout } else { stderr },
        exit_code: status.code(),
    })
}

/// A path as a PowerShell single-quoted literal (an apostrophe is doubled).
fn ps_path(path: &Path) -> String {
    path.display().to_string().replace('\'', "''")
}

/// A drive letter exactly as Windows reported it, without stray whitespace. The shared console
/// decoder already strips a leading UTF-8 byte-order mark; this helper keeps the same guard for
/// direct callers, because a BOM left in place turns `F:` into a path that never opens, which
/// reads as "the volume did not open" on a healthy image.
fn clean_letter(text: &str) -> String {
    text.trim_start_matches('\u{feff}').trim().to_string()
}

/// What Windows already had attached for this image before BanaPE touched it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MountState {
    attached: bool,
    drive_letter: String,
    device_number: Option<u32>,
}

/// Reads the one-line `attached|letter|disk-number` answer from PowerShell.
fn parse_mount_state(raw: &str) -> MountState {
    let text = clean_letter(raw);
    let line = text.lines().next().unwrap_or("").trim();
    let parts: Vec<&str> = line.split('|').collect();
    if parts.len() >= 3 && parts[0] == "1" {
        MountState {
            attached: true,
            drive_letter: parts[1].trim().to_string(),
            device_number: parts[2].trim().parse().ok(),
        }
    } else {
        MountState {
            attached: false,
            drive_letter: String::new(),
            device_number: None,
        }
    }
}

/// The image's current mount state, including whether it was already attached and its disk
/// number, so a failed attach never detaches an image the user had attached before BanaPE.
fn mount_state(iso: &Path) -> MountState {
    let script = format!(
        "$d = Get-DiskImage -ImagePath '{path}' -ErrorAction SilentlyContinue; \
         if ($d -and $d.Attached) {{ \
             $letter = ''; $number = ''; \
             try {{ $v = $d | Get-Volume; if ($v -and $v.DriveLetter) {{ $letter = [string]$v.DriveLetter }} }} catch {{}}; \
             try {{ $disk = $d | Get-Disk; if ($disk) {{ $number = [string]$disk.Number }} }} catch {{}}; \
             Write-Output ('1|' + $letter + '|' + $number) \
         }} else {{ Write-Output '0||' }}",
        path = ps_path(iso),
    );
    parse_mount_state(&run(&script).unwrap_or_default())
}

/// The drive letter Windows attached this image to, or empty when it is not attached.
/// `Get-DiskImage` and `Get-Volume` are read-only, so this works without elevation.
fn drive_letter(iso: &Path) -> String {
    let state = mount_state(iso);
    if state.attached {
        state.drive_letter
    } else {
        String::new()
    }
}

/// Scratch root for the private directory one elevated attach run exchanges with its child.
/// Repository rule: scratch files live under A:\tmp, never on the C: drive.
const ISO_SCRATCH_DIR: &str = r"A:\tmp\banape\iso";
/// Prefix for a run's private directory. Only directories with this prefix are touched by GC.
const SCRATCH_RUN_PREFIX: &str = "banape-iso-run-";
/// How old an abandoned run directory must be before startup GC collects it. A timed-out parent
/// may have left an elevated wrapper alive until its own deadline, so this leaves ample time for
/// the wrapper to finish before its directory is removed.
const SCRATCH_GC_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// Creates the scratch directory and reports the failure instead of silently skipping it.
fn ensure_scratch_dir(dir: &Path) -> Result<(), AttachFailure> {
    std::fs::create_dir_all(dir).map_err(|error| {
        AttachFailure::Failed(format!("scratch directory {}: {error}", dir.display()))
    })
}

fn scratch_stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// One private directory per elevated run, named by process id and call stamp.
fn scratch_run_dir(root: &Path, stamp: u128) -> PathBuf {
    root.join(format!(
        "{SCRATCH_RUN_PREFIX}{}-{stamp}",
        std::process::id()
    ))
}

/// The three files one elevated run exchanges with its child, all inside that run directory.
fn scratch_run_files(run_dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    (
        run_dir.join("work.ps1"),
        run_dir.join("script.ps1"),
        run_dir.join("result.txt"),
    )
}

/// Writes one scratch file and reports the failure with its role and path.
fn write_scratch(path: &Path, contents: &str, role: &str) -> Result<(), AttachFailure> {
    std::fs::write(path, contents)
        .map_err(|error| AttachFailure::Failed(format!("{role} {}: {error}", path.display())))
}

/// Removes run directories older than `max_age`; an active run has a fresh directory timestamp,
/// and unrelated entries under the root are left alone.
fn gc_stale_scratch_dirs(root: &Path, now: SystemTime, max_age: Duration) -> Vec<PathBuf> {
    let mut removed = Vec::new();
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                eprintln!(
                    "[iso] could not scan scratch directory {}: {error}",
                    root.display()
                );
            }
            return removed;
        }
    };
    for entry in entries.flatten() {
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with(SCRATCH_RUN_PREFIX)
        {
            continue;
        }
        let path = entry.path();
        let metadata = match entry.metadata() {
            Ok(metadata) if metadata.is_dir() => metadata,
            _ => continue,
        };
        let modified = metadata.modified().unwrap_or(UNIX_EPOCH);
        let age = now.duration_since(modified).unwrap_or_default();
        if age < max_age {
            continue;
        }
        match std::fs::remove_dir_all(&path) {
            Ok(()) => removed.push(path),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => eprintln!(
                "[iso] could not remove stale scratch directory {}: {error}",
                path.display()
            ),
        }
    }
    removed.sort();
    removed
}

/// The single log record that names every directory removed by startup GC.
fn scratch_gc_record(removed: &[PathBuf]) -> Option<String> {
    if removed.is_empty() {
        return None;
    }
    let paths: Vec<String> = removed
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    Some(format!(
        "[iso] removed stale scratch directories: {}",
        paths.join(", ")
    ))
}

/// The outer launch waits for its elevated wrapper to exit; an `Ok` result therefore confirms
/// that the wrapper finished. Any `Err` can be a timeout that killed only the outer PowerShell
/// while the wrapper still runs, so the run directory is kept for startup GC.
fn launch_confirmed_finished(status: &Result<String, ScriptFailure>) -> bool {
    status.is_ok()
}

/// Removes one run directory only after its launched process is confirmed finished.
fn remove_finished_scratch_run(run_dir: &Path) {
    match std::fs::remove_dir_all(run_dir) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => eprintln!(
            "[iso] could not remove scratch directory {}: {error}",
            run_dir.display()
        ),
        _ => {}
    }
}

/// The script the elevated wrapper's work child runs: `body` writes its answer through `Save`.
fn elevated_work_script(body: &str, result: &Path) -> String {
    format!(
        "\u{feff}$ErrorActionPreference = 'Stop'\n\
         $result = '{result}'\n\
         $utf8 = New-Object Text.UTF8Encoding($false)\n\
         function Save([object] $text) {{ [IO.File]::WriteAllText($result, [string] $text, $utf8) }}\n\
         try {{\n{body}\n}} catch {{\n  Save ('ERR ' + $_.Exception.Message)\n  exit 1\n}}\n",
        result = ps_path(result),
    )
}

/// The elevated wrapper: it starts its work child, waits for it, and on its own deadline kills
/// that child by PID and waits for it to exit. If the outer timeout fires first, only the outer
/// PowerShell dies; this wrapper may still open or finish its scripts, so the run directory stays
/// on disk until startup GC collects it later.
fn elevated_wrapper_script(work: &Path, result: &Path, timeout_secs: u64) -> String {
    format!(
        "\u{feff}$ErrorActionPreference = 'Stop'\n\
         $result = '{result}'\n\
         $utf8 = New-Object Text.UTF8Encoding($false)\n\
         function Save([object] $text) {{ [IO.File]::WriteAllText($result, [string] $text, $utf8) }}\n\
         try {{\n\
         \x20 $work = Start-Process -FilePath '{exe}' -PassThru -WindowStyle Hidden \
         -ArgumentList @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File','{work}')\n\
         \x20 $deadline = (Get-Date).AddSeconds({timeout_secs})\n\
         \x20 while (-not $work.WaitForExit(100)) {{\n\
         \x20     if ((Get-Date) -ge $deadline) {{\n\
         \x20         try {{ Stop-Process -Id $work.Id -Force -ErrorAction Stop }} catch {{}}\n\
         \x20         try {{ Wait-Process -Id $work.Id -Timeout 10 -ErrorAction SilentlyContinue }} catch {{}}\n\
         \x20         Save 'ERR elevated command timed out'\n\
         \x20         exit 1\n\
         \x20     }}\n\
         \x20 }}\n\
         \x20 if ($work.ExitCode -ne 0 -and -not (Test-Path -LiteralPath $result)) {{\n\
         \x20     Save ('ERR elevated command exited with code ' + $work.ExitCode)\n\
         \x20 }}\n\
         \x20 exit $work.ExitCode\n\
         }} catch {{\n\
         \x20 Save ('ERR ' + $_.Exception.Message)\n\
         \x20 exit 1\n\
         }}\n",
        result = ps_path(result),
        exe = ps_path(Path::new(&powershell_exe())),
        work = ps_path(work),
        timeout_secs = timeout_secs,
    )
}

/// The outer PowerShell line that starts the elevated wrapper. On a refused consent prompt,
/// `Start-Process -Verb RunAs` throws a Win32 exception carrying `ERROR_CANCELLED` (1223); walk
/// the exception chain and exit with that Windows code so Rust can classify it without reading
/// localized text.
fn elevated_launch_script(script: &Path) -> String {
    format!(
        "$ErrorActionPreference = 'Stop'; try {{ \
         $p = Start-Process -FilePath '{exe}' -Verb RunAs -PassThru -Wait -WindowStyle Hidden \
         -ArgumentList @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File','{script}'); \
         exit $p.ExitCode }} catch {{ \
         [Console]::Error.WriteLine($_.Exception.Message); \
         $code = 1; $ex = $_.Exception; \
         while ($ex) {{ \
           if (($ex.HResult -band 0xFFFF) -eq {cancelled}) {{ $code = {cancelled}; break }} \
           if ($ex -is [System.ComponentModel.Win32Exception] -and $ex.NativeErrorCode -ne 0) {{ $code = $ex.NativeErrorCode; break }} \
           $ex = $ex.InnerException \
         }}; \
         exit $code }}",
        exe = ps_path(Path::new(&powershell_exe())),
        script = ps_path(script),
        cancelled = ERROR_CANCELLED,
    )
}

/// Runs `body` in one elevated, hidden wrapper and returns what its work child saved as the
/// result. Both scripts travel as UTF-8 BOM files so a non-ASCII image path survives the trip
/// (PowerShell 5.1 reads a BOM-less `.ps1` in the ANSI code page), and the child writes its own
/// result file because `Start-Process -Verb RunAs` cannot redirect stdout.
fn run_elevated(body: &str) -> Result<String, AttachFailure> {
    run_elevated_in(Path::new(ISO_SCRATCH_DIR), body, run_with_status)
}

/// The tested body of `run_elevated`: scratch files stay in one private directory under `dir`,
/// and a launch failure is supplied by the caller so unit tests can cover cleanup and directory
/// guards without UAC.
fn run_elevated_in(
    dir: &Path,
    body: &str,
    launch: impl FnOnce(&str, Duration) -> Result<String, ScriptFailure>,
) -> Result<String, AttachFailure> {
    ensure_scratch_dir(dir)?;
    let removed = gc_stale_scratch_dirs(dir, SystemTime::now(), SCRATCH_GC_MAX_AGE);
    if let Some(record) = scratch_gc_record(&removed) {
        eprintln!("{record}");
    }
    let run_dir = scratch_run_dir(dir, scratch_stamp());
    ensure_scratch_dir(&run_dir)?;
    let (work, script, result) = scratch_run_files(&run_dir);
    write_scratch(&work, &elevated_work_script(body, &result), "work script")?;
    write_scratch(
        &script,
        &elevated_wrapper_script(&work, &result, ELEVATED_WORK_TIMEOUT.as_secs()),
        "script",
    )?;
    // The outer child turns a failed launch into a non-zero exit, so `run_status` can report why
    // instead of returning an empty success.
    let launch_script = elevated_launch_script(&script);
    let status = launch(&launch_script, POWERSHELL_TIMEOUT);
    let printed = std::fs::read(&result)
        .map(|bytes| clean_letter(&decode_console_output(&bytes)))
        .unwrap_or_default();
    if launch_confirmed_finished(&status) {
        remove_finished_scratch_run(&run_dir);
    } else {
        eprintln!(
            "[iso] kept scratch directory {} after an unconfirmed launch",
            run_dir.display()
        );
    }
    // The child reports a failure either by saving `ERR <reason>` or by dying before it could,
    // in which case the launch error is all there is.
    if let Some(reason) = printed.strip_prefix("ERR ") {
        return Err(AttachFailure::Failed(reason.to_string()));
    }
    if printed == NO_LETTER {
        return Err(AttachFailure::NoLetter);
    }
    match status {
        Ok(_) => Ok(printed),
        Err(failure) if printed.is_empty() => {
            if failure.exit_code == Some(ERROR_CANCELLED) {
                eprintln!(
                    "[iso] administrator prompt declined (exit code {ERROR_CANCELLED}): {}",
                    failure.message
                );
            }
            let message = if failure.message.is_empty() {
                "the elevated child failed".to_string()
            } else {
                failure.message
            };
            Err(classify_exit(failure.exit_code, &message))
        }
        Err(_) => Ok(printed),
    }
}

/// Whether a disk-image shell-out may ask Windows for an administrator token. Attaching
/// always does; detaching never should. The mode is part of the call so a new call site has
/// to say what it wants instead of inheriting a UAC prompt from the helper it happens to use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Elevation {
    /// Run unelevated only: no `RunAs`, no retry, no prompt.
    Silent,
    /// One elevated, hidden child; Windows shows its consent prompt unless the app already
    /// runs as administrator.
    Prompt,
}

/// A silent detach was refused and the image is still attached. Carries Windows' own reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StillMounted(pub String);

/// How one shell-out is launched. Split from the launch itself so the unit test can pin that
/// `Elevation::Silent` never selects the elevated path.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Launch {
    Direct,
    Elevated,
}

fn launch_for(mode: Elevation) -> Launch {
    match mode {
        Elevation::Silent => Launch::Direct,
        Elevation::Prompt => Launch::Elevated,
    }
}

/// How the elevated launch failed. Only `ERROR_CANCELLED` (1223) means the
/// user declined the UAC prompt; Windows' localized wording is carried for the log, never used
/// to decide the verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
enum AttachFailure {
    Cancelled,
    NoLetter,
    Failed(String),
}

impl AttachFailure {
    fn message(self) -> String {
        match self {
            AttachFailure::Cancelled => "the administrator prompt was declined".to_string(),
            AttachFailure::NoLetter => NO_LETTER.to_string(),
            AttachFailure::Failed(reason) => reason,
        }
    }
}

/// Runs `body` the way `mode` allows.
fn run_for(body: &str, mode: Elevation) -> Result<String, String> {
    match launch_for(mode) {
        Launch::Direct => run(body),
        Launch::Elevated => run_elevated(body).map_err(AttachFailure::message),
    }
}

/// Runs an attach body the way `mode` allows, keeping the typed failure so a declined UAC
/// prompt stays distinct from a generic Windows error.
fn run_attach_for(body: &str, mode: Elevation) -> Result<String, AttachFailure> {
    match launch_for(mode) {
        Launch::Direct => run(body).map_err(AttachFailure::Failed),
        Launch::Elevated => run_elevated(body),
    }
}

/// The PowerShell body that detaches `iso`: one plain `Dismount-DiskImage` call. Kept separate
/// so the unit test can assert the text that travels to the shell carries no elevation verb.
fn dismount_script(iso: &Path) -> String {
    format!(
        "Dismount-DiskImage -ImagePath '{}' | Out-Null",
        ps_path(iso)
    )
}

/// The PowerShell body that attaches `iso`, polls for its volume letter with a bounded backoff
/// (100 -> 250 -> 500 ms, at most 20 seconds), and detaches its own attach before reporting
/// `NOLETTER`. The pre-mount state is checked by Rust before this body runs, so this body is
/// only ever reached for an image that was not attached before BanaPE.
fn mount_script_body(iso: &Path) -> String {
    format!(
        "  $d = Mount-DiskImage -ImagePath '{path}' -PassThru\n\
         \x20 $letter = ''\n\
         \x20 $attached = $false\n\
         \x20 if ($d) {{ $attached = $true }}\n\
         \x20 $clock = [Diagnostics.Stopwatch]::StartNew()\n\
         \x20 $delay = {first}\n\
         \x20 while ($letter -eq '' -and [int]$clock.ElapsedMilliseconds -lt {budget}) {{\n\
         \x20     $remaining = {budget} - [int]$clock.ElapsedMilliseconds\n\
         \x20     if ($remaining -le 0) {{ break }}\n\
         \x20     $wait = [int][Math]::Min($delay, $remaining)\n\
         \x20     Start-Sleep -Milliseconds $wait\n\
         \x20     $v = $d | Get-Volume\n\
         \x20     if ($v -and $v.DriveLetter) {{ $letter = [string]$v.DriveLetter; break }}\n\
         \x20     if ($delay -eq {first}) {{ $delay = {second} }} elseif ($delay -eq {second}) {{ $delay = {third} }}\n\
         \x20 }}\n\
         \x20 if ($letter -eq '') {{\n\
         \x20     if ($attached) {{ try {{ Dismount-DiskImage -ImagePath '{path}' | Out-Null }} catch {{}} }}\n\
         \x20     Save '{no_letter}'\n\
         \x20     exit 1\n\
         \x20 }}\n\
         \x20 Save $letter",
        path = ps_path(iso),
        first = MOUNT_POLL_BACKOFF_MS[0],
        second = MOUNT_POLL_BACKOFF_MS[1],
        third = MOUNT_POLL_BACKOFF_MS[2],
        budget = MOUNT_POLL_BUDGET_MS,
        no_letter = NO_LETTER,
    )
}

/// Why an attach did not yield a media root. The three cases carry different truths, so the
/// app shows three different notices instead of one guess: a declined consent prompt is not a
/// Windows failure, and an image Windows attached but never lettered is not a permission problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MountError {
    /// Windows asked for an administrator token and the answer was no, so nothing was attached.
    Cancelled,
    /// Windows attached the image but never handed out a drive letter; the image was detached
    /// again before reporting, so no image is left behind.
    NoLetter,
    /// The attach failed for any other reason. Carries Windows' own wording for the log.
    Failed(String),
}

impl std::fmt::Display for MountError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MountError::Cancelled => write!(formatter, "the administrator prompt was declined"),
            MountError::NoLetter => {
                write!(
                    formatter,
                    "Windows attached the image but reported no drive letter"
                )
            }
            MountError::Failed(reason) => write!(formatter, "{reason}"),
        }
    }
}

/// The sentinel the elevated child saves when it attached an image and then found no letter,
/// after detaching it again. Chosen so it can never be mistaken for a drive letter.
const NO_LETTER: &str = "NOLETTER";

/// Reads a failed elevated launch as one of the attach truths. A UAC decline is decided only
/// by Windows' exit code `ERROR_CANCELLED` (1223); the message is kept verbatim for the log.
fn classify_exit(exit_code: Option<i32>, message: &str) -> AttachFailure {
    if exit_code == Some(ERROR_CANCELLED) {
        AttachFailure::Cancelled
    } else {
        AttachFailure::Failed(message.to_string())
    }
}

/// The single boundary between mount control flow and Windows. Tests substitute a fake backend
/// to exercise delayed letters, missing letters, ownership and rollback without a real image.
trait MountBackend {
    fn pre_state(&mut self, iso: &Path) -> MountState;
    fn drive_letter(&mut self, iso: &Path) -> String;
    fn attach(&mut self, iso: &Path) -> Result<String, AttachFailure>;
    fn root_opens(&mut self, root: &Path) -> bool;
    fn sleep_ms(&mut self, millis: u64);
    fn dismount(&mut self, iso: &Path) -> Result<(), StillMounted>;
    fn record_mount(&mut self, iso: &Path) -> Result<(), String>;
    fn release_mount(&mut self, iso: &Path) -> Result<(), String>;
}

/// The real backend: PowerShell for attach/query/detach and the per-user journal for ownership.
struct ShellBackend {
    journal: Journal,
    session: String,
}

impl ShellBackend {
    fn new() -> Self {
        Self {
            journal: Journal::open_default(),
            session: build_session_id(),
        }
    }

    fn journal_id(iso: &Path) -> String {
        iso.to_string_lossy().into_owned()
    }
}

impl MountBackend for ShellBackend {
    fn pre_state(&mut self, iso: &Path) -> MountState {
        mount_state(iso)
    }

    fn drive_letter(&mut self, iso: &Path) -> String {
        drive_letter(iso)
    }

    fn attach(&mut self, iso: &Path) -> Result<String, AttachFailure> {
        run_attach_for(&mount_script_body(iso), Elevation::Prompt)
    }

    fn root_opens(&mut self, root: &Path) -> bool {
        std::fs::read_dir(root).is_ok()
    }

    fn sleep_ms(&mut self, millis: u64) {
        std::thread::sleep(Duration::from_millis(millis));
    }

    fn dismount(&mut self, iso: &Path) -> Result<(), StillMounted> {
        unmount_raw(iso, Elevation::Silent)
    }

    fn record_mount(&mut self, iso: &Path) -> Result<(), String> {
        self.journal
            .record(Kind::Iso, &Self::journal_id(iso), &self.session)
    }

    fn release_mount(&mut self, iso: &Path) -> Result<(), String> {
        self.journal.release(Kind::Iso, &Self::journal_id(iso))
    }
}

/// Polls `backend.drive_letter` using the 100 -> 250 -> 500 ms backoff within `budget_ms`.
fn poll_letter<B: MountBackend>(backend: &mut B, iso: &Path, budget_ms: u64) -> String {
    let mut elapsed = 0u64;
    let mut step = 0usize;
    while elapsed < budget_ms {
        let delay = MOUNT_POLL_BACKOFF_MS[step.min(MOUNT_POLL_BACKOFF_MS.len() - 1)];
        let wait = delay.min(budget_ms - elapsed);
        backend.sleep_ms(wait);
        elapsed += wait;
        let found = clean_letter(&backend.drive_letter(iso));
        if !found.is_empty() {
            return found;
        }
        step += 1;
    }
    String::new()
}

/// The full mount control flow against a backend. Pre-existing mounts are reused but never
/// recorded as ours and never detached on failure; an image BanaPE attached is recorded,
/// detached on every failure path, and its journal line is released once detachment succeeds.
fn mount_with<B: MountBackend>(iso: &Path, backend: &mut B) -> Result<PathBuf, MountError> {
    let pre = backend.pre_state(iso);
    let mut owned = false;
    let mut recorded = false;
    let mut letter;

    if pre.attached {
        eprintln!(
            "[iso] image already attached before BanaPE (disk {}, letter '{}'); leaving its ownership untouched",
            pre.device_number
                .map(|number| number.to_string())
                .unwrap_or_else(|| "unknown".to_string()),
            pre.drive_letter
        );
        letter = clean_letter(&pre.drive_letter);
        if letter.is_empty() {
            letter = poll_letter(backend, iso, MOUNT_POLL_RACE_BUDGET_MS);
        }
        if letter.is_empty() {
            return Err(MountError::Failed(format!(
                "Windows already had the image attached without a drive letter (disk {}); BanaPE left it attached",
                pre.device_number
                    .map(|number| number.to_string())
                    .unwrap_or_else(|| "unknown".to_string())
            )));
        }
    } else {
        match backend.attach(iso) {
            Ok(found) => {
                owned = true;
                // Record immediately after a successful attach, before probing the root, so a
                // kill during the probe still leaves the image in the journal.
                if let Err(error) = backend.record_mount(iso) {
                    match backend.dismount(iso) {
                        Ok(()) => {}
                        Err(StillMounted(reason)) => {
                            eprintln!("[iso] rollback after journal failure was refused: {reason}");
                        }
                    }
                    return Err(MountError::Failed(format!(
                        "could not record the mounted image: {error}"
                    )));
                }
                recorded = true;
                let cleaned = clean_letter(&found);
                if cleaned.is_empty() {
                    letter = poll_letter(backend, iso, MOUNT_POLL_BUDGET_MS);
                } else {
                    letter = cleaned;
                }
            }
            Err(failure) => match failure {
                AttachFailure::Cancelled => return Err(MountError::Cancelled),
                AttachFailure::NoLetter => {
                    // The elevated child detaches its own attach, but retry silently here in
                    // case that detach was refused; failure handling must not leak the image.
                    let _ = backend.dismount(iso);
                    return Err(MountError::NoLetter);
                }
                AttachFailure::Failed(message) => {
                    // An image already attached by a racing call makes the attach itself fail;
                    // the read-only query still says where it landed, so give it a short poll.
                    let found = poll_letter(backend, iso, MOUNT_POLL_RACE_BUDGET_MS);
                    if found.is_empty() {
                        return Err(MountError::Failed(message));
                    }
                    letter = found;
                }
            },
        }
    }

    if letter.is_empty() {
        if owned {
            let dismounted = backend.dismount(iso).is_ok();
            if dismounted && recorded {
                let _ = backend.release_mount(iso);
            }
        }
        return Err(MountError::NoLetter);
    }

    // Windows advertises the volume before the filesystem answers, so a probe that runs right
    // after the attach can see a drive letter whose root does not open yet. Poll the root
    // itself; a mounted image answers on the first or second try.
    let root = PathBuf::from(format!("{letter}:\\"));
    for _ in 0..MOUNT_ROOT_ATTEMPTS {
        if backend.root_opens(&root) {
            return Ok(root);
        }
        backend.sleep_ms(MOUNT_ROOT_SLEEP_MS);
    }

    // The letter exists but the volume stays shut; an image in that state is useless to step 1,
    // so detach it only when BanaPE attached it. A pre-existing mount is left untouched.
    if owned {
        match backend.dismount(iso) {
            Ok(()) => {
                if recorded {
                    let _ = backend.release_mount(iso);
                }
            }
            Err(StillMounted(reason)) => {
                eprintln!("[iso] detach after a shut volume was refused: {reason}");
                // Keep the journal line when detach fails; the next start can clear it.
            }
        }
    }
    Err(MountError::Failed(format!(
        "Windows attached the image at {letter}: but the volume did not open"
    )))
}

/// Attaches `iso` and returns the media root (`F:\`). An image that is already attached is
/// not attached twice: the existing drive is reused, which is what makes re-picking the same
/// file safe. Only an image BanaPE attached is written to the journal and detached on failure.
pub fn mount(iso: &Path) -> Result<PathBuf, MountError> {
    if !iso.is_file() {
        return Err(MountError::Failed(format!(
            "{} is not a file",
            iso.display()
        )));
    }
    let mut backend = ShellBackend::new();
    mount_with(iso, &mut backend)
}

/// Runs the raw detach command. Skips only when Windows says the image is not attached at all;
/// an attached image without a letter still needs `Dismount-DiskImage` by path.
fn unmount_raw(iso: &Path, mode: Elevation) -> Result<(), StillMounted> {
    let state = mount_state(iso);
    if !state.attached {
        return Ok(());
    }
    run_for(&dismount_script(iso), mode)
        .map(|_| ())
        .map_err(|reason| {
            if mode == Elevation::Silent {
                eprintln!(
                    "[iso] detach refused, image left attached: {} ({reason})",
                    iso.display()
                );
            }
            StillMounted(reason)
        })
}

/// Detaches `iso` only when the journal says BanaPE attached it. An image the user had mounted
/// before picking it has no `Kind::Iso` line, so this leaves it alone; an image that is not
/// attached is also a no-op.
///
/// `Elevation::Silent` runs `Dismount-DiskImage` unelevated: success detaches the image and
/// releases its journal line; a refusal (no administrator token, or the volume is busy) leaves
/// the image attached, keeps the journal line, logs a warning and returns `Err(StillMounted)` —
/// it never raises a UAC prompt and never retries elevated. Switching the source and closing the
/// window both use `Silent`. `Prompt` runs the same command through one elevated child; no app
/// path calls it.
pub fn unmount(iso: &Path, mode: Elevation) -> Result<(), StillMounted> {
    let mut journal = Journal::open_default();
    let id = ShellBackend::journal_id(iso);
    let owned = journal
        .entries()
        .iter()
        .any(|entry| entry.kind == Kind::Iso && entry.id == id);
    if !owned {
        return Ok(());
    }
    let result = unmount_raw(iso, mode);
    let release_error = if result.is_ok() {
        journal.release(Kind::Iso, &id).err()
    } else {
        None
    };
    if let Some(error) = release_error {
        eprintln!(
            "[iso] journal release failed for {}: {error}",
            iso.display()
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    // Premise: the picker can hand back a folder or a file, and only an image is mounted.
    // Expected: `.iso` in any case reads as an image; anything else stays a folder path.
    // On failure a folder would be handed to the mount shell-out, or an ISO treated as a
    // media root and probed as a directory that does not exist.
    #[test]
    fn an_iso_is_recognised_whatever_the_case() {
        assert!(is_iso(Path::new(r"D:\tmp\pe.iso")));
        assert!(is_iso(Path::new(r"D:\tmp\WIN11.ISO")));
        assert!(is_iso(Path::new("media.Iso")));
        assert!(!is_iso(Path::new(r"A:\tmp\iso-24h2")));
        assert!(!is_iso(Path::new(r"D:\tmp\pe.iso.part")));
        assert!(!is_iso(Path::new(r"F:\")));
    }

    // Premise: a chosen ISO path can carry an apostrophe (user folders often do).
    // Expected: the PowerShell literal doubles it so the script still parses.
    // On failure the mount script breaks and the user sees a parse error instead of the image.
    #[test]
    fn an_apostrophe_in_the_path_is_doubled_for_powershell() {
        assert_eq!(
            ps_path(Path::new(r"D:\O'Brien\win11.iso")),
            r"D:\O''Brien\win11.iso"
        );
        assert_eq!(ps_path(Path::new(r"D:\tmp\pe.iso")), r"D:\tmp\pe.iso");
    }

    // Premise: closing the window and switching the source must never raise a UAC prompt, so
    // the detach both paths run is the Silent one.
    // Expected: Silent launches directly (never the elevated child) and its PowerShell body is
    // one plain Dismount-DiskImage call naming no elevation verb; Prompt is the only mode that
    // selects the elevated launch.
    // On failure a refused detach would pop an administrator confirmation on the exit path,
    // which only a string-level check can see without a real image and a non-admin session.
    #[test]
    fn the_silent_detach_never_asks_for_elevation() {
        assert_eq!(launch_for(Elevation::Silent), Launch::Direct);
        assert_eq!(launch_for(Elevation::Prompt), Launch::Elevated);
        let script = dismount_script(Path::new(r"D:\O'Brien\win11.iso")).to_ascii_lowercase();
        assert!(script.contains("dismount-diskimage"));
        assert!(!script.contains("runas"));
        assert!(!script.contains("start-process"));
        assert!(!script.contains("-verb"));
    }

    // Premise: Windows can fail an elevated launch with localized wording, and the user can
    // decline the UAC prompt (Windows error 1223).
    // Expected: `classify_exit` reads only the exit code; a localized/English "canceled by the
    // user" sentence with any other code stays a generic failure with its text preserved.
    // On failure a Chinese Windows decline is misreported as a mount failure, or an ordinary
    // Windows failure is mistaken for a declined prompt.
    #[test]
    fn a_failure_is_read_as_the_truth_it_carries() {
        assert_eq!(
            classify_exit(Some(ERROR_CANCELLED), "操作被用户中断。"),
            AttachFailure::Cancelled
        );
        assert_eq!(
            classify_exit(
                Some(ERROR_CANCELLED),
                "The operation was canceled by the user."
            ),
            AttachFailure::Cancelled
        );
        assert_eq!(
            classify_exit(Some(1), "The operation was canceled by the user."),
            AttachFailure::Failed("The operation was canceled by the user.".to_string())
        );
        assert_eq!(
            classify_exit(Some(1), "操作被用户中断。"),
            AttachFailure::Failed("操作被用户中断。".to_string())
        );
        assert_eq!(
            classify_exit(Some(2), "The file is not a valid ISO image."),
            AttachFailure::Failed("The file is not a valid ISO image.".to_string())
        );
    }

    // Premise: the user clicks No on the UAC prompt; the elevated launch's outer PowerShell
    // exits with Windows ERROR_CANCELLED (1223), while the text may be in any locale.
    // Expected: launch classification and mount_with both return Cancelled; no record, detach,
    // journal release or poll occurs for an image this call never attached.
    // On failure step 1 would show "could not mount" or parse a localized word list.
    #[test]
    fn a_declined_uac_prompt_is_cancelled_by_exit_code_not_message() {
        let failure = classify_exit(Some(ERROR_CANCELLED), "操作被用户中断。");
        assert_eq!(failure, AttachFailure::Cancelled);
        let iso = Path::new(r"D:\tmp\pe.iso");
        let mut backend = FakeBackend::new();
        backend.attach_failure = Some(failure);
        let error = mount_with(iso, &mut backend).expect_err("declined prompt must fail");
        assert_eq!(error, MountError::Cancelled);
        assert_eq!(error.to_string(), "the administrator prompt was declined");
        assert_eq!(backend.records, 0);
        assert_eq!(backend.dismounts, 0);
        assert_eq!(backend.releases, 0);
        assert!(!backend.attached);
    }

    // Premise: the outer PowerShell catches Start-Process -Verb RunAs failing with UAC denied.
    // Expected: the generated launch script propagates the Windows native error code (1223) as
    // its process exit code and never matches localized wording.
    // On failure Rust sees only exit 1 and cannot separate a declined prompt from a real failure.
    #[test]
    fn the_elevated_launch_returns_the_windows_cancel_code() {
        let launch = elevated_launch_script(Path::new(r"A:\tmp\wrapper.ps1"));
        assert!(launch.contains("1223"));
        assert!(launch.contains("NativeErrorCode"));
        assert!(launch.contains("exit $code"));
        assert!(!launch.contains("canceled by the user"));
        assert!(!launch.contains("cancelled by the user"));
        assert!(!launch.contains("中断"));
    }

    // Premise: an image Windows attaches but never letters would otherwise stay attached with
    // no way to undo it without a second consent prompt.
    // Expected: the attach body detaches the image before it reports `NOLETTER`, uses the
    // 100 -> 250 -> 500 ms backoff within a 20 second budget, and the sentinel classifies as
    // `NoLetter` rather than a permission failure.
    // On failure a failed pick leaks a mounted image until the machine reboots.
    #[test]
    fn the_child_detaches_before_it_reports_a_missing_letter() {
        let body = mount_script_body(Path::new(r"D:\O'Brien\win11.iso"));
        assert!(body.contains("Dismount-DiskImage -ImagePath 'D:\\O''Brien\\win11.iso'"));
        assert!(body.contains("$delay = 100"));
        assert!(body.contains("$delay = 250"));
        assert!(body.contains("$delay = 500"));
        assert!(body.contains("20000"));
        assert!(body.contains(&format!("Save '{NO_LETTER}'")));
        let mut backend = FakeBackend::new();
        backend.attach_failure = Some(AttachFailure::NoLetter);
        let error = mount_with(Path::new(r"D:\tmp\pe.iso"), &mut backend)
            .expect_err("NOLETTER must not become a mount root");
        assert_eq!(error, MountError::NoLetter);
        assert_eq!(backend.dismounts, 1);
        assert_eq!(backend.records, 0);
        assert_eq!(backend.releases, 0);
    }

    // Premise: a delayed volume appears after two empty polls, then gets a letter.
    // Expected: mount retries with 100 -> 250 -> 500 ms backoff, records the owned mount, and
    // returns the media root without dismounting or releasing it.
    // On failure a slow image is reported as a mount failure or detached while still useful.
    #[test]
    fn a_delayed_volume_letter_becomes_a_mounted_root() {
        let iso = Path::new(r"D:\tmp\pe.iso");
        let mut backend = FakeBackend::new();
        backend.attach_found = String::new();
        backend.letters = VecDeque::from(["".to_string(), "".to_string(), "F".to_string()]);
        backend.root_opens = true;
        let root = mount_with(iso, &mut backend).expect("delayed volume must mount");
        assert_eq!(root, PathBuf::from(r"F:\"));
        assert_eq!(backend.sleeps, vec![100, 250, 500]);
        assert_eq!(backend.records, 1);
        assert_eq!(backend.releases, 0);
        assert_eq!(backend.dismounts, 0);
        assert!(backend.attached);
    }

    // Premise: Windows attaches the image but never hands out a drive letter.
    // Expected: after the bounded backoff (first delays 100, 250, 500 ms; total <= 20 s), mount
    // returns `NoLetter`, dismounts its own image, releases the journal line, and leaves
    // `drive_letter` empty.
    // On failure the image leaks on a drive letter that never existed, or an endless poll blocks.
    #[test]
    fn a_volume_that_never_appears_is_dismounted_before_returning() {
        let iso = Path::new(r"D:\tmp\pe.iso");
        let mut backend = FakeBackend::new();
        backend.attach_found = String::new();
        backend.root_opens = true;
        let error = mount_with(iso, &mut backend).expect_err("no letter must fail");
        assert_eq!(error, MountError::NoLetter);
        assert_eq!(backend.dismounts, 1);
        assert_eq!(backend.records, 1);
        assert_eq!(backend.releases, 1);
        assert!(!backend.attached, "image left attached");
        assert!(
            backend.drive_letter(iso).is_empty(),
            "drive letter left behind"
        );
        assert_eq!(&backend.sleeps[..3], &[100, 250, 500]);
        let total: u64 = backend.sleeps.iter().sum();
        assert!(
            total <= MOUNT_POLL_BUDGET_MS,
            "poll budget exceeded: {total}"
        );
    }

    // Premise: the user already mounted this image before BanaPE saw it, and its root never
    // opens.
    // Expected: mount fails without recording or detaching the user's existing mount.
    // On failure BanaPE would dismount an image it did not attach.
    #[test]
    fn a_pre_existing_mount_is_never_detached_on_failure() {
        let iso = Path::new(r"D:\tmp\pe.iso");
        let mut backend = FakeBackend::new();
        backend.state = MountState {
            attached: true,
            drive_letter: "G".to_string(),
            device_number: Some(7),
        };
        backend.attached = true;
        backend.letter = "G".to_string();
        backend.root_opens = false;
        let error = mount_with(iso, &mut backend).expect_err("shut volume must fail");
        assert!(
            matches!(error, MountError::Failed(reason) if reason.contains("volume did not open"))
        );
        assert_eq!(backend.dismounts, 0);
        assert_eq!(backend.records, 0);
        assert_eq!(backend.releases, 0);
        assert!(backend.attached);
        assert_eq!(backend.drive_letter(iso), "G");
    }

    // Premise: the elevated wrapper runs a work child that hangs past its deadline.
    // Expected: the wrapper owns the child, waits with a deadline, kills that PID directly and
    // waits for it; no process-name kill is used. The outer timeout is longer than the inner one.
    // On failure only the outer PowerShell dies and an elevated mount child keeps running.
    #[test]
    fn the_elevated_wrapper_times_out_and_kills_its_own_child_by_pid() {
        let wrapper = elevated_wrapper_script(
            Path::new(r"A:\tmp\work.ps1"),
            Path::new(r"A:\tmp\result.txt"),
            ELEVATED_WORK_TIMEOUT.as_secs(),
        );
        assert!(wrapper.contains("Start-Process"));
        assert!(wrapper.contains("$work.WaitForExit(100)"));
        assert!(wrapper.contains("AddSeconds(60)"));
        assert!(wrapper.contains("Stop-Process -Id $work.Id -Force"));
        assert!(wrapper.contains("Wait-Process -Id $work.Id -Timeout 10"));
        assert!(!wrapper.to_ascii_lowercase().contains("taskkill"));
        assert!(!wrapper.contains("Stop-Process -Name"));
        assert!(POWERSHELL_TIMEOUT > ELEVATED_WORK_TIMEOUT);
    }

    fn launch_script_path(launch: &str) -> PathBuf {
        let marker = "'-File','";
        let start = launch.find(marker).expect("launch script must pass -File") + marker.len();
        let end = start
            + launch[start..]
                .find('\'')
                .expect("script path must end with a quote");
        PathBuf::from(&launch[start..end])
    }

    // Premise: one elevated attach has exchanged work/script/result files with its child.
    // Expected: the three files share one private run directory under A:\tmp\banape\iso named
    // with the process id and run stamp.
    // On failure a scratch file falls back to the C: drive or collisions mix concurrent runs.
    #[test]
    fn scratch_paths_stay_under_a_tmp_and_share_the_run_stamp() {
        assert_eq!(ISO_SCRATCH_DIR, r"A:\tmp\banape\iso");
        let root = Path::new(ISO_SCRATCH_DIR);
        let stamp = 42;
        let pid = std::process::id();
        let run = scratch_run_dir(root, stamp);
        assert_eq!(run, root.join(format!("banape-iso-run-{pid}-{stamp}")));
        let (work, script, result) = scratch_run_files(&run);
        assert_eq!(work, run.join("work.ps1"));
        assert_eq!(script, run.join("script.ps1"));
        assert_eq!(result, run.join("result.txt"));
    }

    // Premise: a file occupies the path where a scratch directory must be created.
    // Expected: ensure_scratch_dir reports an AttachFailure naming the directory and error.
    // On failure a failed mkdir would be swallowed and the next write would only report a
    // confusing missing-file error, or the caller would believe scratch files were created.
    #[test]
    fn a_failed_scratch_directory_creation_is_reported() {
        let blocker = PathBuf::from(r"A:\tmp").join(format!(
            "iso-scratch-blocker-{}-{}.tmp",
            std::process::id(),
            scratch_stamp()
        ));
        std::fs::write(&blocker, b"blocker").unwrap();
        let error = ensure_scratch_dir(&blocker).expect_err("a file must block mkdir");
        assert!(
            matches!(error, AttachFailure::Failed(ref message)
                if message.contains("scratch directory")
                    && message.contains(&blocker.display().to_string())),
            "unexpected failure: {error:?}"
        );
        let _ = std::fs::remove_file(&blocker);
        assert!(!blocker.exists());
    }

    // Premise: a scratch script cannot be written because its parent directory is missing.
    // Expected: write_scratch returns AttachFailure with the script role and failing path.
    // On failure a write error would be hidden and elevated attach would proceed without scripts.
    #[test]
    fn a_failed_scratch_write_is_reported() {
        let missing = Path::new(ISO_SCRATCH_DIR)
            .join(format!(
                "missing-{}-{}",
                std::process::id(),
                scratch_stamp()
            ))
            .join("work.ps1");
        let error = write_scratch(&missing, "x", "work script").expect_err("write must fail");
        assert!(
            matches!(error, AttachFailure::Failed(ref message)
                if message.starts_with("work script") && message.contains("work.ps1")),
            "unexpected failure: {error:?}"
        );
    }

    // Premise: a successful elevated launch has exited and written its result file.
    // Expected: the result is returned and the private run directory is removed after that
    // confirmation; no work, script or result file remains under A:\tmp\banape\iso.
    // On failure a finished attach leaks scratch files on every successful mount.
    #[test]
    fn a_confirmed_finished_run_removes_its_private_directory() {
        let root = Path::new(ISO_SCRATCH_DIR);
        ensure_scratch_dir(root).expect("scratch directory must be creatable");
        let mut observed = None;
        let result = run_elevated_in(root, "Write-Output 'G:'", |launch, _timeout| {
            let script = launch_script_path(launch);
            let run_dir = script.parent().expect("script parent").to_path_buf();
            std::fs::write(run_dir.join("result.txt"), "G:").unwrap();
            observed = Some(run_dir);
            Ok(String::new())
        });
        assert_eq!(result.expect("finished run must return its result"), "G:");
        let run_dir = observed.expect("launch must see the script path");
        assert!(
            !run_dir.exists(),
            "finished run directory must be removed: {}",
            run_dir.display()
        );
    }

    // Premise: the outer launch times out while the elevated wrapper may still be reading or
    // running its scripts, and a result file already exists in the run directory.
    // Expected: run_elevated_in returns the timeout failure and keeps work.ps1, script.ps1 and
    // result.txt on disk for the wrapper; startup GC, not the timeout path, removes them later.
    // On failure a timeout deletes scripts a still-running wrapper has not opened yet or is
    // still executing, reproducing the race seen in review.
    #[test]
    fn a_timed_out_elevated_run_keeps_its_scratch_files() {
        let root = Path::new(ISO_SCRATCH_DIR);
        ensure_scratch_dir(root).expect("scratch directory must be creatable");
        let mut observed = None;
        let result = run_elevated_in(root, "Write-Output 'never'", |launch, timeout| {
            let script = launch_script_path(launch);
            let run_dir = script.parent().expect("script parent").to_path_buf();
            std::fs::write(run_dir.join("result.txt"), "ERR elevated command timed out").unwrap();
            observed = Some(run_dir);
            Err(ScriptFailure {
                message: format!(
                    "{POWERSHELL} timed out after {:.1} s; the child was killed",
                    timeout.as_secs_f64()
                ),
                exit_code: None,
            })
        });
        assert!(
            matches!(result, Err(AttachFailure::Failed(ref message))
                if message.contains("elevated command timed out")),
            "unexpected timeout failure: {result:?}"
        );
        let run_dir = observed.expect("launch must see the script path");
        assert!(
            run_dir.join("work.ps1").is_file(),
            "work.ps1 must survive a timeout: {}",
            run_dir.display()
        );
        assert!(
            run_dir.join("script.ps1").is_file(),
            "script.ps1 must survive a timeout: {}",
            run_dir.display()
        );
        assert!(
            run_dir.join("result.txt").is_file(),
            "result.txt must survive a timeout: {}",
            run_dir.display()
        );
        let _ = std::fs::remove_dir_all(&run_dir);
    }

    // Premise: the scratch root holds two forced run directories plus an unrelated file; startup
    // GC receives an explicit clock.
    // Expected: before the threshold nothing is removed; after it only the prefixed run
    // directories are removed, the single log record names both, and the unrelated file stays.
    // On failure old scratch grows forever, fresh runs can be collected, or GC is silent.
    #[test]
    fn startup_gc_removes_stale_run_directories_and_records_them() {
        let root = PathBuf::from(r"A:\tmp\banape").join(format!(
            "iso-gc-test-{}-{}",
            std::process::id(),
            scratch_stamp()
        ));
        ensure_scratch_dir(&root).expect("gc test root must be creatable");
        let first = scratch_run_dir(&root, 1);
        let second = scratch_run_dir(&root, 2);
        ensure_scratch_dir(&first).expect("first run dir");
        ensure_scratch_dir(&second).expect("second run dir");
        std::fs::write(first.join("work.ps1"), "work").unwrap();
        let unrelated = root.join("keep.txt");
        std::fs::write(&unrelated, "keep").unwrap();
        let now = SystemTime::now();
        let fresh = gc_stale_scratch_dirs(&root, now, SCRATCH_GC_MAX_AGE);
        assert!(
            fresh.is_empty(),
            "fresh runs must not be collected: {fresh:?}"
        );
        assert!(first.is_dir() && second.is_dir());
        let later = now + SCRATCH_GC_MAX_AGE + Duration::from_secs(60);
        let removed = gc_stale_scratch_dirs(&root, later, SCRATCH_GC_MAX_AGE);
        assert_eq!(removed, vec![first.clone(), second.clone()]);
        assert!(!first.exists() && !second.exists());
        assert!(unrelated.is_file());
        let record = scratch_gc_record(&removed).expect("removed dirs need a log record");
        assert!(record.contains(&first.display().to_string()));
        assert!(record.contains(&second.display().to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }

    // Premise: the scratch GC window and the two script deadlines it has to clear.
    // Expected: the window is exactly 24 hours, and at least eight times the worst-case
    // lifetime of one run — outer timeout plus the elevated wrapper's own deadline
    // (90 s + 60 s = 150 s; ×8 = 1,200 s) — so a live run directory cannot reach GC age.
    // On failure shrinking the constant (for example to 60 s) would let concurrent runs
    // collect each other's still-running scratch directories while the relative GC test
    // stayed green.
    #[test]
    fn scratch_gc_window_is_pinned_to_a_day_and_outlasts_one_run() {
        let longest_run = POWERSHELL_TIMEOUT + ELEVATED_WORK_TIMEOUT;
        assert_eq!(SCRATCH_GC_MAX_AGE, Duration::from_secs(86_400));
        assert!(
            SCRATCH_GC_MAX_AGE >= longest_run * 8,
            "GC window {:?} must leave an 8x margin over one run's worst case {:?}",
            SCRATCH_GC_MAX_AGE,
            longest_run
        );
    }

    // Premise: the scratch root path is blocked by a file, so preparing the elevated handoff
    // cannot create its private run directory or files.
    // Expected: run_elevated_in reports the "scratch directory" failure and never invokes the
    // launch closure. Failure means swallowing ensure_scratch_dir's error falls through to a
    // misleading script-write error or attempts a UAC launch without scratch files.
    #[test]
    fn run_elevated_reports_a_scratch_root_failure_before_launch() {
        let root = Path::new(ISO_SCRATCH_DIR);
        ensure_scratch_dir(root).expect("scratch directory must be creatable");
        let blocker = root.join(format!(
            "banape-iso-blocker-{}-{}.tmp",
            std::process::id(),
            scratch_stamp()
        ));
        std::fs::write(&blocker, b"blocker").unwrap();
        fn must_not_launch(_: &str, _: Duration) -> Result<String, ScriptFailure> {
            panic!("launch must not run when the scratch root cannot be created");
        }
        let error = run_elevated_in(&blocker, "Write-Output 'nope'", must_not_launch)
            .expect_err("scratch root failure must stop run_elevated");
        assert!(
            matches!(error, AttachFailure::Failed(ref message)
                if message.contains("scratch directory")
                    && message.contains(&blocker.display().to_string())),
            "unexpected failure: {error:?}"
        );
        let _ = std::fs::remove_file(&blocker);
        assert!(!blocker.exists());
    }

    // Premise: the production elevated entry point and the shared scratch root constant.
    // Expected: run_elevated delegates to run_elevated_in with ISO_SCRATCH_DIR and never names
    // temp_dir. Failure means a future edit bypasses the A:\tmp scratch root and writes to C:.
    #[test]
    fn run_elevated_uses_the_a_tmp_scratch_root_not_temp_dir() {
        let source = include_str!("iso.rs");
        let start = source
            .find("fn run_elevated(body: &str)")
            .expect("run_elevated must exist");
        let tail = &source[start..];
        let end = tail
            .find("\n}\n")
            .map(|index| index + 3)
            .unwrap_or(tail.len());
        let body = &tail[..end];
        assert!(
            body.contains("ISO_SCRATCH_DIR"),
            "run_elevated must start from ISO_SCRATCH_DIR: {body}"
        );
        assert!(
            body.contains("run_elevated_in"),
            "run_elevated must go through the tested helper: {body}"
        );
        assert!(
            !body.contains("temp_dir"),
            "run_elevated must not use temp_dir: {body}"
        );
    }

    // Premise: PowerShell saves its answer as UTF-8, which carries a byte-order mark, so a
    // drive letter can arrive as "\u{feff}F:" and the mount state query is pipe separated.
    // Expected: the mark and stray whitespace are dropped, an empty answer stays empty, and
    // the state line yields attachment, letter and disk number.
    // On failure "F:" becomes a path that never opens and a healthy image is reported as a
    // volume that did not open, which is what a real 24H2 image did before this.
    #[test]
    fn a_saved_letter_loses_its_byte_order_mark() {
        assert_eq!(clean_letter("\u{feff}F:"), "F:");
        assert_eq!(clean_letter(" F: \r\n"), "F:");
        assert_eq!(clean_letter("\u{feff}"), "");
        assert_eq!(clean_letter(""), "");
        assert_eq!(
            parse_mount_state("\u{feff}1|F|4\r\n"),
            MountState {
                attached: true,
                drive_letter: "F".to_string(),
                device_number: Some(4),
            }
        );
        assert_eq!(
            parse_mount_state("0||"),
            MountState {
                attached: false,
                drive_letter: String::new(),
                device_number: None,
            }
        );
    }

    // Premise: a real image on this machine; attaching needs an administrator token, which the
    // elevated child supplies. Run with `BANAPE_TEST_ISO=<path> cargo test -- --ignored`.
    // Expected: mount returns `X:\` where `sources\boot.wim` opens, and unmount detaches it.
    // This manual check detaches with Prompt so an unelevated test runner can finish it; the
    // app's own paths use Silent.
    // On failure step 1 would offer a root the engine cannot read, or leave the image attached.
    #[test]
    #[ignore]
    fn mounting_an_iso_yields_a_readable_media_root() {
        let path = std::env::var("BANAPE_TEST_ISO").expect("BANAPE_TEST_ISO");
        let iso = PathBuf::from(&path);
        let started = std::time::Instant::now();
        let root = mount(&iso).unwrap_or_else(|error| panic!("mount failed: {error}"));
        println!(
            "mounted {path} at {} in {:?}",
            root.display(),
            started.elapsed()
        );
        assert!(root.join("sources").join("boot.wim").is_file());
        let started = std::time::Instant::now();
        unmount(&iso, Elevation::Prompt).expect("unmount");
        println!("detached in {:?}", started.elapsed());
        assert!(drive_letter(&iso).is_empty(), "image left attached");
    }

    // Premise: a PowerShell helper that sleeps longer than its deadline.
    // Expected: run_with_timeout returns an error naming the timeout promptly instead of blocking.
    // On failure a hung child or a loader error dialog freezes the app with no way to recover.
    #[test]
    fn a_hung_powershell_child_times_out_instead_of_blocking() {
        let started = Instant::now();
        let result = run_with_timeout("Start-Sleep -Seconds 10", Duration::from_millis(250));
        let error = result.expect_err("a sleeping child must time out");
        assert!(error.contains("timed out"), "unexpected error: {error}");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "timeout returned too slowly: {:?}",
            started.elapsed()
        );
    }

    // Premise: a PowerShell helper writes a UTF-8 byte-order mark ahead of its answer.
    // Expected: `run_with_timeout` decodes through the shared console decoder and drops the
    // mark, returning the bare text.
    // On failure a BOM leaks into a drive letter and breaks path comparison, or app-side
    // decoding drifts from ToolRunner's rule.
    #[test]
    fn console_output_goes_through_the_shared_decoder_and_drops_the_bom() {
        let script = "$o=[Console]::OpenStandardOutput(); \
                      $b=[byte[]]@(0xEF,0xBB,0xBF,0x62,0x61,0x6E,0x61,0x70,0x65); \
                      $o.Write($b,0,$b.Length); $o.Flush()";
        let text =
            run_with_timeout(script, Duration::from_secs(10)).expect("PowerShell must answer");
        assert_eq!(text, "banape");
    }

    struct FakeBackend {
        state: MountState,
        attached: bool,
        letter: String,
        attach_found: String,
        attach_failure: Option<AttachFailure>,
        letters: VecDeque<String>,
        root_opens: bool,
        sleeps: Vec<u64>,
        dismounts: usize,
        records: usize,
        releases: usize,
    }

    impl FakeBackend {
        fn new() -> Self {
            Self {
                state: MountState {
                    attached: false,
                    drive_letter: String::new(),
                    device_number: None,
                },
                attached: false,
                letter: String::new(),
                attach_found: String::new(),
                attach_failure: None,
                letters: VecDeque::new(),
                root_opens: true,
                sleeps: Vec::new(),
                dismounts: 0,
                records: 0,
                releases: 0,
            }
        }
    }

    impl MountBackend for FakeBackend {
        fn pre_state(&mut self, _iso: &Path) -> MountState {
            self.state.clone()
        }

        fn drive_letter(&mut self, _iso: &Path) -> String {
            if !self.attached {
                return String::new();
            }
            if let Some(next) = self.letters.pop_front() {
                if !next.is_empty() {
                    self.letter = next.clone();
                }
                return next;
            }
            self.letter.clone()
        }

        fn attach(&mut self, _iso: &Path) -> Result<String, AttachFailure> {
            if let Some(failure) = self.attach_failure.clone() {
                return Err(failure);
            }
            self.attached = true;
            self.letter = self.attach_found.clone();
            Ok(self.attach_found.clone())
        }

        fn root_opens(&mut self, _root: &Path) -> bool {
            self.root_opens
        }

        fn sleep_ms(&mut self, millis: u64) {
            self.sleeps.push(millis);
        }

        fn dismount(&mut self, _iso: &Path) -> Result<(), StillMounted> {
            self.dismounts += 1;
            self.attached = false;
            self.letter.clear();
            Ok(())
        }

        fn record_mount(&mut self, _iso: &Path) -> Result<(), String> {
            self.records += 1;
            Ok(())
        }

        fn release_mount(&mut self, _iso: &Path) -> Result<(), String> {
            self.releases += 1;
            Ok(())
        }
    }
}
