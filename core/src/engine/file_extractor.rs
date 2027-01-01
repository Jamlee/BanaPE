use crate::engine::tool_runner::{long_tool_timeout, RunOptions, ToolRunner};

/// What one `wimlib-imagex extract` run could not find in the source image.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ExtractOutcome {
    /// Patterns that matched nothing in the source image. wimlib prints
    /// `[WARNING] No matches for path pattern "<pattern>"` for each of them and, under
    /// `--nullglob`, still exits 0.
    pub missing: Vec<String>,
}

impl ExtractOutcome {
    /// True when no pattern matched at all: the source image carries none of the files.
    /// Patterns are compared the way wimlib echoes them (backslash separators, any case).
    pub fn nothing_found(&self, patterns: &[&str]) -> bool {
        !patterns.is_empty()
            && patterns.iter().all(|pattern| {
                let normalized = pattern.replace('/', "\\");
                self.missing
                    .iter()
                    .any(|m| m.eq_ignore_ascii_case(&normalized))
            })
    }
}

/// File Extractor - Extract files from source WIM using wimlib-imagex
pub struct FileExtractor {
    runner: ToolRunner,
}

impl Default for FileExtractor {
    fn default() -> Self {
        Self::new()
    }
}

impl FileExtractor {
    pub fn new() -> Self {
        Self {
            runner: ToolRunner::new(),
        }
    }

    /// Extract files from source WIM to destination.
    ///
    /// `--nullglob` keeps a pattern the image lacks from aborting the command (without it
    /// wimlib exits 49, "The path does not exist in the WIM image"). Media differ between
    /// releases: retail 24H2 `install.wim` has no `mspaint.exe`, `dsmsvc.dll` or VC runtime
    /// DLLs, and en-US media has no `zh-CN` MUI files. One absent optional file must not fail
    /// the whole build; the caller learns which patterns matched nothing from the returned
    /// [`ExtractOutcome`].
    pub fn extract_from_wim(
        &self,
        src_wim: &str,
        src_index: u32,
        patterns: &[&str],
        dest_dir: &str,
    ) -> Result<ExtractOutcome, String> {
        let dest_path = std::path::Path::new(dest_dir);
        if !dest_path.exists() {
            std::fs::create_dir_all(dest_path)
                .map_err(|e| format!("Failed to create dest dir: {}", e))?;
        }

        let mut args = vec![
            "extract".to_string(),
            src_wim.to_string(),
            format!("{}", src_index),
        ];
        for pattern in patterns {
            args.push(pattern.replace('/', "\\"));
        }
        args.push(format!("--dest-dir={}", dest_dir));
        args.push("--no-acls".to_string());
        args.push("--nullglob".to_string());

        let result = self.runner.run_with_timeout(
            "wimlib-imagex",
            &args,
            RunOptions {
                // Extracting files from a WIM is a plain directory write; only the mount path
                // needs an elevated driver.
                admin: false,
                ignore_error: false,
            },
            // Reading files out of a multi-gigabyte WIM: the long deadline.
            long_tool_timeout(),
        )?;
        Ok(ExtractOutcome {
            missing: unmatched_patterns(&result.stderr),
        })
    }

    /// Extract registry files from source WIM into `<dest>/Windows/System32/config`.
    ///
    /// That is the layout [`crate::engine::registry::Registry::load_pe_hives`] reads the
    /// `Src_*` hives from. wimlib writes a match into `--dest-dir` under its own name only, so
    /// extracting straight into `<dest>` left the hives at `<dest>\SOFTWARE` and every `Src_*`
    /// key was silently skipped (step 4 then read `CurrentBuild` from a key that did not exist).
    pub fn extract_registry_files(
        &self,
        src_wim: &str,
        src_index: u32,
        dest_dir: &str,
    ) -> Result<ExtractOutcome, String> {
        let reg_files = vec![
            "\\Windows\\System32\\config\\SOFTWARE",
            "\\Windows\\System32\\config\\SYSTEM",
            "\\Windows\\System32\\config\\DEFAULT",
            "\\Windows\\System32\\config\\DRIVERS",
        ];
        let config_dir = registry_config_dir(dest_dir);
        self.extract_from_wim(
            src_wim,
            src_index,
            &reg_files,
            &config_dir.to_string_lossy(),
        )
    }
}

/// Destination folder for the source image's registry hives under a scratch directory.
fn registry_config_dir(dest_dir: &str) -> std::path::PathBuf {
    std::path::Path::new(dest_dir)
        .join("Windows")
        .join("System32")
        .join("config")
}

/// Patterns wimlib reported as `[WARNING] No matches for path pattern "<pattern>"`.
fn unmatched_patterns(stderr: &str) -> Vec<String> {
    const MARKER: &str = "No matches for path pattern \"";
    stderr
        .lines()
        .filter_map(|line| {
            let start = line.find(MARKER)? + MARKER.len();
            let rest = &line[start..];
            let end = rest.find('"')?;
            Some(rest[..end].to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{registry_config_dir, unmatched_patterns, ExtractOutcome};

    /// The source hives must land where `Registry::load_pe_hives` looks for them, otherwise
    /// every `Src_*` key is skipped without an error.
    #[test]
    fn source_hives_are_extracted_into_the_config_folder_the_loader_reads() {
        let dir = registry_config_dir(r"A:\tmp\factory\target\install");
        assert!(
            dir.ends_with("Windows/System32/config"),
            "{}",
            dir.display()
        );
    }

    /// Real `wimlib-imagex extract --nullglob` stderr for two patterns the retail 24H2
    /// `install.wim` does not carry (measured 2027-01-01 against A:\tmp\iso-24h2).
    const NO_MATCH_STDERR: &str = "\n[WARNING] No matches for path pattern \"\\Windows\\System32\\mspaint.exe\"\n\n[WARNING] No matches for path pattern \"\\Windows\\System32\\zh-CN\\mspaint.exe.mui\"\n";

    #[test]
    fn the_missing_patterns_are_read_from_the_warnings() {
        let missing = unmatched_patterns(NO_MATCH_STDERR);
        assert_eq!(
            missing,
            vec![
                r"\Windows\System32\mspaint.exe".to_string(),
                r"\Windows\System32\zh-CN\mspaint.exe.mui".to_string(),
            ]
        );
    }

    #[test]
    fn a_clean_run_reports_nothing_missing() {
        assert!(unmatched_patterns("Done extracting files.\n").is_empty());
    }

    #[test]
    fn a_patch_with_not_a_single_match_is_recognised() {
        let none = ExtractOutcome {
            missing: vec![
                r"\Windows\System32\a.exe".into(),
                r"\Windows\System32\b.dll".into(),
            ],
        };
        let partial = ExtractOutcome {
            missing: vec![r"\Windows\System32\b.dll".into()],
        };
        let patterns = [r"\Windows\System32\a.exe", r"\Windows\System32\b.dll"];
        assert!(none.nothing_found(&patterns));
        assert!(!partial.nothing_found(&patterns));
        assert!(!partial.nothing_found(&[patterns[0]]));
        assert!(partial.nothing_found(&[patterns[1]]));
        // A forward-slash pattern is compared the way wimlib echoes it back.
        assert!(!partial.nothing_found(&["/Windows/System32/a.exe"]));
    }
}
