use crate::engine::file_extractor::{ExtractOutcome, FileExtractor};
use crate::engine::registry::Registry;
use crate::engine::tool_runner::{RunOptions, ToolRunner};
use serde_json::Map;
use std::path::PathBuf;

/// PatchContext - Context passed to each patch during apply()
pub struct PatchContext<'a> {
    pub src_wim: String,
    pub src_index: u32,
    pub mount_dir: String,
    pub x_drive: String,
    pub app_root: String,
    pub factory_dir: String,
    pub tmp_dir: String,
    pub pe_build: u32,
    pub pe_arch: String,
    pub pe_lang: String,
    pub options: Map<String, serde_json::Value>,
    pub components: Map<String, serde_json::Value>,
    pub registry: &'a Registry,
    pub extractor: &'a FileExtractor,
    pub runner: &'a ToolRunner,
    /// Build-log sink `(level, message)`; the same closure the pipeline logs through.
    pub log: &'a dyn Fn(&str, &str),
}

impl<'a> PatchContext<'a> {
    /// Get an option value
    pub fn get_option(&self, key: &str) -> Option<&serde_json::Value> {
        self.options.get(key)
    }

    /// Get option as string
    pub fn get_option_str(&self, key: &str) -> Option<String> {
        self.options
            .get(key)
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    }

    /// Get option as bool.
    ///
    /// A `component.*` key falls back to the `components` map the interface fills in: the UI
    /// sends `{"<id>": true}` there and the patches ask for `component.<ID>`, so reading only
    /// `options` made every component patch return early and change nothing (verified with a
    /// real 24H2 build: the file list and the `msiserver` key were untouched).
    pub fn get_option_bool(&self, key: &str) -> bool {
        if let Some(value) = self.options.get(key).and_then(|v| v.as_bool()) {
            return value;
        }
        let Some(id) = key.strip_prefix("component.") else {
            return false;
        };
        self.component_value(id).unwrap_or(false)
    }

    /// `components` value for `id`, matched exactly first and then case-insensitively, because
    /// the patches spell the keys in their own casing (`MSI`, `DWM`, `runtimeKits`).
    fn component_value(&self, id: &str) -> Option<bool> {
        component_flag(&self.components, id)
    }

    /// Get option as u64
    pub fn get_option_u64(&self, key: &str) -> Option<u64> {
        self.options.get(key).and_then(|v| v.as_u64())
    }

    /// Write a warning line to the build log.
    pub fn warn(&self, message: &str) {
        (self.log)("warn", message);
    }

    /// Extract the files a patch needs from the source image into the mounted image.
    ///
    /// Each pattern is an image path (`\Windows\System32\msi.dll`, a directory such as
    /// `\Windows\System32\ime`, or a wildcard). wimlib writes every match straight into its
    /// `--dest-dir` under the item's own name, dropping the directory path (measured
    /// 2027-01-01: `\Windows\System32\msi.dll` landed at `<dest>\msi.dll`), so the parent
    /// directory of each pattern is re-created under `mount_dir` and used as the destination.
    ///
    /// A path the source image does not carry is logged as a warning, not raised as an error:
    /// retail 24H2 dropped `mspaint.exe` and `dsmsvc.dll`, VC runtime DLLs never ship in
    /// `install.wim`, and en-US media has no `zh-CN` MUI files. Returns `true` when at least
    /// one pattern matched. On `false` nothing was written and the patch must skip whatever
    /// else it would do (registry values included) and return `Ok(())`; a warning line saying
    /// the patch is skipped has already been logged.
    pub fn add_files_from_source(&self, patterns: &[&str]) -> Result<bool, String> {
        let mut missing: Vec<String> = Vec::new();
        for (dest_dir, group) in group_by_destination(&self.mount_dir, patterns) {
            let created = !dest_dir.exists();
            std::fs::create_dir_all(&dest_dir)
                .map_err(|e| format!("Failed to create {}: {}", dest_dir.display(), e))?;
            let outcome = self.extractor.extract_from_wim(
                &self.src_wim,
                self.src_index,
                &group,
                &dest_dir.to_string_lossy(),
            )?;
            if created && group.iter().all(|p| outcome.nothing_found(&[p])) {
                // Nothing in this folder came from the image; do not leave an empty folder behind.
                let _ = std::fs::remove_dir(&dest_dir);
            }
            missing.extend(outcome.missing);
        }
        let outcome = ExtractOutcome { missing };
        for pattern in &outcome.missing {
            self.warn(&format!("源映像没有 {pattern}"));
        }
        if outcome.nothing_found(patterns) {
            self.warn("源映像里没有该补丁需要的任何文件，跳过此补丁");
            return Ok(false);
        }
        Ok(true)
    }

    /// Registry: copy from Src_ to Tmp_
    pub fn reg_copy(&self, key_path: &str) -> Result<(), String> {
        self.registry.reg_copy(key_path)
    }

    /// Registry: add value to Tmp_ hive
    pub fn reg_add(
        &self,
        key_path: &str,
        name: Option<&str>,
        reg_type: Option<&str>,
        value: Option<&str>,
    ) -> Result<(), String> {
        self.registry.reg_add(key_path, name, reg_type, value)
    }

    /// Run an external command with admin privileges
    pub fn run(&self, cmd: &str, args: &[&str]) -> Result<(), String> {
        let args_str: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        self.runner.run(
            cmd,
            &args_str,
            RunOptions {
                admin: true,
                ignore_error: false,
            },
        )?;
        Ok(())
    }

    /// Run an external command (no admin)
    pub fn run_no_admin(&self, cmd: &str, args: &[&str]) -> Result<(), String> {
        let args_str: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        self.runner.run(cmd, &args_str, RunOptions::default())?;
        Ok(())
    }

    /// Copy a file to the mount directory
    pub fn add_file(&self, src: &str, dest: &str) -> Result<(), String> {
        let dest_path = std::path::Path::new(&self.mount_dir).join(dest.trim_start_matches('\\'));
        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(src, &dest_path).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Copy vendor directory to mount
    pub fn copy_vendor(
        &self,
        vendor_name: &str,
        dest_relative: Option<&str>,
    ) -> Result<(), String> {
        let vendor_dir = std::path::Path::new(&self.app_root)
            .join("vendor")
            .join(vendor_name);
        let dest = match dest_relative {
            Some(d) => std::path::Path::new(&self.mount_dir).join(d),
            None => std::path::Path::new(&self.mount_dir)
                .join("Program Files")
                .join(vendor_name),
        };
        if vendor_dir.exists() {
            copy_dir_recursive(&vendor_dir, &dest)?;
        }
        Ok(())
    }

    /// Write file to mount directory
    pub fn write_file(&self, relative_path: &str, content: &str) -> Result<(), String> {
        let path = std::path::Path::new(&self.mount_dir).join(relative_path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, content).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Create directory in mount
    pub fn create_dir(&self, relative_path: &str) -> Result<(), String> {
        let path = std::path::Path::new(&self.mount_dir).join(relative_path);
        std::fs::create_dir_all(&path).map_err(|e| e.to_string())
    }
}

fn copy_dir_recursive(src: &std::path::Path, dest: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    if let Ok(entries) = std::fs::read_dir(src) {
        for entry in entries.flatten() {
            let src_path = entry.path();
            let dest_path = dest.join(entry.file_name());
            if src_path.is_dir() {
                copy_dir_recursive(&src_path, &dest_path)?;
            } else {
                std::fs::copy(&src_path, &dest_path).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// `components[id]` as a bool, exact match first and then case-insensitive.
fn component_flag(components: &Map<String, serde_json::Value>, id: &str) -> Option<bool> {
    if let Some(value) = components.get(id).and_then(|v| v.as_bool()) {
        return Some(value);
    }
    let wanted = id.to_ascii_lowercase();
    components
        .iter()
        .find(|(name, _)| name.to_ascii_lowercase() == wanted)
        .and_then(|(_, value)| value.as_bool())
}

/// Groups the patch's patterns by the directory under `mount_dir` they must be extracted to.
///
/// wimlib `extract` writes each match straight into `--dest-dir` under its own name, so the
/// destination directory has to be the pattern's parent path mirrored under the mount:
/// `\Windows\System32\msi.dll` goes to `<mount>\Windows\System32`, `\Windows\System32\ime`
/// to the same place (the directory `ime` is created there). Patterns sharing a parent share
/// one `wimlib-imagex` run.
fn group_by_destination<'a>(mount_dir: &str, patterns: &[&'a str]) -> Vec<(PathBuf, Vec<&'a str>)> {
    let mut groups: Vec<(PathBuf, Vec<&'a str>)> = Vec::new();
    for &pattern in patterns {
        let normalized = pattern.replace('/', "\\");
        let trimmed = normalized.trim_start_matches('\\');
        let parent = match trimmed.rfind('\\') {
            Some(idx) => PathBuf::from(mount_dir).join(&trimmed[..idx]),
            None => PathBuf::from(mount_dir),
        };
        match groups.iter_mut().find(|(dir, _)| dir == &parent) {
            Some((_, group)) => group.push(pattern),
            None => groups.push((parent, vec![pattern])),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::{component_flag, group_by_destination};
    use serde_json::json;
    use std::path::PathBuf;

    /// The interface sends `{"msi": true}`; the patch asks for `component.MSI`. A case-only
    /// difference must not turn a selected component into a skipped patch.
    #[test]
    fn a_component_flag_is_found_through_its_patch_casing() {
        let components: serde_json::Map<String, serde_json::Value> = [
            ("msi".to_string(), json!(true)),
            ("dwm".to_string(), json!(false)),
        ]
        .into_iter()
        .collect();

        assert_eq!(component_flag(&components, "MSI"), Some(true));
        assert_eq!(component_flag(&components, "msi"), Some(true));
        assert_eq!(component_flag(&components, "Dwm"), Some(false));
        assert_eq!(component_flag(&components, "notepad"), None);
    }

    /// wimlib drops a match into `--dest-dir` by its own name, so the parent folder of every
    /// pattern has to be the destination; shared parents share one run.
    #[test]
    fn patterns_are_extracted_into_the_folder_they_came_from() {
        let mount = r"M:\_Factory_\target\mounted";
        let patterns = [
            r"\Windows\System32\mmc.exe",
            r"\Windows\System32\mmcbase.dll",
            r"\Windows\System32\zh-CN\mmc.exe.mui",
            r"\Windows\System32\config\SOFTWARE",
        ];
        let groups = group_by_destination(mount, &patterns);
        assert_eq!(
            groups,
            vec![
                (
                    PathBuf::from(mount).join(r"Windows\System32"),
                    vec![patterns[0], patterns[1]]
                ),
                (
                    PathBuf::from(mount).join(r"Windows\System32\zh-CN"),
                    vec![patterns[2]]
                ),
                (
                    PathBuf::from(mount).join(r"Windows\System32\config"),
                    vec![patterns[3]]
                ),
            ]
        );
    }

    /// A directory name or a wildcard is the last component too: its parent receives it.
    #[test]
    fn a_directory_or_wildcard_pattern_lands_in_its_parent_folder() {
        let mount = r"M:\mounted";
        let patterns = [
            "\\Windows\\System32\\ime",
            "\\Windows\\System32\\api-ms-win-*.dll",
        ];
        let groups = group_by_destination(mount, &patterns);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].0, PathBuf::from(mount).join(r"Windows\System32"));
        assert_eq!(groups[0].1, patterns.to_vec());
    }
}
