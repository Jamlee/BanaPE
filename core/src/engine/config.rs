use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Config Manager - Load and save configuration
pub struct ConfigManager {
    config_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub src_folder: String,
    #[serde(default = "default_boot_index")]
    pub boot_index: u32,
    #[serde(default)]
    pub adk_path: String,
    #[serde(default)]
    pub components: serde_json::Map<String, serde_json::Value>,
    #[serde(default)]
    pub options: serde_json::Map<String, serde_json::Value>,
    /// Folder the build writes `_Factory_` and `_ISO_` into. Required: a build refuses to start
    /// without it.
    ///
    /// Empty when absent, so an old `config.json` still parses. Core never falls back to a
    /// working directory or an environment variable any more: those decide where a multi-gigabyte
    /// `_Factory_` lands without the user ever picking a folder (measured 2027-01-01: 3.1 GB
    /// inside the repository, while the completion screen named a different, empty folder).
    #[serde(default)]
    pub output_dir: String,
    /// Interface language override (`en`, `zh-CN`, `ja`, `ko`, `ru`).
    ///
    /// `None` means follow the system display language, which is also what an absent or
    /// cleared key reads back as. Core stores the tag verbatim and does not validate it;
    /// the interface layer owns the language list and falls back to `en` on a bad tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
}

fn default_boot_index() -> u32 {
    // Index 1 is the WinPE image on retail media; index 2 is Windows Setup, which must not be
    // serviced for a PE build.
    1
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            src_folder: String::new(),
            boot_index: 1,
            adk_path: String::new(),
            components: serde_json::Map::new(),
            options: serde_json::Map::new(),
            output_dir: String::new(),
            locale: None,
        }
    }
}

impl ConfigManager {
    /// Opens the config file in the user's state folder (`<state_dir>\config.json`), next to the
    /// journal. On Windows that folder is `%LOCALAPPDATA%\BanaPE`, while the preferences live in
    /// `%APPDATA%\BanaPE`: two different folders, so "next to the preferences" would be wrong.
    ///
    /// It used to be `current_dir()\config.json`: an app started from another folder read a
    /// different config, or silently lost the one the user had picked. Nothing here resolves
    /// against the working directory any more.
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            config_path: crate::paths::state_dir().join("config.json"),
        })
    }

    /// Same, against an explicit file - what the tests use, so they never touch the real one.
    pub fn with_path(config_path: PathBuf) -> Self {
        Self { config_path }
    }

    pub fn load(&self) -> AppConfig {
        match std::fs::read_to_string(&self.config_path) {
            Ok(data) => serde_json::from_str(&data).unwrap_or_default(),
            Err(_) => AppConfig::default(),
        }
    }

    pub fn save(&self, config: &AppConfig) -> Result<(), String> {
        let data = serde_json::to_string_pretty(config)
            .map_err(|e| format!("Failed to serialize config: {}", e))?;
        // The state folder does not exist on a fresh profile, and `std::fs::write` does not create
        // it: the first save of a new user used to fail with "the system cannot find the path".
        // `prepare_dir` creates it, proves it writable, and names it when it cannot be used.
        if let Some(parent) = self.config_path.parent() {
            crate::paths::prepare_dir(parent)?;
        }
        std::fs::write(&self.config_path, data)
            .map_err(|e| format!("Failed to write config: {}", e))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{AppConfig, ConfigManager};

    #[test]
    fn default_config_follows_the_system_language() {
        let config = AppConfig::default();
        assert_eq!(config.locale, None);
    }

    /// Premise: the app is started from any folder whatsoever.
    /// Expectation: the config file is `<state_dir>\config.json`, never `<cwd>\config.json`, and
    /// reading through an explicit path touches only that file.
    /// A failure here means two launches from different folders read different configs - or one
    /// reads none - so the folder the user picked for its multi-gigabyte output silently moves.
    #[test]
    fn the_config_file_is_state_not_the_working_directory() {
        let manager = ConfigManager::new().expect("the state folder is resolvable");
        let cwd_config = std::env::current_dir()
            .expect("a working directory")
            .join("config.json");
        assert_ne!(manager.config_path, cwd_config);
        assert_eq!(
            manager.config_path,
            crate::paths::state_dir().join("config.json")
        );

        let explicit = crate::engine::scratch::root("config").join("config.json");
        let _ = std::fs::remove_file(&explicit);
        let scoped = ConfigManager::with_path(explicit.clone());
        assert_eq!(scoped.load().output_dir, "");
        let config = AppConfig {
            output_dir: r"A:\tmp\out".to_string(),
            ..AppConfig::default()
        };
        scoped.save(&config).expect("save into the scratch folder");
        assert_eq!(scoped.load().output_dir, r"A:\tmp\out");
    }

    /// Premise: a fresh profile, where the state folder does not exist yet and the config file sits
    /// in a nested path under it.
    /// Expectation: the first save creates the folder, reports success, and the file is really there
    /// with the value that was saved.
    /// A failure here means every new user's first save fails - the folder the app writes into has
    /// never been created - so the folder picked for the multi-gigabyte output is lost again on the
    /// next start.
    #[test]
    fn a_first_save_creates_the_state_folder() {
        let root = crate::engine::scratch::root("config");
        let nested = root.join("first-save").join("nested");
        let _ = std::fs::remove_dir_all(root.join("first-save"));
        assert!(!nested.is_dir(), "the folder must start absent");

        let file = nested.join("config.json");
        let manager = ConfigManager::with_path(file.clone());
        let config = AppConfig {
            output_dir: r"A:\tmp\out".to_string(),
            ..AppConfig::default()
        };

        manager
            .save(&config)
            .expect("a first save creates its folder");
        assert!(file.is_file(), "{}", file.display());
        assert_eq!(manager.load().output_dir, r"A:\tmp\out");
    }

    #[test]
    fn config_without_locale_reads_as_following_the_system() {
        let config: AppConfig = serde_json::from_str(r#"{"src_folder":"D:/wim"}"#).expect("config");
        assert_eq!(config.locale, None);
        assert_eq!(config.src_folder, "D:/wim");
        assert_eq!(config.boot_index, 1);
    }

    #[test]
    fn a_pinned_locale_round_trips() {
        let config = AppConfig {
            locale: Some("ja".to_string()),
            ..Default::default()
        };
        let json = serde_json::to_string(&config).expect("serialize");
        assert!(json.contains(r#""locale":"ja""#), "{json}");
        let back: AppConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.locale.as_deref(), Some("ja"));
    }

    #[test]
    fn following_the_system_omits_the_key_from_the_file() {
        let json = serde_json::to_string(&AppConfig::default()).expect("serialize");
        assert!(!json.contains("locale"), "{json}");
    }

    #[test]
    fn an_unknown_tag_is_stored_verbatim() {
        // Core is a pass-through: the interface layer decides what an unknown tag falls back to.
        let config: AppConfig = serde_json::from_str(r#"{"locale":"de-DE"}"#).expect("config");
        assert_eq!(config.locale.as_deref(), Some("de-DE"));
    }

    /// Premise: a `config.json` written by an older build has no `output_dir` key.
    /// Expectation: it still parses, and the field reads as empty - which the pipeline rejects
    /// instead of guessing a folder.
    /// A failure here means an old config either fails to load (every setting lost) or silently
    /// picks a folder nobody chose.
    #[test]
    fn a_config_without_output_dir_still_parses_as_empty() {
        let config: AppConfig = serde_json::from_str(r#"{"src_folder":"D:/wim"}"#).expect("config");
        assert!(config.output_dir.is_empty());
        assert_eq!(AppConfig::default().output_dir, "");
    }

    /// Premise: the interface writes the chosen folder into the config file.
    /// Expectation: the path survives a save/load cycle byte for byte.
    /// A failure here means the build writes its output somewhere other than the folder the user
    /// picked, which is the bug this field exists to prevent.
    #[test]
    fn the_output_dir_round_trips_through_the_file() {
        let config = AppConfig {
            output_dir: r"A:\tmp\banape-out".to_string(),
            ..Default::default()
        };
        let json = serde_json::to_string(&config).expect("serialize");
        assert!(
            json.contains(r#""output_dir":"A:\\tmp\\banape-out""#),
            "{json}"
        );
        let back: AppConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.output_dir, r"A:\tmp\banape-out");
    }
}
