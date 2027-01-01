use crate::engine::tool_runner::{RunOptions, ToolRunner};
use std::time::Duration;

/// How often the engine tries to clear a hive its own journal claims before it gives up and
/// asks the user. The hive file is released by whatever still holds it - usually BanaPE itself,
/// in which case no number of retries helps, and a build must not sit there for 40 s.
const UNLOAD_ATTEMPTS: u32 = 3;

/// Pause between those attempts.
const UNLOAD_RETRY_DELAY: Duration = Duration::from_secs(2);

/// Registry Manager - Handles registry operations via reg.exe
pub struct Registry {
    runner: ToolRunner,
    loaded_hives: Vec<String>,
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    pub fn new() -> Self {
        Self {
            runner: ToolRunner::new(),
            loaded_hives: Vec::new(),
        }
    }

    /// Load a registry hive. A failed `reg load` on a key that already exists (a hive left
    /// mounted by an interrupted run) reports only "Access is denied", which looks like a
    /// permissions problem; the error names the existing key and how to clear it instead.
    ///
    /// Never clears anything: without a journal record the engine cannot prove the key is its
    /// own. [`load_one`](Self::load_one) is the variant that may clear a recorded leftover.
    pub fn load(&mut self, hive_key: &str, hive_file: &str) -> Result<(), String> {
        match self.try_load(hive_key, hive_file) {
            Ok(()) => Ok(()),
            Err(error) => {
                if self.key_exists(&format!("HKLM\\{}", hive_key)) {
                    Err(describe_leftover_not_ours(hive_key, &error))
                } else {
                    Err(describe_load_failure(hive_key, hive_file, &error))
                }
            }
        }
    }

    /// One `reg load`, with no interpretation: the caller decides what a refusal means.
    fn try_load(&mut self, hive_key: &str, hive_file: &str) -> Result<(), String> {
        let full_key = format!("HKLM\\{}", hive_key);
        self.runner.run(
            "reg",
            &["load".to_string(), full_key, hive_file.to_string()],
            RunOptions {
                admin: true,
                ignore_error: false,
            },
        )?;
        self.loaded_hives.push(hive_key.to_string());
        Ok(())
    }

    /// Load one hive, clearing the key first **only** when this engine's journal says the key is
    /// its own leftover.
    ///
    /// Two paths, deliberately different:
    /// - recorded here: clearing it is housekeeping, so the engine runs `reg unload` itself and
    ///   loads again. The user must not be sent to a command prompt to clean up after us.
    /// - not recorded: the key may belong to another program or to a person, so it is only
    ///   reported, with the exact command to run by hand. Same rule as leftover cleanup: prove
    ///   it is ours before touching it.
    fn load_one(
        &mut self,
        hive_key: &str,
        hive_file: &str,
        own_hives: &[String],
        log: &dyn Fn(&str, &str),
    ) -> Result<(), String> {
        match self.try_load(hive_key, hive_file) {
            Ok(()) => Ok(()),
            Err(error) => {
                if !self.key_exists(&format!("HKLM\\{}", hive_key)) {
                    return Err(describe_load_failure(hive_key, hive_file, &error));
                }
                match recovery_for(own_hives.iter().any(|own| own == hive_key)) {
                    LoadRecovery::ReportOnly => Err(describe_leftover_not_ours(hive_key, &error)),
                    LoadRecovery::ClearFirst => {
                        log(
                            "warn",
                            &format!(
                                "HKLM\\{hive_key} 被上次构建的残留占着，BanaPE 正在自己卸载..."
                            ),
                        );
                        self.force_unload(hive_key).map_err(|unload_error| {
                            describe_leftover_ours_still_denied(hive_key, &error, &unload_error)
                        })?;
                        log("info", &format!("已卸载 HKLM\\{hive_key}，重新加载"));
                        self.try_load(hive_key, hive_file)
                            .map_err(|second| describe_reload_failed(hive_key, &second))
                    }
                }
            }
        }
    }

    /// Clear a hive key this engine recorded, with a bounded number of attempts.
    fn force_unload(&mut self, hive_key: &str) -> Result<(), String> {
        let args = vec!["unload".to_string(), format!("HKLM\\{}", hive_key)];
        let mut last_error = String::new();
        for attempt in 0..UNLOAD_ATTEMPTS {
            if attempt > 0 {
                std::thread::sleep(UNLOAD_RETRY_DELAY);
            }
            match self.runner.run(
                "reg",
                &args,
                RunOptions {
                    admin: true,
                    ignore_error: false,
                },
            ) {
                Ok(_) => {
                    self.loaded_hives.retain(|loaded| loaded != hive_key);
                    return Ok(());
                }
                Err(error) => last_error = error,
            }
        }
        Err(last_error)
    }

    /// Whether `full_key` currently exists under HKLM. Read-only, needs no elevation.
    pub fn key_exists(&self, full_key: &str) -> bool {
        self.runner
            .run(
                "reg",
                &["query".to_string(), full_key.to_string()],
                RunOptions {
                    admin: false,
                    ignore_error: true,
                },
            )
            .map(|result| result.code == Some(0))
            .unwrap_or(false)
    }

    /// Unload a registry hive
    pub fn unload(&mut self, hive_key: &str) -> Result<(), String> {
        let result = self.runner.run(
            "reg",
            &["unload".to_string(), format!("HKLM\\{}", hive_key)],
            RunOptions {
                admin: true,
                ignore_error: false,
            },
        );

        match result {
            Ok(_) => {
                self.loaded_hives.retain(|h| h != hive_key);
                Ok(())
            }
            Err(_) => {
                // Retry after a delay
                std::thread::sleep(std::time::Duration::from_secs(1));
                self.runner.run(
                    "reg",
                    &["unload".to_string(), format!("HKLM\\{}", hive_key)],
                    RunOptions {
                        admin: true,
                        ignore_error: false,
                    },
                )?;
                self.loaded_hives.retain(|h| h != hive_key);
                Ok(())
            }
        }
    }

    /// Unload all loaded hives. Returns the keys that are **still** loaded afterwards: a hive
    /// whose unload failed stays in the machine, and the caller has to keep it in the journal
    /// instead of assuming the unload was clean.
    pub fn unload_all(&mut self) -> Vec<String> {
        let hives: Vec<String> = self.loaded_hives.clone();
        for hive in hives {
            let _ = self.unload(&hive);
        }
        self.loaded_hives.clone()
    }

    /// Load standard PE registry hives and, when `src_dir` is given, the source image's
    /// `Src_*` hives. Returns the keys that were actually loaded. A hive file that exists but
    /// fails to load is an error: continuing without it would leave every later `reg add`
    /// on that key failing with a message that no longer points at the cause.
    ///
    /// `own_hives` is the hive keys this engine's journal recorded as its own: those may be
    /// cleared and reloaded here. A key outside that list is reported and left alone.
    pub fn load_pe_hives(
        &mut self,
        mount_dir: &str,
        src_dir: Option<&str>,
        own_hives: &[String],
        log: &dyn Fn(&str, &str),
    ) -> Result<Vec<String>, String> {
        let hive_files = vec![
            (
                "Tmp_DEFAULT",
                format!("{}\\Windows\\System32\\config\\DEFAULT", mount_dir),
            ),
            (
                "Tmp_SOFTWARE",
                format!("{}\\Windows\\System32\\config\\SOFTWARE", mount_dir),
            ),
            (
                "Tmp_SYSTEM",
                format!("{}\\Windows\\System32\\config\\SYSTEM", mount_dir),
            ),
            (
                "Tmp_DRIVERS",
                format!("{}\\Windows\\System32\\config\\DRIVERS", mount_dir),
            ),
        ];

        for (key, path) in &hive_files {
            if std::path::Path::new(path).exists() {
                self.load_one(key, path, own_hives, log)?;
            }
        }

        if let Some(src) = src_dir {
            let src_hives = vec![
                (
                    "Src_DEFAULT",
                    format!("{}\\Windows\\System32\\config\\DEFAULT", src),
                ),
                (
                    "Src_SOFTWARE",
                    format!("{}\\Windows\\System32\\config\\SOFTWARE", src),
                ),
                (
                    "Src_SYSTEM",
                    format!("{}\\Windows\\System32\\config\\SYSTEM", src),
                ),
                (
                    "Src_DRIVERS",
                    format!("{}\\Windows\\System32\\config\\DRIVERS", src),
                ),
            ];

            for (key, path) in &src_hives {
                if std::path::Path::new(path).exists() {
                    self.load_one(key, path, own_hives, log)?;
                }
            }
        }

        Ok(self.loaded_hives.clone())
    }

    /// Unload all PE registry hives; see [`unload_all`](Self::unload_all) for the return value.
    pub fn unload_pe_hives(&mut self) -> Vec<String> {
        self.unload_all()
    }

    /// Add or modify a registry value
    pub fn add(
        &self,
        key: &str,
        name: Option<&str>,
        reg_type: Option<&str>,
        value: Option<&str>,
    ) -> Result<(), String> {
        let mut args = vec!["add".to_string(), key.to_string(), "/f".to_string()];
        if let Some(n) = name {
            args.push("/v".to_string());
            args.push(n.to_string());
        }
        if let Some(t) = reg_type {
            args.push("/t".to_string());
            args.push(t.to_string());
        }
        if let Some(v) = value {
            args.push("/d".to_string());
            args.push(v.to_string());
        }

        self.runner.run(
            "reg",
            &args,
            RunOptions {
                admin: true,
                ignore_error: false,
            },
        )?;
        Ok(())
    }

    /// Delete a registry key or value
    pub fn delete(&self, key: &str, name: Option<&str>) -> Result<(), String> {
        let args = match name {
            Some(n) => vec![
                "delete".to_string(),
                key.to_string(),
                "/v".to_string(),
                n.to_string(),
                "/f".to_string(),
            ],
            None => vec!["delete".to_string(), key.to_string(), "/f".to_string()],
        };
        self.runner.run(
            "reg",
            &args,
            RunOptions {
                admin: true,
                ignore_error: true,
            },
        )?;
        Ok(())
    }

    /// Query a registry key
    pub fn query(&self, key: &str, name: Option<&str>) -> Result<String, String> {
        let args = match name {
            Some(n) => vec![
                "query".to_string(),
                key.to_string(),
                "/v".to_string(),
                n.to_string(),
            ],
            None => vec!["query".to_string(), key.to_string()],
        };
        let result = self.runner.run(
            "reg",
            &args,
            RunOptions {
                admin: true,
                ignore_error: true,
            },
        )?;
        Ok(result.stdout)
    }

    /// Copy a registry key from source to target
    pub fn copy(&self, src_key: &str, dest_key: &str) -> Result<(), String> {
        self.runner.run(
            "reg",
            &[
                "copy".to_string(),
                src_key.to_string(),
                dest_key.to_string(),
                "/f".to_string(),
                "/s".to_string(),
            ],
            RunOptions {
                admin: true,
                ignore_error: true,
            },
        )?;
        Ok(())
    }

    /// Copy registry key from source (Src_) to target (Tmp_)
    /// Equivalent to RegCopy macro in WimBuilder2
    pub fn reg_copy(&self, key_path: &str) -> Result<(), String> {
        let clean_path = key_path.strip_prefix("HKLM\\").unwrap_or(key_path);
        let src_key = format!("HKLM\\Src_{}", clean_path);
        let tmp_key = format!("HKLM\\Tmp_{}", clean_path);
        self.copy(&src_key, &tmp_key)
    }

    /// Add registry value to Tmp_ hive (convenience method)
    pub fn reg_add(
        &self,
        key_path: &str,
        name: Option<&str>,
        reg_type: Option<&str>,
        value: Option<&str>,
    ) -> Result<(), String> {
        let mut clean_path = key_path
            .strip_prefix("HKLM\\")
            .unwrap_or(key_path)
            .to_string();
        if !clean_path.starts_with("Tmp_") && !clean_path.starts_with("Src_") {
            clean_path = format!("Tmp_{}", clean_path);
        }
        let full_key = format!("HKLM\\{}", clean_path);
        self.add(&full_key, name, reg_type, value)
    }

    /// Import a .reg file
    pub fn import(&self, reg_file: &str) -> Result<(), String> {
        self.runner.run(
            "reg",
            &["import".to_string(), reg_file.to_string()],
            RunOptions {
                admin: true,
                ignore_error: false,
            },
        )?;
        Ok(())
    }
}

/// Who clears a hive key that is already mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoadRecovery {
    /// The key is not in this engine's journal: report, do not touch it.
    ReportOnly,
    /// The journal recorded the key as this engine's own: clear it here, then load again.
    ClearFirst,
}

/// The whole decision, pure so it can be tested without an occupied key and an admin token.
fn recovery_for(recorded_by_this_engine: bool) -> LoadRecovery {
    if recorded_by_this_engine {
        LoadRecovery::ClearFirst
    } else {
        LoadRecovery::ReportOnly
    }
}

/// `reg load` failed and the key does not exist: nothing to recover from, report the raw reason.
fn describe_load_failure(hive_key: &str, hive_file: &str, error: &str) -> String {
    format!("Failed to load hive {hive_key} from {hive_file}: {error}")
}

/// The key exists but no journal record claims it.
///
/// The engine does not clear it: `reg unload` on a key that belongs to another program or to a
/// person destroys work nobody asked to touch, and "it looks like ours" is not proof. The user
/// gets the exact command instead, plus what to do when the key is still held.
fn describe_leftover_not_ours(hive_key: &str, error: &str) -> String {
    format!(
        "HKLM\\{hive_key} 已被占用（reg load 报：{error}）。journal 里没有这条记录，BanaPE 不会替你卸载。\n\
         先关闭 BanaPE，再在管理员命令提示符里执行 `reg unload HKLM\\{hive_key}`，然后重新构建。\n\
         若仍被占用，等半分钟再试或重启。"
    )
}

/// The journal says the key is this engine's own, but the hive file is still held open (usually
/// by the app itself), so clearing it here did not work either.
fn describe_leftover_ours_still_denied(hive_key: &str, error: &str, unload_error: &str) -> String {
    format!(
        "HKLM\\{hive_key} 被占用（reg load 报：{error}）。journal 记着这是上次构建留下的，\
         已代跑 `reg unload HKLM\\{hive_key}` 仍未成功：{unload_error}\n\
         先关闭 BanaPE，再在管理员命令提示符里执行 `reg unload HKLM\\{hive_key}`，然后重新构建。\n\
         若仍被占用，等半分钟再试或重启。"
    )
}

/// The stale key was cleared, but loading again still failed. Same manual step: the file is
/// still held, so nothing this process does will help.
fn describe_reload_failed(hive_key: &str, error: &str) -> String {
    format!(
        "已卸载残留的 HKLM\\{hive_key}，但重新加载仍然失败：{error}\n\
         先关闭 BanaPE，再在管理员命令提示符里执行 `reg unload HKLM\\{hive_key}`，然后重新构建。\n\
         若仍被占用，等半分钟再试或重启。"
    )
}

#[cfg(test)]
mod tests {
    use super::{
        describe_leftover_not_ours, describe_leftover_ours_still_denied, describe_load_failure,
        describe_reload_failed, recovery_for, LoadRecovery, Registry,
    };

    /// `reg query` must be read without elevation: the existence probe runs exactly when
    /// `reg load` failed, and the error message must not claim a key exists because the probe
    /// itself was refused.
    #[test]
    fn a_missing_key_is_reported_as_absent_without_elevation() {
        let registry = Registry::new();
        assert!(!registry.key_exists(r"HKLM\Software\BanaPE_NoSuchKey_7c1f1e2a"));
    }

    /// Premise: `reg load` fails and the key is already mounted, but the journal has no record of
    /// it - another program's hive, or one a person loaded by hand.
    /// Expectation: the branch says report only, and the text is the manual instruction with the
    /// exact command, never a claim that the engine cleaned it up.
    /// A failure here means the engine unmounts somebody else's hive, or tells the user a step it
    /// cannot perform.
    #[test]
    fn a_leftover_nobody_recorded_is_reported_and_not_cleared() {
        assert_eq!(recovery_for(false), LoadRecovery::ReportOnly);

        let message = describe_leftover_not_ours(
            "Tmp_DEFAULT",
            "Command failed: reg load HKLM\\Tmp_DEFAULT ... ERROR: Access is denied.",
        );
        assert!(message.contains("journal 里没有这条记录"), "{message}");
        assert!(message.contains("不会替你卸载"), "{message}");
        assert!(
            message.contains("先关闭 BanaPE，再在管理员命令提示符里执行 `reg unload HKLM\\Tmp_DEFAULT`，然后重新构建。"),
            "{message}"
        );
        assert!(
            message.contains("若仍被占用，等半分钟再试或重启。"),
            "{message}"
        );
        assert!(!message.contains("已代跑"), "{message}");
        assert!(message.contains("Access is denied"), "{message}");
    }

    /// Premise: `reg load` fails and the journal records the key as this engine's own leftover.
    /// Expectation: the branch says clear it here first, and when that also fails the text says so
    /// and still hands over the manual command.
    /// A failure here means our own residue either sends the user to a command prompt unasked, or
    /// disappears silently and blocks the next build the same way.
    #[test]
    fn a_leftover_the_journal_recorded_is_cleared_by_the_engine_first() {
        assert_eq!(recovery_for(true), LoadRecovery::ClearFirst);

        let message = describe_leftover_ours_still_denied(
            "Tmp_SYSTEM",
            "ERROR: Access is denied.",
            "ERROR: The parameter is incorrect.",
        );
        assert!(
            message.contains("journal 记着这是上次构建留下的"),
            "{message}"
        );
        assert!(
            message.contains("已代跑 `reg unload HKLM\\Tmp_SYSTEM`"),
            "{message}"
        );
        assert!(
            message.contains("仍未成功：ERROR: The parameter is incorrect."),
            "{message}"
        );
        assert!(
            message.contains(
                "先关闭 BanaPE，再在管理员命令提示符里执行 `reg unload HKLM\\Tmp_SYSTEM`"
            ),
            "{message}"
        );
        assert!(
            message.contains("若仍被占用，等半分钟再试或重启。"),
            "{message}"
        );
    }

    /// Premise: the stale key was cleared but the reload still failed.
    /// Expectation: the text says the unload worked and gives the same manual step, because the
    /// file is still held by something this process cannot reach.
    /// A failure here means a build reports "already exists" for a key that no longer exists,
    /// which sends the user after the wrong problem.
    #[test]
    fn a_failed_reload_after_clearing_says_so() {
        let message = describe_reload_failed("Tmp_SOFTWARE", "ERROR: Access is denied.");
        assert!(
            message.contains("已卸载残留的 HKLM\\Tmp_SOFTWARE"),
            "{message}"
        );
        assert!(message.contains("重新加载仍然失败"), "{message}");
        assert!(
            message.contains("若仍被占用，等半分钟再试或重启。"),
            "{message}"
        );
    }

    /// Premise: `reg load` fails and the key does not exist at all.
    /// Expectation: the raw reason, no stale-mount story, no instructions for a key that is free.
    /// A failure here means every load failure reads as "a hive is stuck" and the real cause (a
    /// bad file, a missing path) is hidden.
    #[test]
    fn a_load_failure_on_a_free_key_is_reported_plainly() {
        let plain = describe_load_failure("Tmp_DEFAULT", "DEFAULT", "boom");
        assert!(!plain.contains("journal"), "{plain}");
        assert!(!plain.contains("reg unload"), "{plain}");
        assert!(plain.contains("Tmp_DEFAULT"), "{plain}");
        assert!(plain.contains("DEFAULT"), "{plain}");
        assert!(plain.contains("boom"), "{plain}");
    }
}
