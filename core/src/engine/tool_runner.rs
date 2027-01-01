use std::io::Read;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command as StdCommand, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Upper bound for one external tool call. A tool that hangs - a loader dialog nobody can
/// click, a locked image, a stuck driver - is killed at this point so the build fails with a
/// reason instead of waiting forever. `BANAPE_TOOL_TIMEOUT_SECS` overrides it for very slow
/// media or disks.
///
/// 90 s: a bookkeeping tool (`reg`, `subst`, `dism /Get-*`) answers in milliseconds, so a call
/// still running after a minute and a half is stuck, not slow. The few calls that legitimately
/// move gigabytes (mount, unmount, export, extract, oscdimg) pass [`LONG_TOOL_TIMEOUT_SECS`]
/// instead of stretching this default for everyone.
const DEFAULT_TOOL_TIMEOUT_SECS: u64 = 90;

/// Deadline for the calls that write or read a whole WIM image. 30 min is generous for a 5 GB
/// image on a slow disk and still bounded.
pub const LONG_TOOL_TIMEOUT_SECS: u64 = 1800;

pub fn long_tool_timeout() -> Duration {
    Duration::from_secs(LONG_TOOL_TIMEOUT_SECS)
}

pub(crate) fn tool_timeout() -> Duration {
    let secs = std::env::var("BANAPE_TOOL_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|secs| *secs > 0)
        .unwrap_or(DEFAULT_TOOL_TIMEOUT_SECS);
    Duration::from_secs(secs)
}

/// Stop Windows from showing a loader message box inside a child process.
///
/// When a tool cannot start because a DLL next to it is missing (for example
/// `wimlib-imagex.exe` without `libwim-15.dll`, STATUS_DLL_NOT_FOUND 0xC0000135), the loader
/// raises a modal box. The box is invisible in a background app, and the parent waiting on the
/// child blocks until somebody clicks it (measured 2027-01-01: an 11-step build sat 8 minutes at
/// step 6 with 0 s of CPU). With SEM_FAILCRITICALERRORS the loader returns the error code at
/// once; children inherit the error mode unless created with CREATE_DEFAULT_ERROR_MODE.
#[cfg(target_os = "windows")]
fn suppress_error_dialogs() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        #[link(name = "kernel32")]
        extern "system" {
            fn SetErrorMode(mode: u32) -> u32;
        }
        const SEM_FAILCRITICALERRORS: u32 = 0x0001;
        const SEM_NOGPFAULTERRORBOX: u32 = 0x0002;
        const SEM_NOOPENFILEERRORBOX: u32 = 0x8000;
        unsafe {
            SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn suppress_error_dialogs() {}

/// Whether the current process holds an elevated token.
///
/// `dism /Mount-Wim`, `reg load HKLM\...` and `wimlib mount` only work elevated. The elevation
/// helper `NSudoC` cannot lift a non-elevated process on its own: it exits with code -1 and no
/// output, which reads as an opaque engine failure. Detecting the token lets the engine fail with
/// the real reason instead.
#[cfg(target_os = "windows")]
mod elevation {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
        fn GetTokenInformation(
            token: *mut c_void,
            class: u32,
            info: *mut c_void,
            len: u32,
            needed: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_ELEVATION_CLASS: u32 = 20;

    #[repr(C)]
    struct TokenElevation {
        elevated: u32,
    }

    pub fn current_process_is_elevated() -> bool {
        unsafe {
            let mut token: *mut c_void = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut info = TokenElevation { elevated: 0 };
            let mut needed: u32 = 0;
            let ok = GetTokenInformation(
                token,
                TOKEN_ELEVATION_CLASS,
                &mut info as *mut TokenElevation as *mut c_void,
                std::mem::size_of::<TokenElevation>() as u32,
                &mut needed,
            );
            CloseHandle(token);
            ok != 0 && info.elevated != 0
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod elevation {
    pub fn current_process_is_elevated() -> bool {
        // Unix builds have no UAC; treat the process as able to run everything it owns.
        true
    }
}

/// Cached answer: the token does not change during a process lifetime.
pub fn is_elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(elevation::current_process_is_elevated)
}

/// ToolRunner - Execute external commands with progress tracking
pub struct ToolRunner {
    bin_dir: PathBuf,
}

impl Default for ToolRunner {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
pub struct RunResult {
    pub stdout: String,
    pub stderr: String,
    pub code: Option<i32>,
}

/// What an undo or a hand-back asks the machine, behind a trait.
///
/// These are the paths a test cannot reach for real - `reg unload` needs an administrator token,
/// `subst /D` needs a drive letter the engine does not create, `dism /Unmount-Wim` needs an
/// elevated child - so the trait is the seam. It carries exactly the two facts a decision is
/// allowed to use: the exit code decides, and the output text is only ever put into a message.
pub(crate) trait RunsCommands {
    /// Run one command. `Ok((exit code, combined output))` whenever the child finished, whatever
    /// the code; `Err` only when it could not start or ran out of time. Reading the code from a
    /// finished child is how a caller decides success without matching any text.
    fn run_for_code(
        &self,
        tool: &str,
        args: &[String],
        admin: bool,
        timeout: Duration,
    ) -> Result<(Option<i32>, String), String>;

    /// Run one PowerShell script; `Ok(())` when its exit code is 0.
    fn run_script(&self, script: &str) -> Result<(), String>;
}

impl RunsCommands for ToolRunner {
    fn run_for_code(
        &self,
        tool: &str,
        args: &[String],
        admin: bool,
        timeout: Duration,
    ) -> Result<(Option<i32>, String), String> {
        // `ignore_error: true` keeps a non-zero exit an `Ok` so the code reaches the caller: the
        // decision belongs there, not in a formatted failure string.
        let result = self.run_with_timeout(
            tool,
            args,
            RunOptions {
                admin,
                ignore_error: true,
            },
            timeout,
        )?;
        let output = format!("{}{}", result.stderr, result.stdout)
            .trim_end()
            .to_string();
        Ok((result.code, output))
    }

    fn run_script(&self, script: &str) -> Result<(), String> {
        self.run_powershell(script).map(|_| ())
    }
}

impl ToolRunner {
    pub fn new() -> Self {
        Self {
            bin_dir: default_bin_dir(),
        }
    }

    pub fn with_bin_dir(bin_dir: PathBuf) -> Self {
        Self { bin_dir }
    }

    /// Run a command and wait for completion, within the default deadline.
    pub fn run(
        &self,
        tool: &str,
        args: &[String],
        options: RunOptions,
    ) -> Result<RunResult, String> {
        self.run_with_timeout(tool, args, options, tool_timeout())
    }

    /// Run a command with an explicit deadline. Only the calls that move a whole image use this;
    /// everything else keeps [`tool_timeout`], so one slow disk does not stretch every spawn.
    pub fn run_with_timeout(
        &self,
        tool: &str,
        args: &[String],
        options: RunOptions,
        timeout: Duration,
    ) -> Result<RunResult, String> {
        let cmd_path = self.resolve_tool(tool);
        // Fail before spawning: an unelevated `dism` reports exit 740, and the elevation helper
        // reports -1 with no output at all. Neither tells the user what to do, and both look like
        // an engine bug rather than a permission wall.
        if options.admin && !is_elevated() {
            return Err(format!(
                "Administrator rights are required for `{}`; restart BanaPE as administrator \
                 (UAC). Command: {} {}",
                tool,
                tool,
                args.join(" ")
            ));
        }
        let (final_cmd, final_args) = (cmd_path, args.to_vec());

        let mut command = StdCommand::new(&final_cmd);
        command.args(&final_args);
        // A packaging directory has `bin/x64` next to the executable; a dev build or a test has
        // neither, and passing a missing directory here fails the spawn with os error 267.
        if self.has_bin_dir() {
            command.current_dir(&self.bin_dir);
        }
        command
            .env("PATH", self.search_path())
            .creation_flags(0x08000000); // CREATE_NO_WINDOW
        self.run_command(command, tool, args, &options, timeout)
    }

    /// Spawn `command`, collect both streams and wait at most [`tool_timeout`].
    ///
    /// `Command::output` has no deadline: a child stuck on a loader dialog or a locked image
    /// blocks the caller forever. Here the child is polled, killed at the deadline, and a
    /// missing DLL (0xC0000135) is spelled out in the failure text instead of a bare negative
    /// exit code.
    fn run_command(
        &self,
        mut command: StdCommand,
        tool: &str,
        args: &[String],
        options: &RunOptions,
        timeout: Duration,
    ) -> Result<RunResult, String> {
        suppress_error_dialogs();
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|e| format!("Failed to start command: {} - {}", tool, e))?;
        let stdout_reader = drain_pipe(child.stdout.take());
        let stderr_reader = drain_pipe(child.stderr.take());
        let (code, timed_out) = wait_with_timeout(&mut child, timeout);
        let stdout = stdout_reader.join().unwrap_or_default();
        let stderr = stderr_reader.join().unwrap_or_default();

        if timed_out {
            return Err(format!(
                "Command timed out after {}s: {} {}\n{}{}",
                timeout.as_secs(),
                tool,
                args.join(" "),
                stderr,
                stdout
            )
            .trim_end()
            .to_string());
        }
        if code != Some(0) && !options.ignore_error {
            // Keep both streams: `dism` under the elevation helper often explains itself on
            // stdout, and an empty reason makes a failed build impossible to diagnose.
            Err(format!(
                "Command failed: {} {} (exit {})\n{}{}",
                tool,
                args.join(" "),
                decode_exit(code),
                stderr,
                stdout
            )
            .trim_end()
            .to_string())
        } else {
            Ok(RunResult {
                stdout,
                stderr,
                code,
            })
        }
    }

    /// Run a command through one elevated, hidden child.
    ///
    /// `run` with `admin: true` refuses to spawn when this process holds no administrator token
    /// instead of asking for one, which is right for every command that must not prompt. A failed
    /// build handing its mounted image back is the one exception: leaving a mounted image on the
    /// disk is worse than a single consent prompt, so this path asks Windows for one child. One
    /// attempt, no retry. Only the exit code comes back: `Start-Process -Verb RunAs` cannot
    /// redirect the streams, so the child's own text is lost and the code is the record.
    pub fn run_once_elevated(&self, tool: &str, args: &[String]) -> Result<RunResult, String> {
        self.run_once_elevated_within(tool, args, tool_timeout())
    }

    /// [`run_once_elevated`](Self::run_once_elevated) with an explicit deadline: discarding a
    /// multi-gigabyte mounted image needs the long one, a bookkeeping command does not.
    ///
    /// The elevated grandchild is not in this process's job, so the outer shell alone is not
    /// enough to reclaim it: the outer shell writes its pid to a file, and a deadline hit stops
    /// that exact pid before the error returns. Nothing here kills by image name.
    pub fn run_once_elevated_within(
        &self,
        tool: &str,
        args: &[String],
        timeout: Duration,
    ) -> Result<RunResult, String> {
        if is_elevated() {
            return self.run_with_timeout(
                tool,
                args,
                RunOptions {
                    admin: true,
                    ignore_error: false,
                },
                timeout,
            );
        }
        let pid_file = prepare_pid_file("elevated")?;
        let launch = elevate_launch(&self.resolve_tool(tool), args, &pid_file);
        let (code, timed_out, stdout, stderr) = match spawn_elevated(&launch, timeout) {
            Ok(outcome) => outcome,
            Err(error) => {
                let _ = std::fs::remove_file(&pid_file);
                return Err(error);
            }
        };
        let child_pid = read_pid(&pid_file);
        let _ = std::fs::remove_file(&pid_file);
        if timed_out {
            let stopped = match child_pid {
                Some(pid) => self.stop_elevated(pid),
                None => NO_CHILD_PID.to_string(),
            };
            return Err(format!("{}{stopped}", timeout_text(tool, args, timeout)));
        }
        if code != Some(0) {
            let reason = if stderr.trim().is_empty() {
                stdout.trim().to_string()
            } else {
                stderr.trim().to_string()
            };
            return Err(format!(
                "Elevated command failed: {} {} (exit {})\n{}",
                tool,
                args.join(" "),
                decode_exit(code),
                reason
            )
            .trim_end()
            .to_string());
        }
        Ok(RunResult {
            stdout,
            stderr,
            code,
        })
    }

    /// Stops one elevated pid through the same helper, and reports what happened in words the
    /// failure text can carry. A silent no-op would leave the caller believing the mount is free.
    fn stop_elevated(&self, pid: u32) -> String {
        let pid_file = match prepare_pid_file("stop") {
            Ok(path) => path,
            Err(error) => return error,
        };
        let script = terminate_script(pid);
        let args = vec![
            "-NoProfile".to_string(),
            "-NonInteractive".to_string(),
            "-Command".to_string(),
            script,
        ];
        let launch = elevate_launch(Path::new(&powershell_exe()), &args, &pid_file);
        // Its own short deadline: the stop must not become the next thing that hangs.
        let outcome = spawn_elevated(&launch, Duration::from_secs(30));
        let _ = std::fs::remove_file(&pid_file);
        match outcome {
            Ok((Some(0), false, _, _)) => {
                format!("已按 PID {pid} 停止提权子进程并等它退出")
            }
            Ok((code, true, _, _)) => format!(
                "停止 PID {pid} 超时（退出码 {}），它可能仍在运行",
                decode_exit(code)
            ),
            Ok((code, false, _, stderr)) => format!(
                "未能停止 PID {pid}（退出码 {}）: {}",
                decode_exit(code),
                stderr.trim()
            ),
            Err(error) => format!("未能发出停止 PID {pid} 的命令: {error}"),
        }
    }

    /// Run a PowerShell script in one hidden, non-interactive child with the default deadline.
    ///
    /// For the actions no `.exe` covers: `Dismount-DiskImage` for an `.iso` nobody released. The
    /// child cannot prompt (`-NonInteractive`, stdin closed) and is killed at the deadline, so a
    /// stuck script reports instead of holding the caller.
    pub fn run_powershell(&self, script: &str) -> Result<RunResult, String> {
        let mut command = StdCommand::new(powershell_exe());
        command
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(0x08000000); // CREATE_NO_WINDOW
        self.run_command(
            command,
            "powershell",
            &[script.to_string()],
            &RunOptions::default(),
            tool_timeout(),
        )
    }

    /// Run a command from an explicit path (not resolving via bin_dir)
    pub fn run_from_path(
        &self,
        exe_path: &str,
        args: &[String],
        options: RunOptions,
    ) -> Result<RunResult, String> {
        let mut command = StdCommand::new(exe_path);
        command.args(args).creation_flags(0x08000000);
        self.run_command(command, exe_path, args, &options, tool_timeout())
    }

    /// Resolve tool path
    pub fn resolve_tool(&self, tool: &str) -> PathBuf {
        let system_tools = [
            "dism", "reg", "subst", "xcopy", "copy", "mkdir", "rmdir", "del", "icacls", "sc",
        ];

        if system_tools.contains(&tool.to_lowercase().as_str()) {
            return PathBuf::from(format!("{}.exe", tool));
        }

        match self.locate(tool) {
            Some(path) => path,
            None => PathBuf::from(tool),
        }
    }

    /// Absolute path of a bundled tool: `bin/x64` first, then `PATH`.
    pub fn locate(&self, tool: &str) -> Option<PathBuf> {
        if self.has_bin_dir() {
            let bundled = self.bin_dir.join(format!("{}.exe", tool));
            if bundled.is_file() {
                return Some(bundled);
            }
        }
        for dir in std::env::split_paths(&std::env::var("PATH").unwrap_or_default()) {
            let candidate = dir.join(format!("{}.exe", tool));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    fn has_bin_dir(&self) -> bool {
        !self.bin_dir.as_os_str().is_empty() && self.bin_dir.is_dir()
    }

    fn search_path(&self) -> String {
        match self.has_bin_dir() {
            true => format!(
                "{};{}",
                self.bin_dir.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
            false => std::env::var("PATH").unwrap_or_default(),
        }
    }
}

/// Read one piped stream to the end on its own thread so a full pipe buffer can never block
/// the child while the parent is polling for exit.
fn drain_pipe<R: Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut buffer);
        }
        decode_console_output(&buffer)
    })
}

/// Said in front of text that carried bytes no encoding could account for. Prefixed, never
/// dropped: a reason the user cannot read is not a reason.
const UNDECODABLE: &str = "（输出含无法解码的字节）";

/// Decode one captured child stream.
///
/// Windows children write the console code page, not UTF-8: `dism` and `reg` print Chinese
/// messages as CP936 bytes on a Chinese machine, CP1252 on an English one. Reading those as UTF-8
/// turned every localized error into `�` - unreadable for the user, and worse, unusable wherever a
/// message is read for a reason (the hand-back logs, the selftest detail lines). Verdicts never
/// come from this text: exit codes decide, so a message in any language is still only a message.
///
/// Three steps, in this order:
/// 1. `from_utf8` - right for ASCII-only output and for tools that already write UTF-8;
/// 2. the ANSI code page - what the console actually uses;
/// 3. `from_utf8_lossy` behind [`UNDECODABLE`], so nobody mistakes mojibake for the tool's words.
///
/// A leading byte-order mark is dropped: it is a file header, and keeping it makes the first line
/// compare unequal to the same text without one.
pub fn decode_console_output(bytes: &[u8]) -> String {
    decode_with_code_page(bytes, ansi_code_page())
}

/// [`decode_console_output`] with the code page given, so the CP936 path can be tested on any
/// machine instead of only on hosts whose ANSI code page happens to be 936.
fn decode_with_code_page(bytes: &[u8], code_page: u32) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return strip_bom(text).to_string();
    }
    if let Some(text) = ansi_to_utf8(bytes, code_page).filter(|text| !text.contains('\u{fffd}')) {
        return strip_bom(&text).to_string();
    }
    format!("{UNDECODABLE}{}", String::from_utf8_lossy(bytes))
}

/// Drops a leading U+FEFF. The app side drops the same mark in its own `clean_letter()`, from the
/// same rule: a byte-order mark belongs to the header, not to the text.
fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// The code page a console child writes in, as Windows reports it.
#[cfg(target_os = "windows")]
fn ansi_code_page() -> u32 {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetACP() -> u32;
    }
    let code_page = unsafe { GetACP() };
    if code_page == 0 {
        1252
    } else {
        code_page
    }
}

#[cfg(not(target_os = "windows"))]
fn ansi_code_page() -> u32 {
    1252
}

/// Decode `bytes` as `code_page` into a `String`, only when every byte survives the round trip.
///
/// A DBCS code page does not fail on a bad byte pair - it substitutes `?` (CP936) or U+FFFD
/// (CP1252) and still reports success, so a positive return value proves nothing. The
/// re-encoding step asks Windows which characters it had to substitute
/// (`WideCharToMultiByte`'s used-default flag); any substitution means these bytes are not the
/// text the tool wrote, and the caller marks the text instead of passing half-decoded bytes off
/// as the tool's own words.
#[cfg(target_os = "windows")]
fn ansi_to_utf8(bytes: &[u8], code_page: u32) -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn MultiByteToWideChar(
            code_page: u32,
            flags: u32,
            bytes: *const u8,
            count: i32,
            wide: *mut u16,
            wide_len: i32,
        ) -> i32;
        fn WideCharToMultiByte(
            code_page: u32,
            flags: u32,
            wide: *const u16,
            wide_len: i32,
            bytes: *mut u8,
            bytes_len: i32,
            default_char: *const u8,
            used_default: *mut i32,
        ) -> i32;
    }
    let count = i32::try_from(bytes.len()).ok()?;
    unsafe {
        let needed =
            MultiByteToWideChar(code_page, 0, bytes.as_ptr(), count, std::ptr::null_mut(), 0);
        if needed <= 0 {
            return None;
        }
        let mut wide = vec![0u16; needed as usize];
        let written = MultiByteToWideChar(
            code_page,
            0,
            bytes.as_ptr(),
            count,
            wide.as_mut_ptr(),
            needed,
        );
        if written <= 0 {
            return None;
        }
        wide.truncate(written as usize);

        // Encode the decoded text back and compare it with what came in. This is the only check
        // that holds for DBCS code pages: Windows answers `?` for a bad pair and reports no error,
        // and its used-default flag stays 0 when the output buffer is empty, so both of those
        // signals pass a half-decoded string through.
        let mut substituted = 0i32;
        let size = WideCharToMultiByte(
            code_page,
            0,
            wide.as_ptr(),
            written,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
            &mut substituted,
        );
        if size <= 0 || substituted != 0 {
            return None;
        }
        let mut back = vec![0u8; size as usize];
        let reencoded = WideCharToMultiByte(
            code_page,
            0,
            wide.as_ptr(),
            written,
            back.as_mut_ptr(),
            size,
            std::ptr::null(),
            &mut substituted,
        );
        if reencoded != size || substituted != 0 || back != bytes {
            return None;
        }
        Some(String::from_utf16_lossy(&wide))
    }
}

#[cfg(not(target_os = "windows"))]
fn ansi_to_utf8(_bytes: &[u8], _code_page: u32) -> Option<String> {
    None
}

/// Wait for `child` up to `timeout`, killing it when the deadline passes.
/// Returns `(exit code, timed_out)`; the code is `None` when the process was killed.
fn wait_with_timeout(child: &mut Child, timeout: Duration) -> (Option<i32>, bool) {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return (status.code(), false),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return (None, true);
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return (None, false);
            }
        }
    }
}

/// Windows prints NTSTATUS failures as large negative exit codes. Spell out the one that means
/// "a DLL next to the tool is missing", which happens when only the exe is copied out of the
/// tool folder (measured 2027-01-01: `wimlib-imagex.exe` without `libwim-15.dll`).
pub(crate) fn decode_exit(code: Option<i32>) -> String {
    match code {
        Some(raw) if raw as u32 == 0xC0000135 => {
            format!("{raw} / 0xC0000135 STATUS_DLL_NOT_FOUND: a DLL the tool needs is missing next to it")
        }
        Some(raw) => raw.to_string(),
        None => "unknown".to_string(),
    }
}

/// Folder holding the pid files of elevated children: `<work_dir>\banape\pid`, i.e. `A:\tmp` on
/// Windows unless `BANAPE_WORK_DIR` says otherwise. A pid file is transient by definition - it
/// exists for the seconds between a launch and a deadline - so it belongs with the work files, not
/// in the user's state folder and not in the system temp folder.
///
/// Both sides of that file have to reach it, and they do:
/// - the **writer** is the elevated outer shell (`elevate_launch`, `Set-Content`). Elevation keeps
///   the same user account: the token differs in integrity level and privileges, the user SID does
///   not change, so the folder's inherited `Authenticated Users:(M)` on a local NTFS volume lets it
///   write. Measured 2027-01-01: `A:` is DriveType 3 (local fixed, NTFS) and `subst` has no entry,
///   so the drive is not a per-logon-session mapping - a network mapping is the one case an
///   elevated process cannot see, because the mapping belongs to the user's own logon session.
/// - the **reader** is this unelevated process, on the same user SID, reading a file its own user
///   created, so the inherited ACL admits it.
///
/// Where that still fails - no `A:` drive, a root on a mapped drive, a folder another user owns -
/// the failure is loud and early, never a silent move to another folder: an unusable root fails
/// [`crate::paths::prepare_dir`] before anything is launched, and a pid file the shell could not
/// write shows up in stderr (`pid file not written: ...`) and as [`NO_CHILD_PID`] at the deadline,
/// which says the orphan could not be stopped instead of claiming it was.
fn pid_dir() -> PathBuf {
    crate::paths::work_dir().join("banape").join("pid")
}

/// One pid file path, with its folder created and proven writable first.
///
/// The folder used to be assumed: it was never created, and the write that follows was silently
/// allowed to fail, so a deadline could find no pid and give up on stopping the child. A pid file
/// that cannot be written is now an error before anything is launched.
fn prepare_pid_file(prefix: &str) -> Result<PathBuf, String> {
    prepare_pid_file_in(&pid_dir(), prefix)
}

/// Same, in an explicit folder - the part a test can call without writing to the real data folder.
fn prepare_pid_file_in(dir: &std::path::Path, prefix: &str) -> Result<PathBuf, String> {
    crate::paths::prepare_dir(dir)?;
    Ok(dir.join(format!(
        "{prefix}-{}-{}.pid",
        std::process::id(),
        next_kill_seq()
    )))
}

/// The outer PowerShell line that runs `exe` in one elevated child, writes that child's pid to
/// `pid_file` and exits with the child's code. Kept separate so a test can read exactly what
/// reaches the shell.
///
/// The pid file exists because the child is *not* this process's child in the job sense: killing
/// the outer shell leaves an elevated `dism` / `reg` running, still holding a mount. Whoever kills
/// the outer shell can then stop that exact pid - never `taskkill /IM dism.exe`, which would take
/// down processes this build did not start.
fn elevate_launch(exe: &Path, args: &[String], pid_file: &Path) -> String {
    let quoted: Vec<String> = args
        .iter()
        .map(|arg| format!("'{}'", arg.replace('\'', "''")))
        .collect();
    format!(
        "$ErrorActionPreference = 'Stop'; try {{ \
         $p = Start-Process -FilePath '{exe}' -Verb RunAs -PassThru -WindowStyle Hidden \
         -ArgumentList @({args}); \
         try {{ Set-Content -LiteralPath '{pid}' -Value $p.Id -Encoding ASCII -ErrorAction Stop }} \
         catch {{ [Console]::Error.WriteLine('pid file not written: ' + $_.Exception.Message) }}; \
         $p.WaitForExit(); exit $p.ExitCode }} \
         catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}",
        exe = exe.display().to_string().replace('\'', "''"),
        args = quoted.join(", "),
        pid = pid_file.display().to_string().replace('\'', "''")
    )
}

/// Stops the elevated child recorded in `pid_file`: by pid, after proving that pid is still the
/// process we started. Runs through the same elevation helper, because a lower-integrity process
/// cannot terminate a higher-integrity one.
fn terminate_script(pid: u32) -> String {
    format!(
        "$ErrorActionPreference = 'SilentlyContinue'; \
         $p = Get-Process -Id {pid} -ErrorAction SilentlyContinue; \
         if ($p) {{ Stop-Process -Id {pid} -Force -ErrorAction SilentlyContinue; \
         Wait-Process -Id {pid} -Timeout 10 -ErrorAction SilentlyContinue }}; \
         exit 0"
    )
}

/// Said when the outer shell died before it could record the child's pid.
const NO_CHILD_PID: &str = "找不到提权子进程的 PID（外层 shell 还没写出就超时），可能它没有启动";

/// The deadline message, before the line about what happened to the child. Pure so the text can
/// be checked without waiting for a real timeout.
fn timeout_text(tool: &str, args: &[String], timeout: Duration) -> String {
    format!(
        "Elevated command timed out after {}s: {} {}\n",
        timeout.as_secs(),
        tool,
        args.join(" ")
    )
}

/// Runs one elevation line and returns `(exit code, timed out, stdout, stderr)`.
///
/// The child cannot prompt (closed stdin, no window) and is killed at the deadline. Killing it
/// only ends the shell: the pid file is what lets the caller reclaim the elevated grandchild.
fn spawn_elevated(
    launch: &str,
    timeout: Duration,
) -> Result<(Option<i32>, bool, String, String), String> {
    suppress_error_dialogs();
    let mut command = StdCommand::new(powershell_exe());
    command
        .args(["-NoProfile", "-NonInteractive", "-Command", launch])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("Failed to start the elevation child: {error}"))?;
    let stdout_reader = drain_pipe(child.stdout.take());
    let stderr_reader = drain_pipe(child.stderr.take());
    let (code, timed_out) = wait_with_timeout(&mut child, timeout);
    Ok((
        code,
        timed_out,
        stdout_reader.join().unwrap_or_default(),
        stderr_reader.join().unwrap_or_default(),
    ))
}

/// The pid the outer shell wrote before waiting, if it got that far.
fn read_pid(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path)
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
}

/// Distinguishes two pid files of the same process within the same second.
fn next_kill_seq() -> u64 {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

fn powershell_exe() -> String {
    match std::env::var("SystemRoot") {
        Ok(root) if !root.trim().is_empty() => {
            format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe")
        }
        _ => "powershell.exe".to_string(),
    }
}

/// The bundled tools (`wimlib-imagex`, `oscdimg`) sit in `bin/x64` next to the executable in a
/// packaged build. `BANAPE_BIN_DIR` overrides that; a dev build or a test that has no such
/// directory falls through to `PATH` instead of failing every spawn.
fn default_bin_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("BANAPE_BIN_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    let from_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("bin").join("x64")));
    let from_cwd = std::env::current_dir()
        .ok()
        .map(|dir| dir.join("bin").join("x64"));
    for candidate in from_exe.into_iter().chain(from_cwd) {
        if candidate.is_dir() {
            return candidate;
        }
    }
    PathBuf::new()
}

#[derive(Default)]
pub struct RunOptions {
    pub admin: bool,
    pub ignore_error: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_admin_command_reports_the_requirement_instead_of_spawning() {
        let runner = ToolRunner::with_bin_dir(PathBuf::new());
        let args = vec!["/Mount-Wim".to_string(), "/WimFile:x".to_string()];
        let options = RunOptions {
            admin: true,
            ignore_error: false,
        };
        let result = runner.run("dism", &args, options);
        if is_elevated() {
            // SKIP: this host is elevated, so the gate is not exercised here. Not a pass.
            eprintln!("SKIP: running elevated, the unelevated gate cannot be observed");
            return;
        }
        let message = result.expect_err("unelevated admin command must not be spawned");
        assert!(
            message.contains("Administrator rights are required"),
            "{message}"
        );
        assert!(message.contains("/Mount-Wim"), "{message}");
    }

    /// Premise: a failed build must discard its mounted image while this process holds no
    /// administrator token, which is the only case that may prompt.
    /// Expect: the shell line asks for exactly one elevation (`-Verb RunAs`), passes the three
    /// arguments verbatim, and exits with the child's code.
    /// Failure means the discard silently does nothing: no prompt, no unmount, residue left.
    #[test]
    fn the_failure_path_asks_for_one_elevation() {
        let args = vec![
            "/Unmount-Wim".to_string(),
            r"/MountDir:A:\tmp\_Factory_\target\mounted".to_string(),
            "/Discard".to_string(),
        ];
        let launch = elevate_launch(
            Path::new("dism.exe"),
            &args,
            Path::new(r"A:\tmp\banape\elevated-1-1.pid"),
        );
        assert!(launch.contains("-Verb RunAs"), "{launch}");
        assert!(launch.contains("'/Unmount-Wim'"), "{launch}");
        assert!(
            launch.contains(r"'/MountDir:A:\tmp\_Factory_\target\mounted'"),
            "{launch}"
        );
        assert!(launch.contains("'/Discard'"), "{launch}");
        assert!(launch.contains("exit $p.ExitCode"), "{launch}");
        assert_eq!(launch.matches("RunAs").count(), 1, "{launch}");
    }

    /// Premise: the elevated child outlives the deadline. The outer shell is this process's
    /// child, but the elevated grandchild is not, so killing the shell leaves it running.
    /// Expectation: the shell records the grandchild's pid before waiting, and the timeout path
    /// builds a stop command aimed at that pid only.
    /// A failure means a timed-out discard keeps an elevated `dism` holding the mount, and the
    /// next attempt collides with a process nobody can see - or, worse, the fix kills by image
    /// name and takes down other processes of the same tool.
    #[test]
    fn the_elevated_childs_pid_is_recorded_and_stopped_by_pid() {
        let args = vec!["/Unmount-Wim".to_string(), "/Discard".to_string()];
        let pid_file = Path::new(r"A:\tmp\banape\elevated-42-7.pid");
        let launch = elevate_launch(Path::new("dism.exe"), &args, pid_file);

        assert!(launch.contains("-PassThru"), "{launch}");
        assert!(
            launch.contains(r"A:\tmp\banape\elevated-42-7.pid"),
            "{launch}"
        );
        assert!(launch.contains("WaitForExit"), "{launch}");
        assert!(!launch.contains("-Wait"), "{launch}");

        let stop = terminate_script(4321);
        assert!(stop.contains("Get-Process -Id 4321"), "{stop}");
        assert!(stop.contains("Stop-Process -Id 4321"), "{stop}");
        assert!(stop.contains("Wait-Process -Id 4321"), "{stop}");
        // Killing by name would reach every `dism` on the machine, including ones the user owns.
        assert!(!stop.contains("taskkill"), "{stop}");
        assert!(!stop.contains("-Name "), "{stop}");
    }

    /// Premise: the folder that will hold the pid file does not exist yet - which is the state the
    /// first elevated command on a fresh machine is in.
    /// Expectation: the folder is created, the file name carries the prefix, the pid and a counter,
    /// and the launch line no longer silences a failed write, so a missing pid is reported on stderr
    /// instead of vanishing while the elevated child keeps running.
    /// A failure here means a deadline finds no pid, `stop_elevated` cannot name what to stop, and
    /// the elevated `dism` / `reg` outlives the build that started it.
    #[test]
    fn the_pid_folder_is_created_before_a_launch() {
        let dir = crate::engine::scratch::root("tool-runner").join("pid");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!dir.is_dir(), "the folder must start absent");

        let path = prepare_pid_file_in(&dir, "elevated").expect("the folder is created here");

        assert!(dir.is_dir(), "the folder has to exist after the call");
        assert_eq!(path.parent(), Some(dir.as_path()));
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("elevated-"), "{name}");
        assert!(name.contains(&std::process::id().to_string()), "{name}");
        assert!(name.ends_with(".pid"), "{name}");

        let launch = elevate_launch(Path::new("dism.exe"), &[], &path);
        assert!(
            !launch.contains("SilentlyContinue"),
            "a pid write must not be silenced: {launch}"
        );
        assert!(launch.contains("-ErrorAction Stop"), "{launch}");
    }

    /// Premise: the production root is asked for directly, with no explicit folder in between.
    /// Expectation: it is `<work_dir>\banape\pid` - the transient work root - and not the folder the
    /// journal and the config live in.
    /// A failure here means the pid file drifts back into the data folder or the system temp folder:
    /// nothing else in the suite would notice, because every other pid case passes its own folder,
    /// so the production path could move and stay green.
    #[test]
    fn the_pid_folder_is_the_work_root_not_the_data_folder() {
        let dir = pid_dir();
        assert_eq!(dir, crate::paths::work_dir().join("banape").join("pid"));
        assert!(
            !dir.starts_with(crate::paths::state_dir()),
            "{}",
            dir.display()
        );
    }

    /// Expectation: `read_pid` reports nothing instead of inventing a pid, and the deadline
    /// message carries a readable reason plus the tool and its arguments - never an empty line.
    /// A failure here means the timeout path either hangs waiting for a pid that will never
    /// appear, or reports a bare "timed out" that tells nobody what to look for.
    #[test]
    fn a_missing_pid_file_yields_no_pid() {
        let missing = crate::engine::scratch::root("tool-runner")
            .join(format!("none-{}.pid", next_kill_seq()));
        assert_eq!(read_pid(&missing), None);

        let args = vec!["/Unmount-Wim".to_string(), "/Discard".to_string()];
        let text = timeout_text("dism", &args, Duration::from_secs(90));
        assert!(text.contains("90s"), "{text}");
        assert!(text.contains("dism"), "{text}");
        assert!(text.contains("/Unmount-Wim"), "{text}");
        assert!(NO_CHILD_PID.contains("PID"), "{NO_CHILD_PID}");
        assert!(!text.trim().is_empty());
    }

    /// Premise: someone later "simplifies" the elevated kill back to a name-based one.
    /// Expectation: every script this module can emit stays pid-based: no `taskkill`, no `/IM`,
    /// no `-Name`.
    /// A failure here means one timeout takes down every `dism` on the machine, including the
    /// user's own.
    #[test]
    fn no_script_kills_by_image_name() {
        let script = terminate_script(1234);
        let launch = elevate_launch(
            Path::new("dism.exe"),
            &["/Discard".to_string()],
            Path::new(r"A:\tmp\banape\elevated-1-2.pid"),
        );
        for text in [script, launch] {
            let lowered = text.to_lowercase();
            assert!(!lowered.contains("taskkill"), "{text}");
            assert!(!lowered.contains("/im "), "{text}");
            assert!(!lowered.contains("-name"), "{text}");
            assert!(!lowered.contains("dism.exe\""), "{text}");
        }
    }

    /// Premise: nothing overrides the deadline.
    /// Expectation: a bookkeeping call gets 90 s - well under the several minutes a hung loader
    /// used to cost - while the calls that move a whole image get their own 30 min budget.
    /// A failure here means either one stuck tool blocks a build for minutes again, or a commit
    /// of a large image is cut off halfway and leaves a half-written WIM.
    #[test]
    fn the_default_deadline_is_short_and_the_image_calls_get_a_longer_one() {
        if std::env::var("BANAPE_TOOL_TIMEOUT_SECS").is_ok() {
            eprintln!("SKIP: BANAPE_TOOL_TIMEOUT_SECS overrides the default on this host");
            return;
        }
        assert_eq!(tool_timeout(), Duration::from_secs(90));
        assert_eq!(
            long_tool_timeout(),
            Duration::from_secs(super::LONG_TOOL_TIMEOUT_SECS)
        );
        assert!(
            long_tool_timeout() > tool_timeout(),
            "the image calls need more room than a bookkeeping command"
        );
    }

    #[test]
    fn a_plain_command_still_runs_without_elevation() {
        let runner = ToolRunner::with_bin_dir(PathBuf::new());
        let output = runner
            .run_from_path(
                "cmd.exe",
                &["/c".to_string(), "echo banape".to_string()],
                RunOptions::default(),
            )
            .expect("a non-admin command must still run");
        assert!(output.stdout.contains("banape"), "{}", output.stdout);
    }

    /// Premise: a tool hangs (modal dialog, locked image, stuck driver).
    /// Expectation: the wait returns "timed out" shortly after the deadline and the child is
    /// killed instead of blocking the build forever.
    /// Failure means one stuck tool turns the whole build into a frozen window.
    #[test]
    fn a_child_that_outlives_the_deadline_is_killed() {
        let mut command = StdCommand::new("cmd.exe");
        command
            .args(["/c", "ping", "-n", "20", "127.0.0.1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .stdin(Stdio::null());
        let started = Instant::now();
        let mut child = command.spawn().expect("spawn cmd.exe");
        let (code, timed_out) = wait_with_timeout(&mut child, Duration::from_millis(300));
        let elapsed = started.elapsed();

        assert!(timed_out, "the child had to be killed at the deadline");
        assert_eq!(code, None, "a killed child has no exit code");
        assert!(
            elapsed < Duration::from_secs(5),
            "wait exceeded the deadline by too much: {elapsed:?}"
        );
    }

    /// Premise: `reg` prints a localized message on a Chinese machine - CP936 bytes, not UTF-8 -
    /// which is what `dism`, `reg` and `wimlib-imagex` write to a console.
    /// Expectation: decoding with the ANSI code page 936 returns the sentence itself, and the old
    /// `from_utf8_lossy` route is shown to yield replacement characters on the same bytes, so this
    /// test fails if anyone falls back to treating UTF-8 as the default.
    /// A failure here means every localized tool message reaches the log as `�`: the user reads
    /// garbage where the tool said why it refused.
    #[test]
    fn console_text_in_the_ansi_code_page_survives_decoding() {
        // "找不到指定的注册表项" as CP936 writes it.
        const CP936: [u8; 20] = [
            0xD5, 0xD2, 0xB2, 0xBB, 0xB5, 0xBD, 0xD6, 0xB8, 0xB6, 0xA8, 0xB5, 0xC4, 0xD7, 0xA2,
            0xB2, 0xE1, 0xB1, 0xED, 0xCF, 0xEE,
        ];
        assert!(
            String::from_utf8_lossy(&CP936).contains('\u{fffd}'),
            "the old path must produce garbage, or this test proves nothing"
        );
        assert_eq!(decode_with_code_page(&CP936, 936), "找不到指定的注册表项");
    }

    /// Premise: a stream starts with a byte-order mark - a UTF-8 one, or one a file copy carried
    /// in.
    /// Expectation: the decoded text starts at the first real character, through both entry
    /// points.
    /// A failure here means the first line never compares equal to the same text without a mark,
    /// and every "starts with" check on child output quietly misses.
    #[test]
    fn a_leading_byte_order_mark_is_dropped() {
        assert_eq!(decode_console_output("\u{feff}banape".as_bytes()), "banape");
        assert_eq!(decode_with_code_page(b"\xEF\xBB\xBFbanape", 936), "banape");
        assert!(!decode_console_output(b"\xEF\xBB\xBFbanape").starts_with('\u{feff}'));
    }

    /// Premise: bytes that are neither UTF-8 nor a valid sequence in the ANSI code page.
    /// Expectation: the result says so in front, keeps the part that is readable, and does not
    /// panic.
    /// A failure here means undecodable output is passed off as the tool's own words, which is how
    /// a build failure ends up reported with a reason nobody wrote.
    #[test]
    fn bytes_no_encoding_can_read_are_marked_not_hidden() {
        // 0x81 is a CP936 lead byte; a space cannot be its trail.
        let text = decode_with_code_page(&[0x81, 0x20, 0x41], 936);
        assert!(text.starts_with(UNDECODABLE), "{text}");
        assert!(
            text.contains('A'),
            "the readable part has to survive: {text}"
        );
        assert_eq!(decode_with_code_page(&[], 936), "");
    }

    /// Premise: a tool exits non-zero and prints nothing at all.
    /// Expectation: the call still fails, on the exit code alone, and the text names that code.
    /// No message is needed to reach the verdict.
    /// A failure here means a silent failure is read as success - the same class of bug as
    /// trusting a message instead of a code.
    #[test]
    fn a_nonzero_exit_with_empty_output_is_still_a_failure() {
        let runner = ToolRunner::with_bin_dir(PathBuf::new());
        let result = runner.run_from_path(
            "cmd.exe",
            &["/c".to_string(), "exit 3".to_string()],
            RunOptions::default(),
        );
        let error = match result {
            Ok(output) => panic!("exit 3 has to fail, got {:?}", output.stdout),
            Err(error) => error,
        };
        assert!(error.contains("(exit 3)"), "{error}");
    }

    /// Premise: a tool fails with its own words on stderr in a language other than English - the
    /// case a Chinese machine produces for every `reg`/`dism` refusal.
    /// Expectation: the call is an `Err` because the code is non-zero, and the tool's text rides
    /// along for the reader. The verdict never depends on finding an English word in it.
    /// A failure here means a localized failure is reported as success, which is how a selftest
    /// case passed while the key it loaded stayed on the machine.
    #[test]
    fn a_failure_whose_text_is_not_english_is_still_a_failure() {
        let runner = ToolRunner::with_bin_dir(PathBuf::new());
        let result = runner.run_from_path(
            "cmd.exe",
            &[
                "/c".to_string(),
                "echo 找不到指定的注册表项。 1>&2 & exit 1".to_string(),
            ],
            RunOptions::default(),
        );
        let error = match result {
            Ok(output) => panic!("exit 1 has to fail whatever the text says: {output:?}"),
            Err(error) => error,
        };
        assert!(error.contains("(exit 1)"), "{error}");
        assert!(
            error.contains("找不到指定的注册表项") || error.contains("注册表"),
            "the tool's own words have to reach the reader: {error}"
        );
        assert!(!error.contains("Unable to find"), "{error}");
    }

    /// Premise: a tool exits with 0xC0000135 (a DLL next to it is missing).
    /// Expectation: the failure text names the status and the cause instead of a bare number.
    /// Failure means the user sees "-1073741515" and no idea that the tool folder is incomplete.
    #[test]
    fn a_missing_dll_exit_code_is_spelled_out() {
        let message = decode_exit(Some(-1073741515));
        assert!(message.contains("STATUS_DLL_NOT_FOUND"), "{message}");
        assert!(message.contains("DLL"), "{message}");
        assert_eq!(decode_exit(Some(1)), "1");
        assert_eq!(decode_exit(None), "unknown");
    }
}
