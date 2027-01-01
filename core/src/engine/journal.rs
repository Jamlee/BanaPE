//! What a build attached to this machine, written down before it attaches it.
//!
//! A build takes three things from the machine: a DISM mount, a SUBST drive and `HKLM` hives.
//! A clean build and a failed build both hand them back; a killed process runs no code, so the
//! leftovers survive until the next start. This journal is how the next start knows which ones
//! are its own: one line per attachment, written before the attachment is made and removed when
//! it is released.
//!
//! Only entries in this file are ever undone. Enumerating `subst`, `HKLM` or
//! `dism /Get-MountedWimInfo` instead would also reach mounts, drives and hives the user made,
//! and one `dism /Unmount-Wim` on the wrong directory destroys work nobody asked to touch.

use crate::engine::tool_runner::{decode_exit, long_tool_timeout, tool_timeout, RunsCommands};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The attachments a build (or the interface, for an image) makes, each undone by one command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// `dism /Unmount-Wim /MountDir:<id> /Discard`.
    Mount,
    /// `subst <id> /D`.
    Subst,
    /// `reg unload HKLM\<id>`.
    Hive,
    /// An `.iso` attached with `Mount-DiskImage`: `id` is the image file and `Dismount-DiskImage
    /// -ImagePath <id>` detaches it. Recorded by the interface layer, which is what attaches an
    /// ISO; the engine only knows the same journal line and can clear a leftover one.
    Iso,
}

impl Kind {
    /// Word used in the log line for this kind.
    fn as_str(self) -> &'static str {
        match self {
            Kind::Mount => "mount",
            Kind::Subst => "subst",
            Kind::Hive => "hive",
            Kind::Iso => "iso",
        }
    }
}

/// One attachment: what it is, which path / drive / key it holds, which build made it and when.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub kind: Kind,
    /// The mount directory, the drive letter (`X:`) or the hive key (`Tmp_SYSTEM`).
    pub id: String,
    /// Build session that made the attachment; only that session releases it on the happy path.
    pub session: String,
    /// Local time, `YYYY-MM-DDTHH:MM:SS`; forensic only, never used to decide anything.
    pub recorded_at: String,
    /// True once the attachment is known to be on the machine. Hive keys are recorded before
    /// `reg load` and only confirmed after it returned, so a line that is still `false` says
    /// "we meant to load this" and never "we did": it must not be unloaded by us.
    #[serde(default = "confirmed_by_default")]
    pub confirmed: bool,
    /// Why this line was refused as untrusted. A rejected line is kept on disk for a person to
    /// read and is never executed again, so a tampered file cannot retry every build.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejected: Option<String>,
}

/// Old lines were written after the attachment existed, so they are confirmed by definition.
fn confirmed_by_default() -> bool {
    true
}

/// Why an undo did not happen, which decides what the journal does with the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoFailure {
    /// The id is not a shape this kind can produce - refuse it and never try again.
    Rejected(String),
    /// A real attempt failed (locked, not elevated, tool missing); keep the line and retry later.
    Failed(String),
    /// A well-formed entry this build is not responsible for: it belongs to another output folder.
    /// Kept in the file, never executed, and cleared on the run where the machine no longer holds
    /// it. Distinct from [`Rejected`](Self::Rejected), which means "this line is wrong": owning
    /// another folder is not tampering, so the line must not stay marked unexecutable forever.
    NotOurs(String),
}

impl UndoFailure {
    pub fn message(&self) -> &str {
        match self {
            UndoFailure::Rejected(reason)
            | UndoFailure::Failed(reason)
            | UndoFailure::NotOurs(reason) => reason,
        }
    }
}

/// Undoes one entry against the real machine.
pub trait JournalHost {
    fn undo(&mut self, entry: &Entry) -> Result<(), UndoFailure>;

    /// Whether the machine still holds this entry.
    ///
    /// A line is written before the attachment is made, so a build killed in between - or one
    /// whose output folder was deleted later - leaves a line about something that is not there.
    /// Undoing such a line can only fail: `dism` answers exit 50 "The request is not supported"
    /// for a directory that is not mounted, and the entry then gets reported as uncleared on
    /// every later run. Asking first turns that into one line saying it is gone.
    ///
    /// The default is "yes": a host that cannot tell must attempt the undo, which is the safe
    /// direction - a real attachment is never dropped from the file by a failed question.
    fn holds(&mut self, _entry: &Entry) -> bool {
        true
    }
}

/// Every kind the file can hold, in the order a build makes them.
pub const ALL_KINDS: [Kind; 4] = [Kind::Mount, Kind::Subst, Kind::Hive, Kind::Iso];

/// What one build owns, and therefore all it may clear. `Kind::Iso` is missing on purpose: the
/// interface attaches an image and keeps it while the build reads from it.
pub const BUILD_KINDS: [Kind; 3] = [Kind::Mount, Kind::Subst, Kind::Hive];

/// The real machine behind [`JournalHost`]: one external command per kind.
///
/// Every id here comes from a file any process of this user can append to, and the commands run
/// elevated. So each id is checked against the one shape its kind can produce before it reaches
/// `dism`, `reg` or `subst`; anything else is refused as [`UndoFailure::Rejected`] and never runs.
///
/// Never prompts: an unelevated process gets the "administrator rights required" error, the entry
/// stays in the journal and is retried by the next elevated run.
pub(crate) struct MachineUndo<'a> {
    pub(crate) runner: &'a dyn RunsCommands,
    /// The build's output folder, the only place a recorded mount may point into. `None` means
    /// the caller has no folder to check against, so no `mount` line is executable here.
    pub(crate) output_dir: Option<&'a Path>,
}

impl JournalHost for MachineUndo<'_> {
    fn undo(&mut self, entry: &Entry) -> Result<(), UndoFailure> {
        // The decision - including every id check - is made before anything else happens, so
        // there is no path from a refused id to a spawned command. `plan` is pure and tested on
        // its own, which is what lets a test prove a refused id never reaches `dism`/`reg`/`subst`.
        match plan(entry, self.output_dir)? {
            UndoPlan::Command {
                tool,
                args,
                admin,
                long,
            } => {
                let timeout = match long {
                    true => long_tool_timeout(),
                    false => tool_timeout(),
                };
                // A hive that is not loaded has nothing to unload, and the question goes to
                // `reg query`'s exit code: `reg` explains itself in the language of the machine,
                // so matching its wording ("unable to find", "找不到指定的注册表项") only works on
                // the system the match was written for. On a Japanese or German Windows the line
                // would stay in the journal and be retried, and reported as uncleared, forever.
                if entry.kind == Kind::Hive && !self.hive_is_loaded(&entry.id, timeout) {
                    return Ok(());
                }
                match self.runner.run_for_code(tool, &args, admin, timeout) {
                    Ok((Some(0), _)) => Ok(()),
                    // The text is the message, never the verdict: the code above decided.
                    Ok((code, output)) => Err(UndoFailure::Failed(format!(
                        "Command failed: {} {} (exit {})\n{}",
                        tool,
                        args.join(" "),
                        decode_exit(code),
                        output
                    ))),
                    Err(error) => Err(UndoFailure::Failed(error)),
                }
            }
            UndoPlan::PowerShell(script) => {
                self.runner.run_script(&script).map_err(UndoFailure::Failed)
            }
        }
    }

    /// Whether the machine still holds the entry - see [`JournalHost::holds`].
    ///
    /// A line the whitelist refuses is never put to the machine: answering "gone" for it would
    /// delete the line and its evidence without the refusal ever being recorded, and asking
    /// `reg query` about a key taken from the file hands an arbitrary string to a child process.
    /// Those entries answer "held" so `undo` runs next and writes the refusal back.
    fn holds(&mut self, entry: &Entry) -> bool {
        if plan(entry, self.output_dir).is_err() {
            return true;
        }
        match entry.kind {
            Kind::Mount => match self.mounted_dirs() {
                Some(dirs) => dirs.iter().any(|dir| same_path(dir, &entry.id)),
                None => true,
            },
            Kind::Subst => match self.subst_drives() {
                Some(drives) => drives
                    .iter()
                    .any(|drive| drive.eq_ignore_ascii_case(&entry.id)),
                None => true,
            },
            Kind::Hive => self.hive_is_loaded(&entry.id, tool_timeout()),
            // The interface keeps an image mounted while the build reads from it, so this host
            // never asks the question for one: a build clears no `iso` line at all.
            Kind::Iso => true,
        }
    }
}

impl MachineUndo<'_> {
    /// Whether `HKLM\<key>` is loaded right now.
    ///
    /// `Ok(Some(0))` from `reg query` means loaded, any other code means not loaded - that is the
    /// whole read. When the query cannot even start, the answer is "treat as loaded" so the unload
    /// still runs and its own failure is reported instead of the line being silently cleared.
    fn hive_is_loaded(&self, key: &str, timeout: Duration) -> bool {
        let args = vec!["query".to_string(), format!("HKLM\\{key}")];
        match self.runner.run_for_code("reg", &args, false, timeout) {
            Ok((Some(0), _)) => true,
            Ok(_) => false,
            Err(_) => true,
        }
    }

    /// Directories `dism` reports as mounted, or `None` when the machine cannot answer.
    ///
    /// `None` covers the unelevated case (`/Get-MountedWimInfo` needs the token) and a timeout:
    /// both mean "unknown", and an unknown answer must leave the line alone.
    fn mounted_dirs(&self) -> Option<Vec<String>> {
        let args = vec!["/English".to_string(), "/Get-MountedWimInfo".to_string()];
        match self
            .runner
            .run_for_code("dism", &args, true, tool_timeout())
        {
            Ok((Some(0), output)) => Some(parse_mounted_dirs(&output)),
            _ => None,
        }
    }

    /// Drive letters `subst` currently maps, or `None` when the command cannot answer.
    fn subst_drives(&self) -> Option<Vec<String>> {
        match self
            .runner
            .run_for_code("subst", &[], false, tool_timeout())
        {
            Ok((Some(0), output)) => Some(parse_subst_drives(&output)),
            _ => None,
        }
    }
}

/// The one command an entry asks for. Built by [`plan`], which is pure: it checks the id and
/// writes the command line, and never touches the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoPlan {
    /// An external tool with its arguments, whether it needs the administrator token, and
    /// whether it needs the long deadline (moving a whole image).
    Command {
        tool: &'static str,
        args: Vec<String>,
        admin: bool,
        long: bool,
    },
    /// A PowerShell script, for the actions no `.exe` covers.
    PowerShell(String),
}

/// Decides what could undo `entry`, or refuses it.
///
/// The refusal happens here and nowhere later: a `Rejected` from this function means no command
/// was built, so none can be run. Everything a tampered journal line could aim at is decided in
/// `validate` plus the unconfirmed-hive rule below.
pub fn plan(entry: &Entry, output_dir: Option<&Path>) -> Result<UndoPlan, UndoFailure> {
    validate(entry, output_dir)?;
    Ok(match entry.kind {
        Kind::Mount => UndoPlan::Command {
            tool: "dism",
            args: vec![
                "/English".to_string(),
                "/Unmount-Wim".to_string(),
                format!("/MountDir:{}", entry.id),
                "/Discard".to_string(),
            ],
            admin: true,
            long: true,
        },
        Kind::Subst => UndoPlan::Command {
            tool: "subst",
            args: vec![entry.id.clone(), "/D".to_string()],
            admin: false,
            long: false,
        },
        Kind::Hive => {
            if !entry.confirmed {
                // Recorded before `reg load`, never confirmed by it: the key may be someone
                // else's, so it is reported and left alone instead of unloaded.
                return Err(UndoFailure::Rejected(format!(
                    "journal 写了 HKLM\\{} 但没有确认加载成功，BanaPE 不会卸载它",
                    entry.id
                )));
            }
            UndoPlan::Command {
                tool: "reg",
                args: vec!["unload".to_string(), format!("HKLM\\{}", entry.id)],
                admin: true,
                long: false,
            }
        }
        Kind::Iso => UndoPlan::PowerShell(dismount_script(&entry.id)),
    })
}

/// Refuse an id that the kind could not have produced.
///
/// Whitelist, not blacklist: each kind accepts exactly one shape and every other string is
/// rejected. This is the boundary the journal file crosses - a line written by any low-privilege
/// process of the same user must not be able to aim an elevated `dism` / `reg` / `subst` at a
/// path, key or drive of its choosing.
pub fn validate(entry: &Entry, output_dir: Option<&Path>) -> Result<(), UndoFailure> {
    let reject = |reason: String| Err(UndoFailure::Rejected(reason));
    match entry.kind {
        Kind::Mount => {
            let Some(parts) = normalize(Path::new(&entry.id)) else {
                return reject(format!(
                    "挂载目录不是可接受的绝对路径（含 `..` 或 UNC）: {}",
                    entry.id
                ));
            };
            // A mount inside another output folder is well-formed, just not this run's: it is
            // reported and left alone, never marked unexecutable. Only the exact directory this
            // build uses may be unmounted - not a parent, not a child.
            let Some(output_dir) = output_dir else {
                return Err(UndoFailure::NotOurs(format!(
                    "没有输出文件夹，无法确认挂载目录 {} 属于本次构建",
                    entry.id
                )));
            };
            let root = output_dir.join("_Factory_").join("target").join("mounted");
            let Some(root_parts) = normalize(&root) else {
                return Err(UndoFailure::NotOurs(format!(
                    "输出文件夹不是可接受的绝对路径: {}",
                    root.display()
                )));
            };
            if parts != root_parts {
                return Err(UndoFailure::NotOurs(format!(
                    "挂载目录属于另一个输出文件夹，本次不动: {}",
                    entry.id
                )));
            }
            Ok(())
        }
        Kind::Hive => match hive_key_is_known(&entry.id) {
            true => Ok(()),
            false => reject(format!(
                "注册表键不是 BanaPE 加载的四个之一: HKLM\\{}",
                entry.id
            )),
        },
        Kind::Subst => match is_drive_letter(&entry.id) {
            true => Ok(()),
            false => reject(format!("SUBST 盘符不是单个大写字母加冒号: {}", entry.id)),
        },
        Kind::Iso => match normalize(Path::new(&entry.id)) {
            Some(parts) if parts.len() > 1 => Ok(()),
            _ => reject(format!(
                "ISO 路径不是可接受的绝对路径（含 `..` 或 UNC）: {}",
                entry.id
            )),
        },
    }
}

/// The hive keys one build may load, in the order `Registry::load_pe_hives` visits them. Used to
/// record the intent before the load, so the names live in one place and cannot drift.
pub fn hive_candidates(src_dir: Option<&str>) -> Vec<&'static str> {
    let mut keys = vec!["Tmp_DEFAULT", "Tmp_SOFTWARE", "Tmp_SYSTEM", "Tmp_DRIVERS"];
    if src_dir.is_some() {
        keys.extend(["Src_DEFAULT", "Src_SOFTWARE", "Src_SYSTEM", "Src_DRIVERS"]);
    }
    keys
}

/// `Tmp_*` / `Src_*` plus one of the four hive names - the only keys this engine loads.
fn hive_key_is_known(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    let Some((prefix, name)) = upper.split_once('_') else {
        return false;
    };
    if prefix != "TMP" && prefix != "SRC" {
        return false;
    }
    matches!(name, "DEFAULT" | "SOFTWARE" | "SYSTEM" | "DRIVERS")
}

/// `X:` and nothing else.
fn is_drive_letter(id: &str) -> bool {
    let bytes = id.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_uppercase() && bytes[1] == b':'
}

/// Path components lowercased, so the comparison is case-insensitive like the filesystem is.
/// `None` for anything this code refuses outright: `..` anywhere, a UNC prefix, or a path that
/// is not rooted.
fn normalize(path: &Path) -> Option<Vec<String>> {
    use std::path::Component;
    let mut parts = Vec::new();
    let mut rooted = false;
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => match prefix.kind() {
                std::path::Prefix::UNC(_, _) | std::path::Prefix::VerbatimUNC(_, _) => return None,
                _ => parts.push(prefix.as_os_str().to_string_lossy().to_lowercase()),
            },
            Component::RootDir => {
                rooted = true;
                parts.push("/".to_string());
            }
            Component::CurDir => {}
            Component::ParentDir => return None,
            Component::Normal(part) => parts.push(part.to_string_lossy().to_lowercase()),
        }
    }
    match rooted && parts.len() > 1 {
        true => Some(parts),
        false => None,
    }
}

/// Whether two paths name the same directory, case-insensitively and whatever the separator.
fn same_path(left: &str, right: &str) -> bool {
    match (normalize(Path::new(left)), normalize(Path::new(right))) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Mount directories out of `dism /English /Get-MountedWimInfo`.
///
/// With `/English` the labels are fixed, whatever language Windows speaks:
/// `Mount Dir : A:\tmp\_Factory_\target\mounted`. The banner, `No mounted images found` and the
/// `Image File` / `Image Index` lines carry no mount directory and are skipped. The localized
/// label is accepted too, for a host that ignores `/English`.
fn parse_mounted_dirs(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            let (label, value) = line.split_once(':')?;
            let label = label.trim().to_ascii_lowercase();
            let is_mount_dir =
                label == "mount dir" || label == "挂载目录" || label == "mount dir :";
            let value = value.trim();
            (is_mount_dir && !value.is_empty()).then(|| value.to_string())
        })
        .collect()
}

/// Drive letters out of `subst` with no arguments, whose lines read `X:\: => C:\target`.
fn parse_subst_drives(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            let (left, _) = line.split_once("=>")?;
            let letter = left.trim().chars().next()?;
            letter
                .is_ascii_alphabetic()
                .then(|| format!("{}:", letter.to_ascii_uppercase()))
        })
        .collect()
}

/// `Dismount-DiskImage` by image path, which is how Windows finds the device it attached for that
/// file. Single quotes are doubled because that is what PowerShell reads as a literal quote.
pub fn dismount_script(iso_path: &str) -> String {
    let quoted = iso_path.replace('\'', "''");
    format!("$ErrorActionPreference = 'Stop'; Dismount-DiskImage -ImagePath '{quoted}' | Out-Null")
}

/// What a reconcile did with one entry: either it is gone from the machine and from the file, or
/// it stayed and the reason is here.
pub struct Reconciled {
    pub entry: Entry,
    pub error: Option<String>,
    /// The machine no longer held the entry, so the line was dropped without running anything.
    /// Reported as one line saying it is gone, not as a failed undo.
    pub settled_without_action: bool,
}

/// Append-only-per-line file of outstanding attachments. Deliberately not a database: the file
/// has to stay readable and editable by a person staring at a broken machine.
pub struct Journal {
    path: PathBuf,
    entries: Vec<Entry>,
}

/// `journal.jsonl` in the user's state folder (see [`crate::paths::state_dir`]): this file is
/// **state, not a scratch file** - it names the mounts, SUBST drives and registry hives the next run
/// has to clear, sometimes elevated, and a temp cleanup that took it away would leave them on the
/// machine with nothing that knows about them. Per user, because SUBST drives are per user.
///
/// Never the working directory: a restart from another folder used to read a different journal, or
/// an empty one. [`Journal::open`] creates the folder; a folder that cannot be created surfaces as
/// a failed booking, not as a silent no-op.
pub fn default_path() -> PathBuf {
    crate::paths::state_dir().join("journal.jsonl")
}

/// Identifier of one build run, unique across every run of this process and across processes:
/// local time to the second, the process id, and a counter that never repeats inside the process.
///
/// The counter is what makes two builds started in the same second differ. Without it the second
/// run takes the first run's leftovers for its own session and skips them - the one failure mode
/// the "a start does not resume on its own" rule cannot survive.
pub fn build_session_id() -> String {
    let second = chrono::Local::now().format("%Y%m%dT%H%M%S").to_string();
    session_id_within(&second, std::process::id(), next_run_seq())
}

/// Counter behind [`build_session_id`]: one value per call, never repeated in the process.
fn next_run_seq() -> u64 {
    static RUN_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    RUN_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The id shape of one run: `<second>-<pid>-<n>`. Pure so the "same second, same process,
/// two runs" case is testable without waiting for a clock tick.
fn session_id_within(second: &str, pid: u32, seq: u64) -> String {
    format!("{second}-{pid}-{seq}")
}

impl Journal {
    pub fn open_default() -> Self {
        Self::open(default_path())
    }

    /// Load the file at `path`. A missing file is an empty journal. A line that does not parse
    /// (half-written by a crash) is dropped: one unreadable line must not cost the rest.
    ///
    /// Decoded line by line, never as one block: reading the whole file as UTF-8 fails on a single
    /// damaged byte and then drops every record with it - including the mounts that still need
    /// undoing. A byte-order mark from an editor is not part of the JSON and is dropped too.
    pub fn open(path: PathBuf) -> Self {
        let mut entries = Vec::new();
        if let Ok(bytes) = std::fs::read(&path) {
            for raw in bytes.split(|byte| *byte == b'\n') {
                let line = match std::str::from_utf8(raw) {
                    Ok(line) => line.trim_matches('\u{feff}').trim(),
                    Err(_) => continue,
                };
                if line.is_empty() {
                    continue;
                }
                if let Ok(entry) = serde_json::from_str::<Entry>(line) {
                    entries.push(entry);
                }
            }
        }
        Self { path, entries }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Record an attachment before it is made.
    ///
    /// The line reaches the disk first: a process that dies right after `dism /Mount-Wim` must
    /// still leave the mount findable. Recording the same (kind, id) twice keeps one line, so a
    /// retried step cannot multiply entries.
    pub fn record(&mut self, kind: Kind, id: &str, session: &str) -> Result<(), String> {
        self.record_entry(kind, id, session, true)
    }

    /// Record that this run is *about* to attach something, before the command that does it.
    ///
    /// Only the hive flow needs the difference: `reg load HKLM\Tmp_X` fails when the key already
    /// exists, so a line written before the load cannot prove the key is ours until
    /// [`confirm`](Self::confirm) is written after the load returned. A kill in between leaves a
    /// line that reconcile reports but never acts on.
    pub fn record_intent(&mut self, kind: Kind, id: &str, session: &str) -> Result<(), String> {
        self.record_entry(kind, id, session, false)
    }

    /// The command that attaches this id returned: the machine holds it, so the line is ours.
    pub fn confirm(&mut self, kind: Kind, id: &str) -> Result<(), String> {
        let mut changed = false;
        for entry in self.entries.iter_mut() {
            if entry.kind == kind && entry.id == id && !entry.confirmed {
                entry.confirmed = true;
                changed = true;
            }
        }
        if changed {
            return self.rewrite();
        }
        Ok(())
    }

    /// Keep the line but mark it untrusted, so no later run executes it again.
    pub fn reject(&mut self, kind: Kind, id: &str, reason: &str) -> Result<(), String> {
        let mut changed = false;
        for entry in self.entries.iter_mut() {
            if entry.kind == kind && entry.id == id && entry.rejected.is_none() {
                entry.rejected = Some(reason.to_string());
                changed = true;
            }
        }
        if changed {
            return self.rewrite();
        }
        Ok(())
    }

    fn record_entry(
        &mut self,
        kind: Kind,
        id: &str,
        session: &str,
        confirmed: bool,
    ) -> Result<(), String> {
        if self.entries.iter().any(|e| e.kind == kind && e.id == id) {
            return Ok(());
        }
        let entry = Entry {
            kind,
            id: id.to_string(),
            session: session.to_string(),
            recorded_at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            confirmed,
            rejected: None,
        };
        self.append(&entry)?;
        self.entries.push(entry);
        Ok(())
    }

    /// Drop one attachment from the file, once the machine no longer holds it.
    pub fn release(&mut self, kind: Kind, id: &str) -> Result<(), String> {
        let before = self.entries.len();
        self.entries.retain(|e| !(e.kind == kind && e.id == id));
        if self.entries.len() == before {
            return Ok(());
        }
        self.rewrite()
    }

    /// Drop every attachment of one kind made by one session.
    pub fn release_session(&mut self, kind: Kind, session: &str) -> Result<(), String> {
        let before = self.entries.len();
        self.entries
            .retain(|e| !(e.kind == kind && e.session == session));
        if self.entries.len() == before {
            return Ok(());
        }
        self.rewrite()
    }

    /// Undo every outstanding attachment, one entry at a time, and remove the ones that came
    /// back clean. Nothing outside the file is touched, so a user's own mount, drive or hive is
    /// out of reach even when it looks exactly like a BanaPE leftover.
    pub fn reconcile<H: JournalHost>(&mut self, host: &mut H) -> Vec<Reconciled> {
        self.reconcile_kinds(host, &ALL_KINDS, None)
    }

    /// The same, limited to the kinds the caller actually owns and to sessions other than
    /// `current_session`.
    ///
    /// A build reconciles [`BUILD_KINDS`] and leaves `Kind::Iso` alone: the interface attaches an
    /// image for step 1 and keeps reading from it while the build runs, so detaching it at build
    /// start would pull the media root out from under the build it is about to do. Entries of
    /// other kinds stay in the file, unread and unreported. `current_session` is skipped for the
    /// same reason: this run's own lines describe what it is holding right now, so undoing them
    /// would take away what the run is working on.
    pub fn reconcile_kinds<H: JournalHost>(
        &mut self,
        host: &mut H,
        kinds: &[Kind],
        current_session: Option<&str>,
    ) -> Vec<Reconciled> {
        let outstanding: Vec<Entry> = self
            .entries
            .clone()
            .into_iter()
            .filter(|entry| kinds.contains(&entry.kind))
            .filter(|entry| match current_session {
                Some(session) => entry.session != session,
                None => true,
            })
            .collect();
        let mut outcomes = Vec::with_capacity(outstanding.len());
        for entry in outstanding {
            // A rejected line stays in the file for a person to read and is never executed
            // again: retrying it every build would turn a tampered file into repeated attempts.
            if let Some(reason) = entry.rejected.clone() {
                outcomes.push(Reconciled {
                    entry,
                    error: Some(format!("已标记为不可执行: {reason}")),
                    settled_without_action: false,
                });
                continue;
            }
            // Nothing on the machine holds it any more: the line describes an attachment that was
            // never made or is already gone. Running `dism` / `reg` / `subst` at it could only
            // fail, so the line is settled here instead of being reported as uncleared forever.
            if !host.holds(&entry) {
                let error = self.release(entry.kind, &entry.id).err();
                outcomes.push(Reconciled {
                    entry,
                    error,
                    settled_without_action: true,
                });
                continue;
            }
            match host.undo(&entry) {
                Ok(()) => {
                    // A release that cannot be written keeps the entry: the machine is clean but
                    // the next start will try again, which is the safe direction of this error.
                    let error = self.release(entry.kind, &entry.id).err();
                    outcomes.push(Reconciled {
                        entry,
                        error,
                        settled_without_action: false,
                    });
                }
                Err(UndoFailure::Rejected(reason)) => {
                    let error = self
                        .reject(entry.kind, &entry.id, &reason)
                        .err()
                        .or(Some(reason));
                    outcomes.push(Reconciled {
                        entry,
                        error,
                        settled_without_action: false,
                    });
                }
                // Not ours stays in the file untouched: no `rejected` marker, so it can settle
                // itself on a later run once the machine stops holding it.
                Err(UndoFailure::NotOurs(reason)) | Err(UndoFailure::Failed(reason)) => outcomes
                    .push(Reconciled {
                        entry,
                        error: Some(reason),
                        settled_without_action: false,
                    }),
            }
        }
        outcomes
    }

    fn append(&self, entry: &Entry) -> Result<(), String> {
        use std::io::Write;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!("Cannot create the journal folder {}: {e}", parent.display())
            })?;
        }
        let line = serde_json::to_string(entry)
            .map_err(|e| format!("Cannot serialize the journal entry: {e}"))?;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| format!("Cannot open the journal {}: {e}", self.path.display()))?;
        file.write_all(format!("{line}\n").as_bytes())
            .map_err(|e| format!("Cannot append to the journal {}: {e}", self.path.display()))?;
        // On disk before the attachment exists, not after: the whole point is surviving a kill.
        file.sync_data()
            .map_err(|e| format!("Cannot flush the journal {}: {e}", self.path.display()))?;
        Ok(())
    }

    /// Rewrite the file through a temporary sibling and a rename, so a crash mid-write leaves the
    /// previous content instead of half a journal.
    fn rewrite(&self) -> Result<(), String> {
        let mut body = String::new();
        for entry in &self.entries {
            let line = serde_json::to_string(entry)
                .map_err(|e| format!("Cannot serialize the journal entry: {e}"))?;
            body.push_str(&line);
            body.push('\n');
        }
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!("Cannot create the journal folder {}: {e}", parent.display())
            })?;
        }
        let temporary = self.path.with_extension("jsonl.tmp");
        std::fs::write(&temporary, body)
            .map_err(|e| format!("Cannot write the journal {}: {e}", temporary.display()))?;
        std::fs::rename(&temporary, &self.path)
            .map_err(|e| format!("Cannot replace the journal {}: {e}", self.path.display()))?;
        Ok(())
    }
}

/// Log line for one reconcile outcome, so the caller does not have to format the kinds itself.
pub fn describe(outcome: &Reconciled) -> (String, &'static str) {
    let kind = outcome.entry.kind.as_str();
    let id = &outcome.entry.id;
    match (&outcome.error, outcome.settled_without_action) {
        (None, true) => (
            format!("上次构建残留的 {kind} {id} 机器上已不存在，清单已清除"),
            "info",
        ),
        (None, false) => (format!("已核销上次构建残留的 {kind}: {id}"), "info"),
        (Some(error), _) => (
            format!("上次构建残留的 {kind} {id} 未能核销，仍记在清单里: {error}"),
            "warn",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tool_runner::ToolRunner;
    use std::cell::RefCell;

    /// Stands in for the machine: answers per entry and records the order it was asked in.
    #[derive(Default)]
    struct FakeHost {
        undone: RefCell<Vec<(Kind, String)>>,
        refuse: Option<&'static str>,
        reject: Option<&'static str>,
    }

    impl JournalHost for FakeHost {
        fn undo(&mut self, entry: &Entry) -> Result<(), UndoFailure> {
            self.undone
                .borrow_mut()
                .push((entry.kind, entry.id.clone()));
            if let Some(reason) = self.reject {
                return Err(UndoFailure::Rejected(reason.to_string()));
            }
            match self.refuse {
                Some(reason) if entry.kind == Kind::Hive => {
                    Err(UndoFailure::Failed(reason.to_string()))
                }
                _ => Ok(()),
            }
        }
    }

    /// What one tampered id must produce: a permanent rejection, or a report that it is not ours.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Tamper {
        Rejected,
        NotOurs,
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = crate::engine::scratch::root("journal").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("journal.jsonl")
    }

    /// Answers the two questions `MachineUndo` asks about a hive, so a key that is gone and an
    /// unload that is refused can be tested without an administrator token or a real hive.
    ///
    /// `query` is the answer to `reg query`, `unload` the answer to `reg unload`; the text is
    /// deliberately arbitrary, because nothing may be decided by it.
    #[derive(Default)]
    struct FakeRunner {
        query: Option<(Option<i32>, &'static str)>,
        unload: Option<(Option<i32>, &'static str)>,
        calls: RefCell<Vec<String>>,
    }

    impl RunsCommands for FakeRunner {
        fn run_for_code(
            &self,
            tool: &str,
            args: &[String],
            _admin: bool,
            _timeout: Duration,
        ) -> Result<(Option<i32>, String), String> {
            let line = format!("{tool} {}", args.join(" "));
            self.calls.borrow_mut().push(line.clone());
            let answer = match args.first().map(String::as_str) {
                Some("query") => self.query,
                _ => self.unload,
            };
            match answer {
                Some((code, output)) => Ok((code, output.to_string())),
                None => Err(format!("no answer prepared for `{line}`")),
            }
        }

        fn run_script(&self, _script: &str) -> Result<(), String> {
            Err("a hive undo runs no script".to_string())
        }
    }

    /// A confirmed entry of one kind, shaped like a build would leave it.
    fn entry(kind: Kind, id: &str) -> Entry {
        Entry {
            kind,
            id: id.to_string(),
            session: "s1".to_string(),
            recorded_at: "2027-01-01T00:00:00".to_string(),
            confirmed: true,
            rejected: None,
        }
    }

    /// Premise: a tampered `hive` line names a key this engine never loads, and the next build
    /// runs against the real machine host.
    /// Expectation: the line is refused, marked `rejected` and keeps its reason; no `reg` command
    /// is ever started for it - neither a `query` about the key from the file nor an `unload`.
    /// A failure here means asking "does the machine still hold it?" before the whitelist runs:
    /// the answer "no" deletes the line and its evidence, the refusal is never written back, and
    /// an arbitrary key string from the file reaches a child process.
    #[test]
    fn a_refused_line_is_marked_without_asking_the_machine() {
        let path = scratch("refused-no-question");
        let mut journal = Journal::open(path.clone());
        journal
            .record(Kind::Hive, r"Tmp_SYSTEM\..\SAM", "attacker")
            .unwrap();
        journal.record(Kind::Subst, "1:", "attacker").unwrap();

        let runner = FakeRunner::default();
        let mut host = MachineUndo {
            runner: &runner as &dyn RunsCommands,
            output_dir: None,
        };
        let outcomes = journal.reconcile(&mut host);

        assert_eq!(outcomes.len(), 2);
        assert!(
            runner.calls.borrow().is_empty(),
            "a refused id must not reach a child process: {:?}",
            runner.calls.borrow()
        );
        for outcome in &outcomes {
            assert!(
                outcome.error.is_some(),
                "{} was not reported",
                outcome.entry.id
            );
            assert!(
                !outcome.settled_without_action,
                "{} was not refused",
                outcome.entry.id
            );
        }
        let reopened = Journal::open(path);
        assert_eq!(
            reopened.entries().len(),
            2,
            "refusing must not delete the lines"
        );
        assert!(reopened
            .entries()
            .iter()
            .all(|entry| entry.rejected.is_some()));
    }

    /// Premise: a build records a mount, a drive and a hive, then the process dies.
    /// Expectation: the next start reads all three back, in the order they were made.
    /// A failure here means a killed build's residue is invisible to the next run - the state
    /// that left `target\mounted` mounted and `HKLM\Tmp_*` loaded for hours.
    #[test]
    fn a_killed_build_leaves_its_attachments_readable() {
        let path = scratch("round-trip");
        let mut journal = Journal::open(path.clone());
        journal
            .record(Kind::Mount, r"A:\tmp\_Factory_\target\mounted", "s1")
            .unwrap();
        journal.record(Kind::Subst, "X:", "s1").unwrap();
        journal.record(Kind::Hive, "Tmp_SYSTEM", "s1").unwrap();

        let reopened = Journal::open(path);
        let kinds: Vec<(Kind, &str)> = reopened
            .entries()
            .iter()
            .map(|e| (e.kind, e.id.as_str()))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (Kind::Mount, r"A:\tmp\_Factory_\target\mounted"),
                (Kind::Subst, "X:"),
                (Kind::Hive, "Tmp_SYSTEM"),
            ]
        );
        assert_eq!(reopened.entries()[0].session, "s1");
        assert!(!reopened.entries()[0].recorded_at.is_empty());
    }

    /// Premise: the same attachment is recorded twice (a step retried, or the same drive picked
    /// again in the same run).
    /// Expectation: the file holds one line, so a release clears it and nothing stays behind.
    /// A failure here means a released drive keeps an entry forever and every later build warns
    /// about a leftover that is not there.
    #[test]
    fn recording_the_same_attachment_twice_keeps_one_line() {
        let path = scratch("dedupe");
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Subst, "X:", "s1").unwrap();
        journal.record(Kind::Subst, "X:", "s1").unwrap();

        assert_eq!(journal.entries().len(), 1);
        assert_eq!(Journal::open(path).entries().len(), 1);
    }

    /// Premise: a mount is committed and unmounted, so the entry is released while the drive it
    /// sat behind is still recorded.
    /// Expectation: only the released entry disappears, on disk too.
    /// A failure here means a successful build either forgets its drive (leftover next start) or
    /// forgets there was ever a mount (which hides a real residue).
    #[test]
    fn releasing_one_attachment_leaves_the_others() {
        let path = scratch("release");
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Mount, r"A:\m", "s1").unwrap();
        journal.record(Kind::Subst, "X:", "s1").unwrap();

        journal.release(Kind::Mount, r"A:\m").unwrap();

        let reopened = Journal::open(path);
        assert_eq!(reopened.entries().len(), 1);
        assert_eq!(reopened.entries()[0].kind, Kind::Subst);
    }

    /// Premise: step 6 unloads the hives of this session; another build's entry is in the file.
    /// Expectation: `release_session` clears this session's hives and nothing else.
    /// A failure here means one build's unload hides another build's still-loaded hive.
    #[test]
    fn releasing_a_session_leaves_other_sessions_alone() {
        let path = scratch("session");
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Hive, "Tmp_SYSTEM", "s1").unwrap();
        journal.record(Kind::Hive, "Tmp_SOFTWARE", "s2").unwrap();

        journal.release_session(Kind::Hive, "s1").unwrap();

        let reopened = Journal::open(path);
        assert_eq!(reopened.entries().len(), 1);
        assert_eq!(reopened.entries()[0].session, "s2");
    }

    /// Premise: an interrupted build left one mount and one drive behind.
    /// Expectation: reconcile asks for exactly those two and empties the file.
    /// A failure here means either the residue stays (next build cannot mount) or the reconcile
    /// reaches something nobody recorded.
    #[test]
    fn reconcile_undoes_exactly_what_the_file_lists() {
        let path = scratch("reconcile");
        let mut journal = Journal::open(path.clone());
        journal
            .record(Kind::Mount, r"A:\tmp\_Factory_\target\mounted", "s1")
            .unwrap();
        journal.record(Kind::Subst, "X:", "s1").unwrap();
        let mut host = FakeHost::default();

        let outcomes = journal.reconcile(&mut host);

        assert_eq!(outcomes.len(), 2, "one outcome per entry");
        assert!(
            outcomes.iter().all(|o| o.error.is_none()),
            "both came back clean"
        );
        let undone = host.undone.borrow().clone();
        assert_eq!(
            undone,
            vec![
                (Kind::Mount, r"A:\tmp\_Factory_\target\mounted".to_string()),
                (Kind::Subst, "X:".to_string()),
            ]
        );
        assert!(journal.entries().is_empty());
        assert!(
            Journal::open(path).entries().is_empty(),
            "the file is empty too"
        );
    }

    /// Premise: the journal is empty, which is the normal case on every clean machine.
    /// Expectation: reconcile touches nothing and spawns nothing.
    /// A failure here means a clean start still runs `dism` / `subst` / `reg` commands on a
    /// machine where BanaPE never mounted anything.
    #[test]
    fn an_empty_journal_undoes_nothing() {
        let path = scratch("empty");
        let mut journal = Journal::open(path);
        let mut host = FakeHost::default();

        let outcomes = journal.reconcile(&mut host);

        assert!(outcomes.is_empty());
        assert!(host.undone.borrow().is_empty());
    }

    /// Premise: one entry cannot be undone (the hive is still held by a driver, or the process is
    /// not elevated).
    /// Expectation: it stays in the file with its reason, the others are still handled.
    /// A failure here means a refused undo silently disappears and the next build repeats the
    /// same failure with no record of why.
    #[test]
    fn an_entry_that_cannot_be_undone_stays_recorded_with_its_reason() {
        let path = scratch("refused");
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Mount, r"A:\m", "s1").unwrap();
        journal.record(Kind::Hive, "Tmp_SYSTEM", "s1").unwrap();
        let mut host = FakeHost {
            refuse: Some("Access is denied."),
            ..Default::default()
        };

        let outcomes = journal.reconcile(&mut host);

        assert_eq!(outcomes.len(), 2);
        assert!(outcomes[0].error.is_none());
        let refused = outcomes[1].error.as_deref().unwrap_or_default();
        assert!(refused.contains("Access is denied"), "{refused}");
        let (line, level) = describe(&outcomes[1]);
        assert_eq!(level, "warn");
        assert!(line.contains("Tmp_SYSTEM"), "{line}");
        assert_eq!(journal.entries().len(), 1);
        assert_eq!(journal.entries()[0].kind, Kind::Hive);
        assert_eq!(Journal::open(path).entries().len(), 1);
    }

    /// Premise: the file was half-written when the machine lost power.
    /// Expectation: the readable lines load, the torn one is dropped.
    /// A failure here means one damaged line loses every residue record at once, which is the
    /// moment they matter most.
    #[test]
    fn a_torn_line_does_not_cost_the_rest_of_the_journal() {
        let path = scratch("torn");
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Subst, "X:", "s1").unwrap();
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str("{\"kind\":\"hive\",\"id\":\"Tmp_SYS\n");
        std::fs::write(&path, text).unwrap();

        let reopened = Journal::open(path);
        assert_eq!(reopened.entries().len(), 1);
        assert_eq!(reopened.entries()[0].id, "X:");
    }

    /// Premise: a start-up reconcile runs while this same session already holds an attachment
    /// (a step re-entered, or a second entry point starting inside the run).
    /// Expectation: the run's own lines are left alone; only other sessions' leftovers are undone.
    /// A failure here means a build detaches the mount it is working on.
    #[test]
    fn a_run_does_not_reconcile_its_own_session() {
        let path = scratch("own-session");
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Mount, r"A:\m", "this-run").unwrap();
        journal
            .record(Kind::Mount, r"A:\other", "previous-run")
            .unwrap();

        let mut host = FakeHost::default();
        let outcomes = journal.reconcile_kinds(&mut host, &BUILD_KINDS, Some("this-run"));

        assert_eq!(outcomes.len(), 1);
        assert_eq!(
            *host.undone.borrow(),
            vec![(Kind::Mount, r"A:\other".to_string())]
        );
        assert_eq!(journal.entries().len(), 1);
        assert_eq!(journal.entries()[0].session, "this-run");
    }

    /// Premise: a tampered `mount` line points at a folder the build never mounts - a system
    /// directory, a child of the real mount directory, or the real one walked back out with `..`.
    /// Expectation: `plan` refuses every one of them, so no command is even built; `undo` returns
    /// `Rejected`, which is the variant only the pre-spawn check can produce (a command that
    /// actually ran would come back `Failed`, and on this host every `dism` call fails without an
    /// administrator token).
    /// A failure here means a writable journal aims an elevated `dism /Unmount-Wim /Discard` at
    /// any directory, destroying a mount the user never handed to BanaPE.
    #[test]
    fn mount_ids_outside_the_build_folder_never_reach_dism() {
        let output = Path::new(r"A:\tmp\out");
        let root = r"A:\tmp\out\_Factory_\target\mounted";
        let ids = [
            r"C:\Windows".to_string(),
            format!(r"{root}\sub"),
            format!(r"{root}\..\..\x"),
        ];
        for id in &ids {
            let entry = entry(Kind::Mount, id);
            // `C:\Windows` and the child directory are well-formed paths, so they are refused as
            // "another folder's business" rather than as tampering; walking out with `..` is not a
            // path this kind can produce at all. Neither variant may build a command.
            match plan(&entry, Some(output)) {
                Err(UndoFailure::Rejected(reason)) | Err(UndoFailure::NotOurs(reason)) => {
                    assert!(!reason.is_empty(), "the refusal has to say why")
                }
                other => panic!("{id} had to be refused before any command, got {other:?}"),
            }
            // The same refusal through the real host: Rejected or NotOurs, never Failed.
            let runner = ToolRunner::new();
            let mut host = MachineUndo {
                runner: &runner as &dyn RunsCommands,
                output_dir: Some(output),
            };
            match host.undo(&entry) {
                Err(UndoFailure::Rejected(_)) | Err(UndoFailure::NotOurs(_)) => {}
                Err(UndoFailure::Failed(error)) => panic!("{id} reached a command: {error}"),
                Ok(()) => panic!("{id} was undone, which must never happen"),
            }
        }
    }

    /// Premise: a tampered `hive` line names a key this engine never loads, or walks out of one;
    /// another was written before `reg load` and never confirmed.
    /// Expectation: `plan` refuses all three, and the refused line stays on disk (a refusal is not
    /// a deletion - the next person has to see what was in the file).
    /// A failure here means a bad key is aimed at `reg unload`, or a refused line is quietly
    /// dropped so nobody can tell the file was tampered with.
    #[test]
    fn hive_ids_outside_the_four_keys_never_reach_reg_and_stay_recorded() {
        let refused = [
            entry(Kind::Hive, "SAM"),
            entry(Kind::Hive, r"Tmp_DEFAULT\.."),
            Entry {
                confirmed: false,
                ..entry(Kind::Hive, "Tmp_DEFAULT")
            },
        ];
        for bad in &refused {
            match plan(bad, None) {
                Err(UndoFailure::Rejected(_)) => {}
                other => panic!("{} had to be refused, got {other:?}", bad.id),
            }
        }
        assert!(plan(&entry(Kind::Hive, "Tmp_DEFAULT"), None).is_ok());

        // Through the journal: the line is refused, marked, and still in the file.
        let path = scratch("hive-refused");
        let mut journal = Journal::open(path.clone());
        for bad in &refused {
            journal.record(bad.kind, &bad.id, "attacker").unwrap();
            if !bad.confirmed {
                journal.release(bad.kind, &bad.id).unwrap();
                journal
                    .record_intent(bad.kind, &bad.id, "attacker")
                    .unwrap();
            }
        }
        let runner = ToolRunner::new();
        let mut host = MachineUndo {
            runner: &runner as &dyn RunsCommands,
            output_dir: None,
        };
        let outcomes = journal.reconcile(&mut host);
        assert_eq!(outcomes.len(), refused.len());
        for outcome in &outcomes {
            assert!(
                outcome.error.is_some(),
                "{} had to be reported",
                outcome.entry.id
            );
        }
        let reopened = Journal::open(path);
        assert_eq!(
            reopened.entries().len(),
            refused.len(),
            "refusing a line must not delete it"
        );
        assert!(reopened
            .entries()
            .iter()
            .all(|entry| entry.rejected.is_some()));
    }

    /// Premise: a tampered `subst` line names something that is not a drive letter.
    /// Expectation: all three shapes are refused before `subst` runs.
    /// A failure here means a writable journal can remove a drive the user mapped themselves.
    #[test]
    fn subst_ids_that_are_not_a_drive_letter_never_reach_subst() {
        for id in ["AB:", r"C:\", "c:"] {
            let bad = entry(Kind::Subst, id);
            match plan(&bad, None) {
                Err(UndoFailure::Rejected(reason)) => assert!(reason.contains("盘符"), "{reason}"),
                other => panic!("{id} had to be refused, got {other:?}"),
            }
        }
        assert_eq!(
            plan(&entry(Kind::Subst, "B:"), None),
            Ok(UndoPlan::Command {
                tool: "subst",
                args: vec!["B:".to_string(), "/D".to_string()],
                admin: false,
                long: false,
            })
        );
    }

    /// Premise: a crash left one line of the journal cut in the middle of a character, so those
    /// bytes are not UTF-8.
    /// Expectation: the other two records survive; only the damaged line is dropped. The same file
    /// read as one UTF-8 block loses all three.
    /// A failure here means a half-written byte silently forgets every mount this engine owes an
    /// undo, and the user is left with an image that stays mounted.
    #[test]
    fn one_damaged_line_does_not_cost_the_other_records() {
        let path = scratch("damaged-line");
        let mut journal = Journal::open(path.clone());
        journal
            .record(Kind::Hive, "Tmp_DEFAULT", "s1")
            .expect("record one");
        journal
            .record(Kind::Mount, r"A:\tmp\out\_Factory_\target\mounted", "s1")
            .expect("record two");
        let text = std::fs::read_to_string(&path).expect("the journal this test just wrote");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "two records, two lines");
        let damaged = [
            lines[0].as_bytes(),
            b"\n\xff\xfe\x80",
            b"\n",
            lines[1].as_bytes(),
        ]
        .concat();
        std::fs::write(&path, &damaged).expect("rewrite with the damaged line");

        let reopened = Journal::open(path);
        assert_eq!(
            reopened.entries().len(),
            2,
            "the undamaged records must survive"
        );
    }

    /// Premise: two builds start inside the same second of the same process - which is what a
    /// double click on Start, or a restart after a fast failure, does.
    /// Expectation: every id differs, carries the process id and grows a counter (`<second>-<pid>-<n>`).
    /// A failure here means the second run takes the first run's leftovers for its own session and
    /// skips them: nothing clears them and the first build's mount survives every retry.
    #[test]
    fn two_runs_in_the_same_second_get_different_session_ids() {
        // Three calls back to back: the common case is the same wall-clock second, but a
        // second boundary may fall between two calls, so the test asserts what must hold
        // either way - distinct ids and a counter that only grows.
        let ids: Vec<String> = (0..3).map(|_| build_session_id()).collect();
        let unique: std::collections::HashSet<&String> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "every id must differ: {ids:?}");
        let pid = std::process::id();
        let mut counts = Vec::new();
        for id in &ids {
            let parts: Vec<&str> = id.split('-').collect();
            assert_eq!(parts.len(), 3, "the id is <second>-<pid>-<n>: {id}");
            assert_eq!(
                parts[1],
                pid.to_string(),
                "the id carries the process id: {id}"
            );
            counts.push(
                parts[2]
                    .parse::<u64>()
                    .unwrap_or_else(|e| panic!("the last field is a counter in {id}: {e}")),
            );
        }
        assert!(
            counts.windows(2).all(|w| w[1] > w[0]),
            "the counter must grow: {counts:?}"
        );
    }

    /// Premise: two builds start inside the same wall-clock second of the same process, which
    /// the counter test can only reach when no clock tick falls between the calls.
    /// Expectation: with the second pinned, the ids still differ, and the only field that
    /// differs is the counter.
    /// A failure here means `build_session_id` falls back to `<second>-<pid>` alone: a double
    /// click on Start makes the second run adopt the first run's journal lines as its own.
    #[test]
    fn a_pinned_second_still_yields_two_ids() {
        let first = session_id_within("20270101T183200", 4242, 0);
        let second = session_id_within("20270101T183200", 4242, 1);
        assert_ne!(first, second, "same second must not mean same id");
        assert_eq!(first, "20270101T183200-4242-0");
        assert_eq!(second, "20270101T183200-4242-1");
    }

    /// Premise: any process of this user appended a line of its own to the journal, and the next
    /// build runs elevated.
    /// Expectation: every id that is not the one shape its kind produces is rejected, and the
    /// rejection is written back so no later build tries again.
    /// A failure here means a writable file aims an elevated `dism` / `reg` / `subst` at a path,
    /// key or drive the user never chose: forced discard of any mount, unload of any HKLM key,
    /// removal of any SUBST drive.
    #[test]
    fn a_tampered_line_is_rejected_and_never_executed() {
        let output = Path::new(r"A:\tmp\out");
        // A well-formed absolute mount outside this run's folder is *not ours*, not unexecutable:
        // it is reported and left in the file so a later run settles it. Everything the kind could
        // not have produced is rejected and marked, so no later build tries it again.
        let tampers: Vec<(Kind, &str, Tamper)> = vec![
            (Kind::Mount, r"C:\Windows", Tamper::NotOurs),
            (
                Kind::Mount,
                r"A:\tmp\out\_Factory_\target\mounted\..\..\..\..\Windows",
                Tamper::Rejected,
            ),
            (Kind::Mount, r"\\server\share\mounted", Tamper::Rejected),
            (Kind::Mount, r"mounted", Tamper::Rejected),
            (Kind::Hive, "SAM", Tamper::Rejected),
            (Kind::Hive, "Tmp_SAM", Tamper::Rejected),
            (Kind::Hive, r"Tmp_SYSTEM\..\SAM", Tamper::Rejected),
            (Kind::Subst, "AB:", Tamper::Rejected),
            (Kind::Subst, r"A:\", Tamper::Rejected),
            (Kind::Subst, "1:", Tamper::Rejected),
        ];
        for (kind, id, expected) in tampers {
            let entry = Entry {
                kind,
                id: id.to_string(),
                session: "attacker".to_string(),
                recorded_at: "2027-01-01T00:00:00".to_string(),
                confirmed: true,
                rejected: None,
            };
            let outcome = validate(&entry, Some(output));
            match expected {
                Tamper::Rejected => assert!(
                    matches!(outcome, Err(UndoFailure::Rejected(_))),
                    "{kind:?} {id} had to be rejected, got {outcome:?}"
                ),
                Tamper::NotOurs => assert!(
                    matches!(outcome, Err(UndoFailure::NotOurs(_))),
                    "{kind:?} {id} had to be reported as not ours, got {outcome:?}"
                ),
            }
        }

        let path = scratch("tampered");
        let mut journal = Journal::open(path.clone());
        journal
            .record(Kind::Mount, r"C:\Windows", "attacker")
            .unwrap();
        let mut host = FakeHost {
            reject: Some("not our mount"),
            ..Default::default()
        };
        let outcomes = journal.reconcile(&mut host);
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].error.is_some());
        let mut reopened = Journal::open(path.clone());
        assert_eq!(reopened.entries().len(), 1, "the line stays readable");
        assert_eq!(
            reopened.entries()[0].rejected.as_deref(),
            Some("not our mount")
        );

        // A second run reports it without asking the machine again.
        let mut again = FakeHost::default();
        let outcomes = reopened.reconcile(&mut again);
        assert!(
            again.undone.borrow().is_empty(),
            "rejected lines never re-run"
        );
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0]
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("不可执行"));
    }

    /// Premise: shapes this engine really produces, which must still be accepted.
    /// Expectation: they pass validation; case and separators do not matter, `..` does.
    /// A failure here means the guard blocks the build's own leftovers and residue stays forever.
    #[test]
    fn the_shapes_this_engine_writes_are_accepted() {
        let output = Path::new(r"A:\tmp\out");
        let accepted = vec![
            (Kind::Mount, r"A:\tmp\out\_Factory_\target\mounted"),
            (Kind::Mount, r"a:\TMP\out\_Factory_\TARGET\mounted"),
            (Kind::Hive, "Tmp_DEFAULT"),
            (Kind::Hive, "Src_SOFTWARE"),
            (Kind::Subst, "B:"),
            (Kind::Iso, r"E:\iso\win11.iso"),
        ];
        for (kind, id) in accepted {
            let entry = Entry {
                kind,
                id: id.to_string(),
                session: "s1".to_string(),
                recorded_at: "2027-01-01T00:00:00".to_string(),
                confirmed: true,
                rejected: None,
            };
            assert!(
                validate(&entry, Some(output)).is_ok(),
                "{kind:?} {id} had to be accepted"
            );
        }

        // A mount line with no output folder to check against is not executable either.
        let entry = Entry {
            kind: Kind::Mount,
            id: r"A:\tmp\out\_Factory_\target\mounted".to_string(),
            session: "s1".to_string(),
            recorded_at: "2027-01-01T00:00:00".to_string(),
            confirmed: true,
            rejected: None,
        };
        assert!(validate(&entry, None).is_err());
    }

    /// Premise: a hive line written before `reg load` and never confirmed (the process died in
    /// between).
    /// Expectation: the undo refuses it instead of unloading a key it cannot prove is ours.
    /// A failure here means the pre-load record becomes a way to unload a hive the user loaded.
    #[test]
    fn an_unconfirmed_hive_line_is_never_unloaded_by_us() {
        let path = scratch("intent");
        let mut journal = Journal::open(path.clone());
        journal
            .record_intent(Kind::Hive, "Tmp_SYSTEM", "s1")
            .unwrap();
        assert!(!journal.entries()[0].confirmed);

        journal.confirm(Kind::Hive, "Tmp_SYSTEM").unwrap();
        assert!(Journal::open(path.clone()).entries()[0].confirmed);

        let unconfirmed = Entry {
            kind: Kind::Hive,
            id: "Tmp_SYSTEM".to_string(),
            session: "s1".to_string(),
            recorded_at: "2027-01-01T00:00:00".to_string(),
            confirmed: false,
            rejected: None,
        };
        assert!(validate(&unconfirmed, None).is_ok());
        // The guard sits next to the command it guards and refuses before spawning anything.
        let runner = ToolRunner::new();
        let mut host = MachineUndo {
            runner: &runner as &dyn RunsCommands,
            output_dir: None,
        };
        match host.undo(&unconfirmed) {
            Err(UndoFailure::Rejected(reason)) => {
                assert!(reason.contains("Tmp_SYSTEM"), "{reason}")
            }
            other => panic!("an unconfirmed hive line must be rejected, got {other:?}"),
        }
    }

    /// Premise: a journal line says `Tmp_SYSTEM` is loaded, but `reg query` reports it is not
    /// (exit 1) and the message is a string this engine has never seen.
    /// Expectation: the line is cleared without any `reg unload` being issued, decided by the code
    /// alone.
    /// A failure here means the verdict still comes from `reg`'s wording: on a Japanese or German
    /// system the message matches nothing, the unload fails, and the line stays in the journal and
    /// is retried and reported forever.
    #[test]
    fn a_hive_the_exit_code_says_is_gone_is_cleared_without_unloading() {
        let runner = FakeRunner {
            query: Some((Some(1), "ERROR: このキーは存在しません")),
            ..Default::default()
        };
        let mut host = MachineUndo {
            runner: &runner as &dyn RunsCommands,
            output_dir: None,
        };

        let outcome = host.undo(&entry(Kind::Hive, "Tmp_SYSTEM"));

        assert!(
            outcome.is_ok(),
            "a key that is gone is already clean: {outcome:?}"
        );
        assert_eq!(
            *runner.calls.borrow(),
            vec!["reg query HKLM\\Tmp_SYSTEM".to_string()],
            "no unload for a key that is not there"
        );
    }

    /// Premise: the key is loaded (exit 0) while `reg query` prints text that reads exactly like
    /// the old "missing key" message.
    /// Expectation: the unload still runs, because the exit code says loaded.
    /// A failure here means the opposite text match survives: a loaded hive is treated as already
    /// clean and stays on the machine.
    #[test]
    fn a_loaded_key_whose_text_reads_like_a_missing_key_is_still_unloaded() {
        let runner = FakeRunner {
            query: Some((Some(0), "ERROR: Unable to find the specified registry key.")),
            unload: Some((Some(0), "")),
            ..Default::default()
        };
        let mut host = MachineUndo {
            runner: &runner as &dyn RunsCommands,
            output_dir: None,
        };

        let outcome = host.undo(&entry(Kind::Hive, "Tmp_SYSTEM"));

        assert!(outcome.is_ok(), "{outcome:?}");
        assert_eq!(
            *runner.calls.borrow(),
            vec![
                "reg query HKLM\\Tmp_SYSTEM".to_string(),
                "reg unload HKLM\\Tmp_SYSTEM".to_string()
            ],
            "the code said loaded, so the unload has to happen"
        );
    }

    /// Premise: the key is loaded and the unload is refused (exit 1, `Access is denied`).
    /// Expectation: the undo fails with the tool's own words in the message, so the line stays in
    /// the journal and a person can read why.
    /// A failure here means a refused unload is either reported as done - the hive stays loaded
    /// with no trace - or loses its reason.
    #[test]
    fn a_refused_unload_keeps_the_line_and_carries_the_reason() {
        let runner = FakeRunner {
            query: Some((Some(0), "")),
            unload: Some((Some(1), "ERROR: Access is denied.")),
            ..Default::default()
        };
        let mut host = MachineUndo {
            runner: &runner as &dyn RunsCommands,
            output_dir: None,
        };

        match host.undo(&entry(Kind::Hive, "Tmp_SYSTEM")) {
            Err(UndoFailure::Failed(reason)) => {
                assert!(reason.contains("Access is denied"), "{reason}");
                assert!(
                    reason.contains("exit 1"),
                    "the code belongs in the message: {reason}"
                );
            }
            other => panic!("a refused unload must fail, got {other:?}"),
        }
    }

    /// Premise: the interface attached an ISO and its process died before detaching it.
    /// Expectation: the line survives the round trip as `Kind::Iso` carrying the image path, and
    /// reconcile hands exactly that path to the undo.
    /// A failure here means an attached image stays mounted with nobody owning it, which is the
    /// leak the interface reported.
    #[test]
    fn an_attached_iso_is_recorded_and_cleared_by_path() {
        let path = scratch("iso");
        let image = r"A:\tmp\media\win11.iso";
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Iso, image, "s1").unwrap();

        let mut reopened = Journal::open(path);
        let entry = &reopened.entries()[0];
        assert_eq!(entry.kind, Kind::Iso);
        assert_eq!(entry.id, image);
        assert_eq!(entry.session, "s1");

        let mut host = FakeHost::default();
        let outcomes = reopened.reconcile(&mut host);
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].error.is_none(), "{:?}", outcomes[0].error);
        assert_eq!(*host.undone.borrow(), vec![(Kind::Iso, image.to_string())]);
    }

    /// Premise: the interface's image is still attached, and a build starts while step 1 reads
    /// from it; the file also holds a mount the killed build left behind.
    /// Expectation: the build clears its own mount and leaves the image line untouched.
    /// A failure here means starting a build detaches the media root it is about to read, or the
    /// image line is silently forgotten without being detached.
    #[test]
    fn a_build_clears_its_own_attachments_and_leaves_the_image_alone() {
        let path = scratch("build-kinds");
        let image = r"A:\tmp\media\win11.iso";
        let mut journal = Journal::open(path.clone());
        journal.record(Kind::Iso, image, "interface").unwrap();
        journal.record(Kind::Mount, r"A:\m", "build").unwrap();

        let mut host = FakeHost::default();
        let outcomes = journal.reconcile_kinds(&mut host, &BUILD_KINDS, None);

        assert_eq!(outcomes.len(), 1);
        assert_eq!(
            *host.undone.borrow(),
            vec![(Kind::Mount, r"A:\m".to_string())]
        );
        assert_eq!(journal.entries().len(), 1);
        assert_eq!(journal.entries()[0].kind, Kind::Iso);
    }

    /// Premise: `Dismount-DiskImage` gets the image path as a PowerShell literal.
    /// Expectation: a quote inside the path is doubled so it cannot end the literal early.
    /// A failure here means a path containing `'` runs part of itself as script.
    #[test]
    fn the_dismount_script_quotes_the_image_path() {
        let script = dismount_script(r"A:\it's\media.iso");
        assert!(script.contains(r"'A:\it''s\media.iso'"), "{script}");
        assert!(script.contains("Dismount-DiskImage -ImagePath"), "{script}");
    }
}
