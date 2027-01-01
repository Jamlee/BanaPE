//! Persistent user preferences, kept outside the working directory.
//!
//! Path: `%APPDATA%\BanaPE\prefs.json` (override the directory with `BANAPE_PREFS_DIR`
//! for tests and portable runs). M6: resolving preferences against the process working
//! directory lost a saved language whenever the app started elsewhere.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const PREFS_DIR_NAME: &str = "BanaPE";
const PREFS_FILE_NAME: &str = "prefs.json";

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Prefs {
    /// Interface language tag, or `null` to follow the system display language.
    #[serde(default)]
    language: Option<String>,
}

/// Directory that holds the user's preferences: `BANAPE_PREFS_DIR` first, then
/// `%APPDATA%\BanaPE`. Never the current working directory.
pub fn prefs_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("BANAPE_PREFS_DIR") {
        if !dir.is_empty() {
            return Ok(PathBuf::from(dir));
        }
    }
    let appdata = std::env::var_os("APPDATA")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "APPDATA is not set; cannot locate the preferences directory".to_string())?;
    Ok(PathBuf::from(appdata).join(PREFS_DIR_NAME))
}

/// Full path of `prefs.json`.
pub fn prefs_file() -> Result<PathBuf, String> {
    Ok(prefs_dir()?.join(PREFS_FILE_NAME))
}

/// Saved interface language tag, `None` when the file is absent, unreadable, or
/// stores `null` (follow the system). Validation of the tag belongs to the caller.
pub fn load_language() -> Option<String> {
    let path = prefs_file().ok()?;
    load_language_in(&path)
}

/// Same as [`load_language`] for an explicit file path.
pub fn load_language_in(path: &Path) -> Option<String> {
    let data = std::fs::read_to_string(path).ok()?;
    let prefs: Prefs = serde_json::from_str(&data).ok()?;
    prefs.language.filter(|tag| !tag.is_empty())
}

/// Pin the interface language (`Some(tag)`) or clear it (`None`, follow the system).
pub fn save_language(language: Option<&str>) -> Result<(), String> {
    let path = prefs_file()?;
    save_language_in(&path, language)
}

/// Same as [`save_language`] for an explicit file path, creating parent directories
/// as needed. `None` writes `"language": null` so the file stays valid JSON.
pub fn save_language_in(path: &Path, language: Option<&str>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create preferences directory: {e}"))?;
    }
    let prefs = Prefs {
        language: language.map(str::to_string),
    };
    let data = serde_json::to_string_pretty(&prefs)
        .map_err(|e| format!("Failed to serialize preferences: {e}"))?;
    std::fs::write(path, data).map_err(|e| format!("Failed to write preferences: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Precondition: a scratch directory outside the repository (`A:\tmp` on Windows).
    // Expected: saving `Some("ja")` and reading it back returns the same tag; saving
    // `None` writes `"language": null` and reads back as `None`; a missing file and an
    // unsupported tag round-trip verbatim (the UI layer validates the tag).
    // Failure: the saved language is lost between launches when the app starts in a
    // different working directory, which is M6.
    #[test]
    fn language_round_trips_through_prefs_json() {
        // Work root from one place: `BANAPE_TEST_TMP`, else `A:\tmp`. No fallback to the system
        // temp folder, which sits on the drive that has to stay free.
        let dir = crate::engine::scratch::root("prefs");
        let path = dir.join("prefs.json");
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(
            load_language_in(&path),
            None,
            "missing file reads as follow-system"
        );

        save_language_in(&path, Some("ja")).expect("save pinned language");
        assert_eq!(load_language_in(&path), Some("ja".to_string()));

        save_language_in(&path, Some("de-DE")).expect("save unsupported tag");
        assert_eq!(load_language_in(&path), Some("de-DE".to_string()));

        save_language_in(&path, None).expect("clear language");
        let raw = std::fs::read_to_string(&path).expect("read prefs");
        assert!(raw.contains(r#""language": null"#), "{raw}");
        assert_eq!(load_language_in(&path), None);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
