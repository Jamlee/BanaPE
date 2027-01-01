//! The build button's elevation gate.
//!
//! `dism /Mount-Wim`, `reg load HKLM\...` and `wimlib mount` need an administrator token, and
//! `banape_core::engine::tool_runner` refuses to spawn such a command from an ordinary session
//! instead of letting it fail inside the step. A build pressed from an ordinary session can
//! therefore never start: the press writes the wizard state to a resume file, relaunches the
//! whole app through one UAC prompt, and the elevated copy restores the same wizard on step 3.
//! The restored copy waits for the user to confirm and press the build button again; it never
//! starts the build automatically.
//!
//! The resume file is not a cryptographic boundary and does not defend against an attacker
//! running as the same user: `%LOCALAPPDATA%` is writable by that user. The no-auto-start rule
//! and the rename-before-read claim narrow the check-to-use window but are not a seal.
//!
//! The path travels in the command line (`--resume-build <file>`) rather than in an environment
//! variable or `banape_core::api::relaunch_elevated`: that helper forwards this process's own
//! `args()` verbatim and takes no parameter for a new one, so it cannot carry a path, and
//! `ShellExecuteW("runas")` passing the caller's environment block to the child is not a promise
//! worth relying on.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The command-line flag the elevated copy reads to find its resume file.
pub const RESUME_FLAG: &str = "--resume-build";

/// What a press on the build button does before the engine starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildGate {
    /// The process holds an administrator token: start the engine now.
    Run,
    /// No administrator token: write the resume file and relaunch elevated.
    Relaunch,
    /// The UAC prompt from an earlier press is still open: ignore this press.
    Ignore,
}

/// Decide what a press does, from the two facts the caller cannot invent.
pub fn build_gate(elevated: bool, relaunch_pending: bool) -> BuildGate {
    if relaunch_pending {
        BuildGate::Ignore
    } else if elevated {
        BuildGate::Run
    } else {
        BuildGate::Relaunch
    }
}

/// The `params` string handed to `ShellExecuteW`: the flag, then the path in quotes so a
/// directory name with a space stays one argument.
pub fn relaunch_params(path: &Path) -> String {
    format!("\"{}\" \"{}\"", RESUME_FLAG, path.display())
}

/// The resume file named on this command line, or `None` when the flag is absent.
pub fn resume_from_args<I, S>(args: I) -> Option<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg.as_ref() == RESUME_FLAG {
            return args.next().map(|value| PathBuf::from(value.as_ref()));
        }
    }
    None
}

/// The wizard state the elevated copy resumes from: what step 3 shows and what the engine reads
/// (`banape_core::engine::config::AppConfig`).
#[derive(Clone, Debug, PartialEq)]
pub struct Resume {
    pub src_folder: String,
    pub output_path: String,
    pub output_mode: String,
    pub boot_index: u32,
    pub adk_path: String,
    pub locale: Option<String>,
    /// Component switches as `(id, enabled)`, in the order the wizard holds them.
    pub components: Vec<(String, bool)>,
}

impl Resume {
    pub fn to_json(&self) -> String {
        let components: Vec<serde_json::Value> = self
            .components
            .iter()
            .map(|(id, enabled)| serde_json::json!({ "id": id, "enabled": enabled }))
            .collect();
        serde_json::json!({
            "srcFolder": self.src_folder,
            "outputPath": self.output_path,
            "outputMode": self.output_mode,
            "bootIndex": self.boot_index,
            "adkPath": self.adk_path,
            "locale": self.locale,
            "components": components,
        })
        .to_string()
    }

    /// Read a resume file. A key the writer did not have falls back to the wizard default, so a
    /// file from an older build still restores the source instead of failing outright; only a
    /// file with no source folder is refused, because everything after it would build nothing.
    pub fn from_json(text: &str) -> Result<Self, String> {
        let value: serde_json::Value = serde_json::from_str(text)
            .map_err(|error| format!("resume file is not JSON: {error}"))?;
        let text_field = |key: &str| {
            value
                .get(key)
                .and_then(|item| item.as_str())
                .unwrap_or_default()
                .to_string()
        };
        let src_folder = text_field("srcFolder");
        if src_folder.is_empty() {
            return Err("resume file names no source folder".to_string());
        }
        let components = value
            .get("components")
            .and_then(|item| item.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let id = item.get("id")?.as_str()?.to_string();
                        let enabled = item.get("enabled")?.as_bool()?;
                        Some((id, enabled))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            src_folder,
            output_path: text_field("outputPath"),
            output_mode: text_field("outputMode"),
            boot_index: value
                .get("bootIndex")
                .and_then(|item| item.as_u64())
                .unwrap_or(1) as u32,
            adk_path: text_field("adkPath"),
            locale: value
                .get("locale")
                .and_then(|item| item.as_str())
                .map(str::to_string),
            components,
        })
    }
}

/// `%LOCALAPPDATA%\BanaPE\resume-build.json`: the per-user folder `prefs.json` already lives in,
/// so an elevated copy running as the same account reads the file this process just wrote.
///
/// This is elevation handoff state, not a temporary file: it stays under `%LOCALAPPDATA%\BanaPE\`,
/// is not removed by temporary-file cleanup, and is read across processes under the same user's
/// ACL by the unelevated parent and its elevated child.
pub fn resume_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("BanaPE").join("resume-build.json"))
}

pub fn write_resume(path: &Path, resume: &Resume) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    std::fs::write(path, resume.to_json())
        .map_err(|error| format!("could not write {}: {error}", path.display()))
}

/// Claim `path` by renaming it to a unique sibling before reading. Rename is the atomic claim:
/// a second taker sees the original path gone instead of reading the same bytes twice, and the
/// claimed copy is removed as soon as it has been read (even when parsing fails).
pub fn take_resume(path: &Path) -> Result<Resume, String> {
    let claimed = claimed_resume_path(path);
    std::fs::rename(path, &claimed)
        .map_err(|error| format!("could not claim {}: {error}", path.display()))?;
    let text = match std::fs::read_to_string(&claimed) {
        Ok(text) => text,
        Err(error) => {
            let _ = std::fs::remove_file(&claimed);
            return Err(format!("could not read {}: {error}", claimed.display()));
        }
    };
    let _ = std::fs::remove_file(&claimed);
    Resume::from_json(&text)
}

/// `resume.claimed-*`: the unique sibling that atomically claims `path` for reading. Like
/// `resume-build.json`, this is elevation handoff state, not a temporary file: it stays under
/// `%LOCALAPPDATA%\BanaPE\`, is not removed by temporary-file cleanup, and is read across
/// processes under the same user's ACL until the claim consumes and removes it.
fn claimed_resume_path(path: &Path) -> PathBuf {
    static CLAIM_SEQ: AtomicU64 = AtomicU64::new(0);
    let sequence = CLAIM_SEQ.fetch_add(1, Ordering::Relaxed);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let stem = path
        .file_stem()
        .and_then(|part| part.to_str())
        .unwrap_or("resume");
    let extension = path
        .extension()
        .and_then(|part| part.to_str())
        .unwrap_or("json");
    path.with_file_name(format!(
        "{stem}.claimed-{}-{stamp}-{sequence}.{extension}",
        std::process::id()
    ))
}

/// Start this executable elevated through one UAC prompt, with `resume` named on its command line.
#[cfg(target_os = "windows")]
pub fn relaunch_elevated(resume: &Path) -> Result<(), String> {
    use std::ffi::c_void;

    #[link(name = "shell32")]
    unsafe extern "system" {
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

    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let dir = exe
        .parent()
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    let op = wide("runas");
    let file = wide(&exe.display().to_string());
    let params = wide(&relaunch_params(resume));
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
    // ShellExecuteW returns a value greater than 32 on success; 1223 is "the user declined",
    // anything else here is a launch failure worth showing.
    let code = result as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW(runas) failed with code {code}"))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn relaunch_elevated(_resume: &Path) -> Result<(), String> {
    Err("elevation is a Windows-only concept".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Premise: the process already holds an administrator token, and no press is pending.
    // Expected: Run, so the engine starts on the first press.
    // On failure: a build that could start waits for a UAC prompt it does not need.
    #[test]
    fn an_elevated_press_starts_the_engine() {
        assert_eq!(build_gate(true, false), BuildGate::Run);
    }

    // Premise: an ordinary session, no press pending.
    // Expected: Relaunch, because `dism /Mount-Wim` is refused before it is spawned.
    // On failure: the build dies inside step 3 and the wizard state is lost.
    #[test]
    fn an_unelevated_press_relaunches_once() {
        assert_eq!(build_gate(false, false), BuildGate::Relaunch);
    }

    // Premise: the UAC prompt from an earlier press is still open (either token state).
    // Expected: Ignore, so a second click cannot raise a second prompt or a second window.
    // On failure: a double click spawns two elevated copies building the same target.
    #[test]
    fn a_press_while_the_prompt_is_open_is_ignored() {
        assert_eq!(build_gate(false, true), BuildGate::Ignore);
        assert_eq!(build_gate(true, true), BuildGate::Ignore);
    }

    // Premise: a resume file carrying every field the wizard writes.
    // Expected: identical state after a JSON round trip.
    // On failure: the elevated copy opens with a different source or a different target.
    #[test]
    fn the_resume_round_trips_through_json() {
        let resume = Resume {
            src_folder: "A:\\iso\\24h2".to_string(),
            output_path: "D:".to_string(),
            output_mode: "iso".to_string(),
            boot_index: 2,
            adk_path: "C:\\Program Files (x86)\\Windows Kits".to_string(),
            locale: Some("ja".to_string()),
            components: vec![("msi".to_string(), true), ("notepad".to_string(), false)],
        };
        let text = resume.to_json();
        assert_eq!(Resume::from_json(&text).expect("resume parses"), resume);
    }

    // Premise: a file that names the source but carries nothing else (an older writer).
    // Expected: the source is kept and the rest falls back to the wizard default.
    // On failure: a slightly older resume file aborts the whole restore.
    #[test]
    fn a_partial_resume_keeps_the_source_and_defaults_the_rest() {
        let resume =
            Resume::from_json(r#"{"srcFolder":"A:\\iso\\24h2"}"#).expect("partial resume parses");
        assert_eq!(resume.src_folder, "A:\\iso\\24h2");
        assert_eq!(resume.boot_index, 1);
        assert_eq!(resume.output_mode, "");
        assert!(resume.components.is_empty());
    }

    // Premise: a file with no source folder.
    // Expected: an error, because a restored wizard with no source can build nothing.
    // On failure: the elevated window opens on step 3 with an empty source and a dead button.
    #[test]
    fn a_resume_without_a_source_is_refused() {
        assert!(Resume::from_json(r#"{"outputPath":"D:"}"#).is_err());
        assert!(Resume::from_json("not json").is_err());
    }

    // Premise: a resume path inside a directory whose name has a space.
    // Expected: one quoted flag plus one quoted path, so the elevated copy reads both as one
    // argument pair; and the same flag is read back from that command line.
    // On failure: `ShellExecuteW` splits the path and the elevated copy resumes nothing.
    #[test]
    fn the_command_line_carries_the_resume_path_quoted() {
        let path = PathBuf::from("A:\\tmp\\resume build\\resume.json");
        assert_eq!(
            relaunch_params(&path),
            "\"--resume-build\" \"A:\\tmp\\resume build\\resume.json\""
        );
        let args = [
            "banape.exe",
            RESUME_FLAG,
            "A:\\tmp\\resume build\\resume.json",
        ];
        assert_eq!(
            resume_from_args(args),
            Some(PathBuf::from("A:\\tmp\\resume build\\resume.json"))
        );
    }

    // Premise: an ordinary start with no flag.
    // Expected: no resume, so the wizard opens empty.
    // On failure: an ordinary start would try to restore whatever file it found.
    #[test]
    fn an_ordinary_start_reads_no_resume() {
        assert_eq!(resume_from_args(["banape.exe"]), None);
        assert_eq!(resume_from_args(["banape.exe", RESUME_FLAG]), None);
    }

    fn ensure_scratch_base(base: &Path) -> Result<(), String> {
        std::fs::create_dir_all(base).map_err(|error| {
            format!(
                "cannot create the resume test scratch root {}: {error}; point BANAPE_TEST_TMP at a writable folder when the work drive is absent (never fall back to the C: drive)",
                base.display()
            )
        })
    }

    fn scratch_dir(tag: &str) -> PathBuf {
        let base = std::env::var_os("BANAPE_TEST_TMP")
            .map(PathBuf::from)
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| PathBuf::from(r"A:\tmp"));
        ensure_scratch_base(&base).unwrap_or_else(|reason| panic!("{reason}"));
        let dir = base.join(format!("banape-resume-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap_or_else(|error| {
            panic!(
                "cannot create test scratch folder {}: {error}",
                dir.display()
            )
        });
        dir
    }

    /// Premise: a file occupies the chosen resume-test scratch root, so it cannot be created as a
    /// directory.
    /// Expect: `ensure_scratch_base` reports the path and a `BANAPE_TEST_TMP` remedy instead of
    /// falling back to the system temp directory on C:.
    /// Failure means elevation tests silently write under C: or panic without naming the remedy.
    #[test]
    fn a_resume_test_scratch_root_that_cannot_be_created_fails_with_a_reason() {
        let holder = scratch_dir("root-reason");
        let blocker = holder.join("not-a-directory");
        std::fs::write(&blocker, b"blocker").unwrap();
        let error = ensure_scratch_base(&blocker).expect_err("a file must block the root");
        assert!(error.contains(&blocker.display().to_string()), "{error}");
        assert!(error.contains("BANAPE_TEST_TMP"), "{error}");
        assert!(error.contains("never fall back to the C: drive"), "{error}");
        let _ = std::fs::remove_dir_all(&holder);
    }

    fn sample_resume() -> Resume {
        Resume {
            src_folder: "A:\\iso\\24h2".to_string(),
            output_path: "D:".to_string(),
            output_mode: "iso".to_string(),
            boot_index: 2,
            adk_path: String::new(),
            locale: Some("zh-CN".to_string()),
            components: Vec::new(),
        }
    }

    // Premise: a written resume file at the expected path.
    // Expected: take_resume returns the parsed state and removes both the original path and the
    // unique claimed copy. On failure a second launch can replay the file or a stale copy remains.
    #[test]
    fn take_resume_moves_the_file_before_reading_and_removes_it() {
        let dir = scratch_dir("take");
        let path = dir.join("resume-build.json");
        let resume = sample_resume();
        write_resume(&path, &resume).expect("write resume");
        assert!(path.is_file());

        let taken = take_resume(&path).expect("resume is taken");
        assert_eq!(taken, resume);
        assert!(!path.exists());
        assert_eq!(
            std::fs::read_dir(&dir).expect("list dir").count(),
            0,
            "claimed copy left behind"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Premise: one resume file and two consecutive claim attempts.
    // Expected: the first call succeeds and the second fails because the path is already gone.
    // On failure two elevated launches can both consume the same wizard state.
    #[test]
    fn take_resume_claims_the_file_only_once() {
        let dir = scratch_dir("once");
        let path = dir.join("resume-build.json");
        write_resume(&path, &sample_resume()).expect("write resume");

        assert!(take_resume(&path).is_ok());
        assert!(take_resume(&path).is_err());
        assert_eq!(std::fs::read_dir(&dir).expect("list dir").count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Premise: a resume file whose body is not valid JSON.
    // Expected: parse fails and the claimed file is removed anyway.
    // On failure malformed input leaves a claimed copy that a retry or support pass must clean up.
    #[test]
    fn a_malformed_resume_is_removed_after_reading() {
        let dir = scratch_dir("bad");
        let path = dir.join("resume-build.json");
        std::fs::write(&path, "not json").expect("write malformed resume");

        assert!(take_resume(&path).is_err());
        assert!(!path.exists());
        assert_eq!(std::fs::read_dir(&dir).expect("list dir").count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
