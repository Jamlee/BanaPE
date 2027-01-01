//! Where this crate writes, split by what the file is.
//!
//! Two kinds, two rules:
//!
//! - **Transient work files** (a pid file, a test's mount folder) go under [`work_dir`]. They are
//!   disposable by definition, and the machine keeps its system drive free.
//! - **State that outlives the process** (the journal, the config) goes under [`state_dir`]: the
//!   user's own data folder. A temp cleanup must never be able to take it away: the journal names
//!   mounts and registry hives the next run - possibly elevated - has to clear, and losing it
//!   leaves them on the machine with nothing that knows about them. On Windows that folder is
//!   `%LOCALAPPDATA%\BanaPE`, while the preferences live in `%APPDATA%\BanaPE`: the two are
//!   different folders, not siblings inside one app folder.
//!
//! Neither kind is ever resolved against the process working directory: an app started from a
//! different folder used to read a different file, or none.
//!
//! Where each lands, per platform (the first line that applies wins):
//!
//! | platform | work files | state |
//! |---|---|---|
//! | Windows | `BANAPE_WORK_DIR`, else `A:\tmp` | `BANAPE_STATE_DIR`, else `%LOCALAPPDATA%\BanaPE`, else `%APPDATA%\BanaPE`, else `<work_dir>\BanaPE` |
//! | Linux | `BANAPE_WORK_DIR`, else `$TMPDIR`, else `/tmp` | `BANAPE_STATE_DIR`, else `$XDG_STATE_HOME/BanaPE`, else `$HOME/.local/state/BanaPE`, else `<work_dir>/BanaPE` |
//! | macOS | `BANAPE_WORK_DIR`, else `$TMPDIR`, else `/tmp` | `BANAPE_STATE_DIR`, else `$HOME/Library/Application Support/BanaPE`, else `<work_dir>/BanaPE` |
//!
//! `A:\tmp` is a Windows-only default: on the other platforms that path means nothing, so they use
//! their own standard temporary root, which is what a CI runner on those platforms expects. An
//! empty variable value counts as unset; a value that is set is used verbatim - the folder is then
//! proven writable by [`prepare_dir`], which reports a root that cannot be written instead of
//! quietly moving the files somewhere else.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

const APP_DIR_NAME: &str = "BanaPE";

/// Root of this app's transient files. The caller creates its own subfolder under it.
pub fn work_dir() -> PathBuf {
    work_dir_from(std::env::var_os("BANAPE_WORK_DIR").as_deref())
}

/// Resolution of [`work_dir`] without touching the environment, so both branches are testable.
fn work_dir_from(explicit: Option<&OsStr>) -> PathBuf {
    match explicit.filter(|value| !value.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => default_work_dir(),
    }
}

/// The work drive on Windows: the machine keeps its system drive free.
#[cfg(target_os = "windows")]
fn default_work_dir() -> PathBuf {
    PathBuf::from(r"A:\tmp")
}

/// Everywhere else: `TMPDIR`, else `/tmp` - the standard library's own rule for `temp_dir`, which
/// is the root a CI runner on that platform provides.
#[cfg(not(target_os = "windows"))]
fn default_work_dir() -> PathBuf {
    std::env::temp_dir()
}

/// Root of the files that must survive a restart.
pub fn state_dir() -> PathBuf {
    state_dir_from(std::env::var_os("BANAPE_STATE_DIR").as_deref())
}

/// Resolution of [`state_dir`] without touching the environment, so a test can pin the default
/// value on every platform instead of accepting "some absolute folder".
fn state_dir_from(explicit: Option<&OsStr>) -> PathBuf {
    match explicit.filter(|value| !value.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => platform_state_dir().unwrap_or_else(|| work_dir().join(APP_DIR_NAME)),
    }
}

/// `%LOCALAPPDATA%\BanaPE`, else `%APPDATA%\BanaPE`.
#[cfg(target_os = "windows")]
fn platform_state_dir() -> Option<PathBuf> {
    for name in ["LOCALAPPDATA", "APPDATA"] {
        if let Some(base) = std::env::var_os(name) {
            if !base.is_empty() {
                return Some(PathBuf::from(base).join(APP_DIR_NAME));
            }
        }
    }
    None
}

/// `$XDG_STATE_HOME/BanaPE`, else `$HOME/.local/state/BanaPE`.
#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn platform_state_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_STATE_HOME").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(dir).join(APP_DIR_NAME));
    }
    home_dir().map(|home| home.join(".local").join("state").join(APP_DIR_NAME))
}

/// `$HOME/Library/Application Support/BanaPE`.
#[cfg(target_os = "macos")]
fn platform_state_dir() -> Option<PathBuf> {
    home_dir().map(|home| {
        home.join("Library")
            .join("Application Support")
            .join(APP_DIR_NAME)
    })
}

#[cfg(not(target_os = "windows"))]
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Creates `dir` and proves it can be written into, returning it.
///
/// A root that cannot be created or written is reported with the folder named, never swapped for
/// another one: whoever set `BANAPE_WORK_DIR` (or `BANAPE_STATE_DIR`) asked for that folder, and a
/// silent move would put the file where nobody looks for it. The probe file is removed again; a
/// remove that fails leaves one empty file behind, which is cheaper than a file written into a
/// folder the user cannot write to.
pub fn prepare_dir(dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|error| unwritable(dir, error))?;
    let probe = dir.join(format!(".banape-write-probe-{}", std::process::id()));
    std::fs::write(&probe, b"x").map_err(|error| unwritable(dir, error))?;
    let _ = std::fs::remove_file(&probe);
    Ok(dir.to_path_buf())
}

/// One message for both ways a folder can refuse work, naming the variable that chose it.
fn unwritable(dir: &Path, error: std::io::Error) -> String {
    let remedy = if dir.starts_with(work_dir()) {
        " - BANAPE_WORK_DIR must name a folder this user can write into"
    } else if dir.starts_with(state_dir()) {
        " - BANAPE_STATE_DIR must name a folder this user can write into"
    } else {
        " - BANAPE_WORK_DIR / BANAPE_STATE_DIR choose this folder, and it must be writable here"
    };
    format!("Cannot write into {}: {error}{remedy}", dir.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Premise: neither `BANAPE_WORK_DIR` nor the test root is set.
    /// Expectation: the platform's own standard root is used - `A:\tmp` on Windows, `TMPDIR`/`/tmp`
    /// elsewhere - and never the working directory.
    /// A failure here means a CI job on another platform scatters files into a folder named like a
    /// Windows drive, or the app writes into whatever folder it was started from.
    #[test]
    fn the_work_root_defaults_to_the_platform_root() {
        let root = work_dir_from(None);
        if cfg!(windows) {
            assert_eq!(root, PathBuf::from(r"A:\tmp"));
        } else {
            assert_eq!(root, std::env::temp_dir());
            assert!(root.is_absolute(), "{}", root.display());
        }
        let cwd = std::env::current_dir().expect("a working directory");
        assert!(!root.starts_with(&cwd), "{}", root.display());
    }

    /// Premise: the variable is empty.
    /// Expectation: it counts as unset.
    /// Premise: it holds a folder.
    /// Expectation: that exact folder is used, on every platform, with no rewriting.
    /// A failure here means either a blank value silently disables the override, or a configured
    /// root is bent into a different path than the one the user typed.
    #[test]
    fn an_explicit_work_root_is_used_verbatim() {
        assert_eq!(work_dir_from(Some(OsStr::new(""))), work_dir_from(None));
        assert_eq!(
            work_dir_from(Some(OsStr::new(r"Z:\tmp\banape"))),
            PathBuf::from(r"Z:\tmp\banape")
        );
        assert_eq!(
            work_dir_from(Some(OsStr::new("/var/tmp/banape"))),
            PathBuf::from("/var/tmp/banape")
        );
    }

    /// Premise: a file sits where a folder is needed, which is what a wrong `BANAPE_WORK_DIR` looks
    /// like once it has been created.
    /// Expectation: `prepare_dir` fails and names the folder and the variable; it does not fall back
    /// to another root.
    /// A failure here means the pid file, the mount folder and the test fixtures land in a folder
    /// nobody configured, and only that later step shows a confusing error.
    #[test]
    fn a_root_that_cannot_be_written_is_reported_and_not_replaced() {
        let file = crate::engine::scratch::root("paths").join("not-a-folder");
        std::fs::write(&file, b"x").expect("write the blocking file");
        let wanted = file.join("child");

        let error = prepare_dir(&wanted).expect_err("a file cannot become a folder");

        assert!(error.contains(&wanted.display().to_string()), "{error}");
        assert!(error.contains("BANAPE_WORK_DIR"), "{error}");
        assert!(!wanted.exists(), "nothing may be created under it");
    }

    /// Premise: a folder that does not exist yet.
    /// Expectation: it is created, and the writability probe leaves nothing behind.
    /// A failure here means preparing a root either does not create it or litters it with probe
    /// files on every call.
    #[test]
    fn preparing_a_folder_creates_it_and_leaves_no_probe() {
        let dir = crate::engine::scratch::root("paths")
            .join("made")
            .join("here");

        assert_eq!(prepare_dir(&dir).expect("create the folder"), dir);
        assert!(dir.is_dir(), "{}", dir.display());
        let leftovers: Vec<String> = std::fs::read_dir(&dir)
            .expect("list the folder")
            .filter_map(|item| item.ok())
            .map(|item| item.file_name().to_string_lossy().to_string())
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    /// Premise: no override is set.
    /// Expectation: the state folder is the platform's own data folder, named exactly - on Windows
    /// `%LOCALAPPDATA%\BanaPE`, on Linux `$XDG_STATE_HOME/BanaPE` or `$HOME/.local/state/BanaPE`, on
    /// macOS `$HOME/Library/Application Support/BanaPE`. It is not the working directory, and not the
    /// temporary folder or anything under it.
    /// A failure here means the journal and the config went back into a folder a temp cleanup
    /// empties, which leaves mounts and registry hives on the machine with nothing that knows about
    /// them - "an absolute path outside the cwd" is not enough to catch that.
    #[test]
    fn the_state_root_is_the_users_data_folder_not_a_temp_folder() {
        let state = state_dir_from(None);
        let temp = std::env::temp_dir();

        if cfg!(windows) {
            let local = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .expect("LOCALAPPDATA is where the roaming-free app data lives");
            assert_eq!(state, local.join("BanaPE"));
        } else if cfg!(target_os = "macos") {
            let home = std::env::var_os("HOME").map(PathBuf::from).expect("HOME");
            assert_eq!(
                state,
                home.join("Library")
                    .join("Application Support")
                    .join("BanaPE")
            );
        } else if let Some(xdg) = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
            assert_eq!(state, PathBuf::from(xdg).join("BanaPE"));
        } else {
            let home = std::env::var_os("HOME").map(PathBuf::from).expect("HOME");
            assert_eq!(state, home.join(".local").join("state").join("BanaPE"));
        }

        assert_ne!(state, temp, "state must not be the temporary folder");
        assert!(!state.starts_with(&temp), "{}", state.display());
        let cwd = std::env::current_dir().expect("a working directory");
        assert!(!state.starts_with(&cwd), "{}", state.display());
        assert_eq!(
            state_dir_from(Some(OsStr::new(r"D:\state"))),
            PathBuf::from(r"D:\state"),
            "an explicit root is used verbatim"
        );
        assert_eq!(
            state_dir_from(Some(OsStr::new(""))),
            state,
            "an empty value counts as unset"
        );
    }
}
