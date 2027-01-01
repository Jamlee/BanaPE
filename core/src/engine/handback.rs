use crate::engine::journal::{Journal, Kind};
use crate::engine::registry::Registry;
use crate::engine::tool_runner::{decode_exit, tool_timeout, RunsCommands};
use crate::engine::wim_manager::WimManager;

/// The three actions a failed or cancelled build must perform to hand the machine back, in this
/// order: unload the PE hives, drop the SUBST drive, discard the mounted image.
///
/// Kept behind a trait so the order and the "never stop halfway" rule can be tested without
/// administrator rights. Reaching the real branch of `builder::pipeline` needs
/// `dism /Mount-Wim`, which `ToolRunner` refuses to spawn unelevated, so a test can never drive
/// the pipeline into it.
pub(crate) trait RollbackHost {
    /// Unload every hive this run loaded.
    ///
    /// `Registry::unload_pe_hives` reports which hives stayed loaded, so this end cannot fail and
    /// stays a plain call: the trait mirrors what the engine is actually able to observe.
    fn unload_hives(&mut self);

    /// Delete the SUBST drive created in step 3.
    fn drop_subst(&mut self, drive: &str) -> Result<(), String>;

    /// Discard the mounted image. The mount point has to stay usable for the next run.
    fn discard_mount(&mut self, mount_dir: &str) -> Result<(), String>;

    /// Whether this run left an image mounted.
    fn is_mounted(&self) -> bool;
}

/// Hand the machine back after a failed or cancelled build.
///
/// Every step runs even when an earlier one failed. A rollback that stops halfway leaves exactly
/// the state it exists to prevent - hives still loaded, a SUBST drive still mapped, or an image
/// still holding the mount point open - and the caller must see the original build error, so
/// rollback problems are logged here instead of returned.
pub(crate) fn hand_back<H: RollbackHost>(
    host: &mut H,
    x_drive: &str,
    mount_dir: &str,
    log: &dyn Fn(&str, &str),
) {
    host.unload_hives();

    // Equal means step 3 never replaced the mount path with a drive letter.
    if x_drive != mount_dir {
        if let Err(error) = host.drop_subst(x_drive) {
            log("warn", &format!("撤销 SUBST 失败，映射仍存在: {error}"));
        }
    }

    if !host.is_mounted() {
        return;
    }
    log("warn", "构建未完成，正在卸载 WIM 映像并放弃更改...");
    match host.discard_mount(mount_dir) {
        Ok(()) => log("info", "已卸载 WIM 映像（更改已放弃）"),
        Err(error) => log(
            "warn",
            &format!("卸载 WIM 映像失败，挂载点仍被占用: {error}"),
        ),
    }
}

/// The real machine behind [`RollbackHost`]: the registry hives, the SUBST drive and the image.
///
/// Every undo that comes back clean also removes its line from the journal, so the next start
/// does not try to undo work that is already done. Bookkeeping that cannot be written is
/// collected in `errors` - `hand_back` must still return, so the caller reports the original
/// build error and logs these afterwards.
pub(crate) struct MachineHandback<'a> {
    pub registry: &'a mut Registry,
    /// The commands this hand-back runs on its own; behind a trait so the SUBST removal - the one
    /// step whose failure must keep the journal line - can be tested with a failing tool.
    pub tools: &'a dyn RunsCommands,
    pub wim: &'a mut WimManager,
    pub journal: &'a mut Journal,
    pub session: &'a str,
    pub errors: Vec<String>,
}

/// Collect a journal bookkeeping error; hand_back must still return, so they are drained by the
/// caller after the rollback instead of being raised here.
fn note(errors: &mut Vec<String>, result: Result<(), String>) {
    if let Err(error) = result {
        errors.push(error);
    }
}

/// What became of one SUBST drive, and therefore what the journal line now says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SubstRemoval {
    /// `/D` exited 0: the mapping came off, its line was removed, nothing more was asked.
    Released,
    /// `/D` exited non-zero and `subst`'s listing has no such drive: there was nothing to remove,
    /// and the line goes. The two states share an exit code, so the listing is what tells them
    /// apart - nothing was lost either way.
    NeverMapped,
    /// The listing still shows the drive: it could not be removed, the line stays with this
    /// reason so the next start still knows the drive is BanaPE's to remove.
    StillMapped(String),
}

/// The first non-empty line of a tool's message, for a reason a person has to read.
fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_string()
}

/// Whether `subst`'s listing still maps `drive`.
///
/// The listing is one line per mapping, `X:\: => A:\path`: a drive letter, then a path. Those two
/// are the same characters on every language of Windows - only the wrapper sentences around them
/// are localized - so the drive is matched at the start of a line instead of matching a sentence.
fn listing_has_drive(listing: &str, drive: &str) -> bool {
    listing.lines().any(|line| {
        line.trim_start()
            .strip_prefix(drive)
            .is_some_and(|rest| rest.starts_with("\\:") || rest.starts_with(':'))
    })
}

/// Remove `drive` and decide the journal line from what the machine reports.
///
/// Exit 0 from `/D` is the whole answer: the drive came off. A non-zero code is ambiguous on its
/// own - "never mapped" and "mapped but held open" both exit non-zero - so only then is the
/// listing read, and its drive-and-path lines are language independent. Both callers (the failure
/// hand-back and the commit step) share this one rule, so the two cannot drift apart.
pub(crate) fn remove_subst(
    tools: &dyn RunsCommands,
    journal: &mut Journal,
    drive: &str,
    errors: &mut Vec<String>,
) -> SubstRemoval {
    let removal = tools.run_for_code(
        "subst",
        &[drive.to_string(), "/D".to_string()],
        false,
        tool_timeout(),
    );
    if let Ok((Some(0), _)) = removal {
        note(errors, journal.release(Kind::Subst, drive));
        return SubstRemoval::Released;
    }

    // Only exit 0 answers "is it still mapped?". A failed enumeration gives an output that proves
    // nothing, and reading it as "no such drive" would delete a line about a mapping nobody then
    // knows to clear - so anything but exit 0 counts as still mapped, the safe direction.
    let mapped = match tools.run_for_code("subst", &[], false, tool_timeout()) {
        Ok((Some(0), listing)) => listing_has_drive(&listing, drive),
        Ok(_) => true,
        // The listing could not be started at all.
        Err(_) => true,
    };
    let reason = match removal {
        Ok((code, output)) => format!(
            "subst {drive} /D (exit {}): {}",
            decode_exit(code),
            first_line(&output)
        ),
        Err(error) => error,
    };
    if !mapped {
        note(errors, journal.release(Kind::Subst, drive));
        return SubstRemoval::NeverMapped;
    }
    note(errors, journal.reject(Kind::Subst, drive, &reason));
    SubstRemoval::StillMapped(reason)
}

impl RollbackHost for MachineHandback<'_> {
    fn unload_hives(&mut self) {
        let remaining = self.registry.unload_pe_hives();
        note(
            &mut self.errors,
            self.journal.release_session(Kind::Hive, self.session),
        );
        // Only the hives that came off are released; the rest go back into the journal with the
        // same session so the next start still knows about them.
        for key in &remaining {
            let session = self.session.to_string();
            note(
                &mut self.errors,
                self.journal.record(Kind::Hive, key, &session),
            );
        }
    }

    fn drop_subst(&mut self, drive: &str) -> Result<(), String> {
        match remove_subst(self.tools, self.journal, drive, &mut self.errors) {
            SubstRemoval::Released | SubstRemoval::NeverMapped => Ok(()),
            SubstRemoval::StillMapped(reason) => Err(format!("映射仍存在: {reason}")),
        }
    }

    fn discard_mount(&mut self, mount_dir: &str) -> Result<(), String> {
        // The one place that may ask Windows for an administrator child: a failed build must not
        // leave its image mounted, and only the failure path spends that prompt.
        self.wim.discard_after_failure(mount_dir)?;
        note(
            &mut self.errors,
            self.journal.release(Kind::Mount, mount_dir),
        );
        Ok(())
    }

    fn is_mounted(&self) -> bool {
        self.wim.get_state().mounted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::time::Duration;

    /// Stands in for the machine and records what the hand-back touched, in order.
    #[derive(Default)]
    struct FaultHost {
        calls: Vec<&'static str>,
        subst_error: Option<&'static str>,
        unmount_error: Option<&'static str>,
        mounted: bool,
    }

    impl RollbackHost for FaultHost {
        fn unload_hives(&mut self) {
            self.calls.push("hives");
        }

        fn drop_subst(&mut self, _drive: &str) -> Result<(), String> {
            self.calls.push("subst");
            match self.subst_error {
                Some(error) => Err(error.to_string()),
                None => Ok(()),
            }
        }

        fn discard_mount(&mut self, _mount_dir: &str) -> Result<(), String> {
            self.calls.push("unmount");
            match self.unmount_error {
                Some(error) => Err(error.to_string()),
                None => Ok(()),
            }
        }

        fn is_mounted(&self) -> bool {
            self.mounted
        }
    }

    fn run_hand_back(
        host: FaultHost,
        x_drive: &str,
        mount_dir: &str,
    ) -> (Vec<&'static str>, Vec<String>) {
        let logs = RefCell::new(Vec::new());
        let mut host = host;
        let log =
            |level: &str, message: &str| logs.borrow_mut().push(format!("{level}: {message}"));
        hand_back(&mut host, x_drive, mount_dir, &log);
        (host.calls, logs.into_inner())
    }

    const MOUNT_DIR: &str = r"A:\tmp\_Factory_\target\mounted";

    /// Stands in for `subst`: `removal` answers `subst X: /D`, `listing` answers bare `subst` ("is
    /// the drive still mapped?"), and every call is recorded in order.
    #[derive(Default)]
    struct FakeSubst {
        removal: Option<(Option<i32>, &'static str)>,
        listing: Option<(Option<i32>, &'static str)>,
        calls: RefCell<Vec<String>>,
    }

    impl RunsCommands for FakeSubst {
        fn run_for_code(
            &self,
            tool: &str,
            args: &[String],
            _admin: bool,
            _timeout: Duration,
        ) -> Result<(Option<i32>, String), String> {
            self.calls
                .borrow_mut()
                .push(format!("{tool} {}", args.join(" ")));
            let answer = match args.is_empty() {
                true => self.listing,
                false => self.removal,
            };
            match answer {
                Some((code, output)) => Ok((code, output.to_string())),
                None => Err("the fake has no answer for this call".to_string()),
            }
        }

        fn run_script(&self, _script: &str) -> Result<(), String> {
            Err("removing a drive runs no script".to_string())
        }
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = crate::engine::scratch::root("handback").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("journal.jsonl")
    }

    /// Premise: `subst`'s listing, in the shape the tool prints: one line per mapping, `X:\: => `
    /// then the path, plus a decoy line for another drive and a wrapper sentence.
    /// Expectation: the drive is found by its own line only - no sentence is matched, so the
    /// answer is the same on a Chinese, English or German Windows.
    /// A failure here means the drive/proxy match is too loose (another drive answers as mapped) or
    /// too strict (a real mapping is missed and its journal line is deleted).
    #[test]
    fn the_listing_is_read_by_drive_and_path_not_by_a_sentence() {
        let listing = "X:\\: => A:\\tmp\\_Factory_\\target\r\nY:\\: => D:\\other\r\n";
        assert!(listing_has_drive(listing, "X:"));
        assert!(listing_has_drive(listing, "Y:"));
        assert!(
            !listing_has_drive(listing, "Z:"),
            "another drive is not this one"
        );
        assert!(!listing_has_drive("No substitutions defined", "X:"));
        assert!(!listing_has_drive("", "X:"));
    }

    /// Premise: a failed build mapped `X:`; `subst X: /D` is refused (the drive is held open) and
    /// the listing still shows the mapping.
    /// Expectation: the journal line stays on disk carrying the refusal as its reason, `/D` is
    /// asked for exactly once, and the listing is the only other call.
    /// A failure here means the evidence is destroyed: the drive stays mapped with nothing left
    /// that says it is BanaPE's to remove, and no later start can clear it.
    #[test]
    fn a_refused_subst_removal_keeps_the_journal_line_with_its_reason() {
        let tools = FakeSubst {
            removal: Some((Some(1), "系统找不到指定的驱动器。")),
            listing: Some((Some(0), "X:\\: => A:\\tmp\\_Factory_\\target\r\n")),
            ..Default::default()
        };
        let path = scratch("refused");
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Subst, "X:", "s1").unwrap();
        let mut errors = Vec::new();

        let outcome = remove_subst(&tools, &mut journal, "X:", &mut errors);

        match &outcome {
            SubstRemoval::StillMapped(reason) => {
                assert!(
                    reason.contains("exit 1"),
                    "the code belongs in the reason: {reason}"
                );
                assert!(
                    reason.contains("系统找不到指定的驱动器"),
                    "the tool's first line belongs in the reason: {reason}"
                );
            }
            other => panic!("a mapping that is still there must not be released: {other:?}"),
        }
        let calls = tools.calls.borrow().clone();
        assert_eq!(
            calls.iter().filter(|line| line.contains("/D")).count(),
            1,
            "one `/D` attempt, no retry: {calls:?}"
        );
        assert_eq!(calls, vec!["subst X: /D".to_string(), "subst ".to_string()]);
        // The line survives on disk - not only in memory: the next start has to see it.
        let reopened = Journal::open(path);
        let kept = reopened
            .entries()
            .iter()
            .find(|entry| entry.kind == Kind::Subst)
            .expect("the subst line must still be recorded");
        assert!(
            kept.rejected
                .as_deref()
                .is_some_and(|reason| reason.contains("exit 1")),
            "the kept line has to carry the reason: {kept:?}"
        );
        assert!(journal
            .entries()
            .iter()
            .any(|entry| entry.kind == Kind::Subst));
    }

    /// Premise: there never was a mapping - `subst X: /D` exits non-zero with "cannot find the
    /// drive" and the listing is empty, which is what a second build or a manual `subst /D`
    /// leaves behind.
    /// Expectation: the listing is asked once, the outcome is `NeverMapped`, and the line leaves
    /// the file.
    /// A failure here means a drive that is already clean is written back as rejected and retried
    /// forever, and every start reports an uncleared leftover that does not exist.
    #[test]
    fn a_drive_that_was_never_mapped_releases_its_line() {
        let tools = FakeSubst {
            removal: Some((Some(1), "系统找不到指定的驱动器。")),
            listing: Some((Some(0), "")),
            ..Default::default()
        };
        let path = scratch("gone");
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Subst, "X:", "s1").unwrap();
        let mut errors = Vec::new();

        assert_eq!(
            remove_subst(&tools, &mut journal, "X:", &mut errors),
            SubstRemoval::NeverMapped
        );
        assert_eq!(
            *tools.calls.borrow(),
            vec!["subst X: /D".to_string(), "subst ".to_string()],
            "the ambiguous code is settled by one listing"
        );
        assert!(errors.is_empty(), "bookkeeping must go through: {errors:?}");
        assert!(journal.entries().is_empty());
        assert!(Journal::open(path).entries().is_empty());
    }

    /// Premise: `subst X: /D` exits 0 - the normal case.
    /// Expectation: the line goes and no further call is spent asking the listing.
    /// A failure here means every successful removal costs a second tool call, and the code path
    /// that trusts "exit 0 means off" is not the one that runs.
    #[test]
    fn an_exit_zero_ends_the_story_without_asking_the_listing() {
        let tools = FakeSubst {
            removal: Some((Some(0), "")),
            ..Default::default()
        };
        let path = scratch("clean");
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Subst, "X:", "s1").unwrap();
        let mut errors = Vec::new();

        assert_eq!(
            remove_subst(&tools, &mut journal, "X:", &mut errors),
            SubstRemoval::Released
        );
        assert_eq!(
            *tools.calls.borrow(),
            vec!["subst X: /D".to_string()],
            "exit 0 is the whole answer; no listing is asked"
        );
        assert!(Journal::open(path).entries().is_empty());
    }

    /// Premise: `/D` is refused and the follow-up `subst` enumeration itself fails (exit 1, empty
    /// output), so the listing proves nothing either way.
    /// Expectation: the line stays with a `rejected` reason - a failed question is not an answer.
    /// A failure here means a failed enumeration reads as "no such drive": the line is deleted and
    /// a mapping stays on the machine with nothing left that says it is BanaPE's to clear.
    #[test]
    fn a_listing_that_cannot_be_read_keeps_the_journal_line() {
        let tools = FakeSubst {
            removal: Some((Some(1), "无法删除该驱动器。")),
            listing: Some((Some(1), "")),
            ..Default::default()
        };
        let path = scratch("listing-failed");
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Subst, "X:", "s1").unwrap();
        let mut errors = Vec::new();

        let outcome = remove_subst(&tools, &mut journal, "X:", &mut errors);

        assert!(
            matches!(outcome, SubstRemoval::StillMapped(_)),
            "a listing that failed must not clear the line: {outcome:?}"
        );
        let reopened = Journal::open(path);
        let kept = reopened
            .entries()
            .iter()
            .find(|entry| entry.kind == Kind::Subst)
            .expect("the line has to stay on disk");
        assert!(
            kept.rejected.is_some(),
            "the kept line carries the reason: {kept:?}"
        );
    }

    /// Premise: a build failed after `dism /Mount-Wim` and step 3 mapped `X:`.
    /// Expectation: hives unloaded first, then `X:` dropped, then the image discarded, and the
    /// discard reported as done.
    /// A failure here means a failed build keeps holding the machine - the next run cannot mount
    /// into the same directory.
    #[test]
    fn a_failed_build_hands_back_the_hives_then_the_drive_then_the_image() {
        let host = FaultHost {
            mounted: true,
            ..Default::default()
        };

        let (calls, logs) = run_hand_back(host, "X:", MOUNT_DIR);

        assert_eq!(
            calls,
            vec!["hives", "subst", "unmount"],
            "the hand-back order is hives, drive, image"
        );
        assert!(
            logs.iter()
                .any(|line| line == "info: 已卸载 WIM 映像（更改已放弃）"),
            "the discard has to be logged as done: {logs:?}"
        );
    }

    /// Premise: the SUBST drive is already gone and the image is still held open by something.
    /// Expectation: both ends report their error and the chain still visits all three steps.
    /// A failure here means one error silently skips a later step, which is how a build leaves the
    /// image mounted after reporting a failure.
    #[test]
    fn the_hand_back_keeps_going_when_a_step_fails() {
        let host = FaultHost {
            subst_error: Some("The system cannot find the drive specified."),
            unmount_error: Some("the mount point is in use"),
            mounted: true,
            ..Default::default()
        };

        let (calls, logs) = run_hand_back(host, "X:", MOUNT_DIR);

        assert_eq!(
            calls,
            vec!["hives", "subst", "unmount"],
            "a failing SUBST removal must not skip the discard"
        );
        assert!(
            logs.iter()
                .any(|line| line.starts_with("warn: 撤销 SUBST 失败")
                    && line.contains("cannot find the drive")),
            "the SUBST failure has to be logged with its reason: {logs:?}"
        );
        assert!(
            logs.iter()
                .any(|line| line.starts_with("warn: 卸载 WIM 映像失败")
                    && line.contains("mount point is in use")),
            "the discard failure has to be logged with its reason: {logs:?}"
        );
    }

    /// Premise: step 3 could not map a drive, so the mount path stands in for the drive letter.
    /// Expectation: no `subst /D` is issued, the image is still discarded.
    /// A failure here means the engine issues `subst` against a path instead of a drive letter.
    #[test]
    fn no_subst_drive_means_no_drive_removal() {
        let host = FaultHost {
            mounted: true,
            ..Default::default()
        };

        let (calls, _) = run_hand_back(host, MOUNT_DIR, MOUNT_DIR);

        assert_eq!(calls, vec!["hives", "unmount"]);
    }

    /// Premise: nothing is mounted, because the failure happened before or without a mount.
    /// Expectation: the hives and the drive are still handed back, no discard is issued.
    /// A failure here means a failed build unmounts an image it does not own - another build's or
    /// a user's - and destroys work that was never this run's.
    #[test]
    fn an_image_that_is_not_mounted_is_not_discarded() {
        let host = FaultHost {
            mounted: false,
            ..Default::default()
        };

        let (calls, logs) = run_hand_back(host, "X:", MOUNT_DIR);

        assert_eq!(calls, vec!["hives", "subst"]);
        assert!(
            !logs.iter().any(|line| line.contains("WIM 映像")),
            "no image means no discard log: {logs:?}"
        );
    }

    /// Premise: the discard of a mounted image is refused - the mount point is busy, or the one
    /// elevation prompt was declined.
    /// Expectation: the refusal is logged with its reason, the discard is asked for exactly once
    /// (no retry), and `hand_back` still returns so the caller reports the original build error.
    /// A failure here means a refused unmount either disappears silently (residue with no trace)
    /// or loops, holding up the failure path the user is waiting on.
    #[test]
    fn a_refused_discard_is_logged_once_and_does_not_block_the_failure() {
        let host = FaultHost {
            unmount_error: Some("the mount point is in use"),
            mounted: true,
            ..Default::default()
        };

        let (calls, logs) = run_hand_back(host, MOUNT_DIR, MOUNT_DIR);

        assert_eq!(
            calls,
            vec!["hives", "unmount"],
            "one attempt, no retry after a refused discard"
        );
        let warnings = logs
            .iter()
            .filter(|line| line.starts_with("warn: 卸载 WIM 映像失败"))
            .count();
        assert_eq!(
            warnings, 1,
            "the refusal is reported exactly once: {logs:?}"
        );
        assert!(
            logs.iter()
                .any(|line| line.contains("mount point is in use")),
            "the refusal has to carry its reason: {logs:?}"
        );
    }
}
