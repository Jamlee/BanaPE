use crate::engine::config::AppConfig;
use crate::engine::file_extractor::FileExtractor;
use crate::engine::handback::{hand_back, remove_subst, MachineHandback, SubstRemoval};
use crate::engine::iso_creator::IsoCreator;
use crate::engine::journal::{self, Journal, Kind, MachineUndo};
use crate::engine::registry::Registry;
use crate::engine::tool_runner::{RunOptions, ToolRunner};
use crate::engine::wim_manager::WimManager;
use crate::events::{now_hms, CoreEvent, EventSink};
use crate::patches::{get_all_patches, PatchContext};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

struct BuildStep {
    name: &'static str,
    desc: &'static str,
    weight: u32,
}

/// What a build cannot start without, checked before the first spawn.
///
/// `wimlib-imagex` services the WIM from step 3 on and `oscdimg` writes the ISO in step 11;
/// `dism` is only a fallback and `reg` ships with Windows. `libwim-15.dll` is not a command but
/// the DLL `wimlib-imagex.exe` loads: without it the Windows loader fails with
/// STATUS_DLL_NOT_FOUND (0xC0000135), and before the deadlines existed the parent waited on the
/// invisible error dialog for minutes. Checking all three up front means the first missing piece
/// is named at step 1 instead of surfacing at step 8.
pub const REQUIRED_TOOL_PARTS: [&str; 3] = ["wimlib-imagex.exe", "libwim-15.dll", "oscdimg.exe"];

/// The required parts that are not in place, by name, so the error can say which one is missing.
///
/// The two executables are resolved exactly like a spawn would resolve them (`bin/x64` first,
/// then `PATH`). The DLL has no `PATH` search on Windows: the loader looks next to the executable
/// and nowhere else, so it is checked in the directory the executable was found in.
pub fn missing_required_tools(runner: &ToolRunner) -> Vec<String> {
    let mut missing = Vec::new();
    match runner.locate("wimlib-imagex") {
        Some(exe) => {
            let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
            if !dir.join("libwim-15.dll").is_file() {
                missing.push(format!("libwim-15.dll (next to {})", exe.display()));
            }
        }
        None => missing.push("wimlib-imagex.exe".to_string()),
    }
    if runner.locate("oscdimg").is_none() {
        missing.push("oscdimg.exe".to_string());
    }
    missing
}

/// Message for a missing output folder. Deliberately not phrased as a build failure: nothing was
/// built, and the user has to pick a folder, not read a step.
const MISSING_OUTPUT_DIR: &str = "缺少 output_dir：未选择输出文件夹，构建没有开始。\
    AppConfig.output_dir 是必填项，BanaPE 不再回落到当前工作目录或 BANAPE_FACTORY_ROOT。";

/// The folder `_Factory_` and `_ISO_` are created in, taken from the config and nowhere else.
///
/// Required and absolute. Both properties are the point of this function: a relative folder
/// resolves against whatever directory the process happens to run in, which is how 3.1 GB of
/// `_Factory_` ended up inside the repository while the completion screen named a different,
/// empty folder (measured 2027-01-01). There is no working-directory and no environment fallback.
pub fn resolve_output_dir(config: &AppConfig) -> Result<PathBuf, String> {
    let raw = config.output_dir.trim();
    if raw.is_empty() {
        return Err(MISSING_OUTPUT_DIR.to_string());
    }
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return Err(format!(
            "output_dir 必须是绝对路径，收到 `{raw}`，构建没有开始。"
        ));
    }
    Ok(path)
}

const BUILD_STEPS: [BuildStep; 11] = [
    BuildStep {
        name: "准备工作目录",
        desc: "Creating work directories...",
        weight: 2,
    },
    BuildStep {
        name: "复制 boot.wim",
        desc: "Copying boot.wim...",
        weight: 3,
    },
    BuildStep {
        name: "挂载 WIM 映像",
        desc: "Mounting WIM image...",
        weight: 10,
    },
    BuildStep {
        name: "映射驱动器 (SUBST)",
        desc: "Mapping drive letter...",
        weight: 1,
    },
    BuildStep {
        name: "加载注册表",
        desc: "Loading registry hives...",
        weight: 2,
    },
    BuildStep {
        name: "应用补丁",
        desc: "Applying patches and components...",
        weight: 60,
    },
    BuildStep {
        name: "卸载注册表",
        desc: "Unloading registry hives...",
        weight: 2,
    },
    BuildStep {
        name: "清理日志文件",
        desc: "Cleaning up log files...",
        weight: 1,
    },
    BuildStep {
        name: "提交 WIM 映像",
        desc: "Committing WIM image...",
        weight: 10,
    },
    BuildStep {
        name: "导出优化 WIM",
        desc: "Exporting optimized WIM...",
        weight: 5,
    },
    BuildStep {
        name: "创建启动 ISO",
        desc: "Creating bootable ISO...",
        weight: 4,
    },
];

#[derive(Clone, Serialize)]
pub struct StepInfo {
    pub name: String,
    pub desc: String,
}

/// 获取构建步骤列表
pub fn get_build_steps() -> Vec<StepInfo> {
    BUILD_STEPS
        .iter()
        .map(|s| StepInfo {
            name: s.name.to_string(),
            desc: s.desc.to_string(),
        })
        .collect()
}

/// Weight already accounted for before `step_idx` starts.
fn percent_before(step_idx: usize) -> u32 {
    BUILD_STEPS.iter().take(step_idx).map(|s| s.weight).sum()
}

fn announce(events: &EventSink, step_idx: usize, percent: u32, message: &str, detail: &str) {
    events.send(CoreEvent::BuildProgress {
        percent,
        step_index: Some(step_idx),
        total_steps: Some(BUILD_STEPS.len()),
        message: Some(message.to_string()),
        detail: Some(detail.to_string()),
    });
}

/// A step became active. `current` lets the outer wrapper name the step that failed.
fn enter_step(events: &EventSink, current: &mut usize, step_idx: usize) {
    *current = step_idx;
    let step = &BUILD_STEPS[step_idx];
    events.send(CoreEvent::BuildStep {
        index: step_idx,
        name: step.name.to_string(),
        desc: step.desc.to_string(),
        timestamp: now_hms(),
    });
    // The log keeps the numbered header the UI showed before the pipeline took over.
    events.send(CoreEvent::BuildLog {
        text: format!(
            "[Step {}/{}] {}",
            step_idx + 1,
            BUILD_STEPS.len(),
            step.name
        ),
        level: "info".to_string(),
        timestamp: now_hms(),
    });
    announce(
        events,
        step_idx,
        percent_before(step_idx),
        step.name,
        "正在执行...",
    );
}

/// Progress inside one step. Without this the heaviest step (patches, weight 60) would sit still
/// for most of the bar.
fn advance_inside(events: &EventSink, step_idx: usize, done: u32, total: u32) {
    let step = &BUILD_STEPS[step_idx];
    // A zero total counts as no progress instead of dividing by zero; `max(1)` keeps the division
    // safe without a branch.
    let scaled = step.weight * done.min(total) / total.max(1);
    let detail = format!("{}/{}", done, total);
    announce(
        events,
        step_idx,
        percent_before(step_idx) + scaled,
        step.name,
        &detail,
    );
}

fn step_done(events: &EventSink, step_idx: usize) {
    events.send(CoreEvent::BuildLog {
        text: format!("[OK] {} completed", BUILD_STEPS[step_idx].name),
        level: "success".to_string(),
        timestamp: now_hms(),
    });
}

/// The only build entry point. Success is reported only when the pipeline ran to the end, so a
/// caller cannot get `BuildComplete { success: true }` from a build that did no work.
pub async fn execute_build(
    events: EventSink,
    config: AppConfig,
    wim_manager: &Arc<tokio::sync::Mutex<WimManager>>,
    cancelled: Arc<AtomicBool>,
) -> Result<String, String> {
    execute_build_with_journal(
        events,
        config,
        wim_manager,
        cancelled,
        Journal::open_default(),
    )
    .await
}

/// [`execute_build`] with the journal supplied by the caller, so a test never reads or writes the
/// machine-wide file a real build uses.
async fn execute_build_with_journal(
    events: EventSink,
    config: AppConfig,
    wim_manager: &Arc<tokio::sync::Mutex<WimManager>>,
    cancelled: Arc<AtomicBool>,
    mut journal: Journal,
) -> Result<String, String> {
    let mut current = 0usize;
    // The output folder is checked before anything is created or spawned: where a build writes
    // is not something a build can guess. Reported as its own line, because "no folder chosen" is
    // a configuration mistake the user fixes in the interface, not a failed step.
    let app_root = match resolve_output_dir(&config) {
        Ok(root) => root,
        Err(message) => {
            events.send(CoreEvent::BuildLog {
                text: message.clone(),
                level: "error".to_string(),
                timestamp: now_hms(),
            });
            return Err(message);
        }
    };
    let session = journal::build_session_id();
    let mut book = RunBook {
        journal: &mut journal,
        session: &session,
    };
    let outcome = pipeline(
        &events,
        &config,
        &app_root,
        &mut book,
        wim_manager,
        &cancelled,
        &mut current,
    )
    .await;
    match &outcome {
        Ok(_) => {}
        Err(message) => {
            let step = BUILD_STEPS[current].name;
            let (prefix, level) = if cancelled.load(Ordering::Relaxed) {
                ("[CANCELLED]", "warning")
            } else {
                ("[FAILED]", "error")
            };
            events.send(CoreEvent::BuildLog {
                text: format!("{} {}: {}", prefix, step, message),
                level: level.to_string(),
                timestamp: now_hms(),
            });
        }
    }
    outcome
}

/// The journal and the id of this run, which always travel together: a line without its session
/// cannot be released on the happy path, and a session without the journal knows nothing.
struct RunBook<'a> {
    journal: &'a mut Journal,
    session: &'a str,
}

async fn pipeline(
    events: &EventSink,
    config: &AppConfig,
    app_root: &Path,
    book: &mut RunBook<'_>,
    wim_manager: &Arc<tokio::sync::Mutex<WimManager>>,
    cancelled: &Arc<AtomicBool>,
    current: &mut usize,
) -> Result<String, String> {
    let factory_dir = app_root.join("_Factory_");
    let target_dir = factory_dir.join("target");
    let tmp_dir = factory_dir.join("tmp");
    let mount_dir = target_dir.join("mounted");
    let src_dir = target_dir.join("install");

    let src_folder = config.src_folder.clone();
    let boot_wim_src = PathBuf::from(&src_folder).join("sources").join("boot.wim");
    let boot_index = config.boot_index;

    // Build context (shared state)
    let runner = ToolRunner::new();
    let mut registry = Registry::new();
    let extractor = FileExtractor::new();

    let ctx_mount_dir = mount_dir.to_string_lossy().to_string();
    // Starts as the mount path itself ("no SUBST"); step 3 replaces it with the drive letter.
    let mut ctx_x_drive: String = ctx_mount_dir.clone();
    let mut ctx_pe_build: u32 = 0;
    let mut ctx_pe_lang = "zh-CN".to_string();
    let ctx_pe_arch = "x64".to_string();

    let boot_wim_dest = target_dir.join("boot.wim");

    let log = |level: &str, msg: &str| {
        events.send(CoreEvent::BuildLog {
            text: msg.to_string(),
            level: level.to_string(),
            timestamp: now_hms(),
        });
    };

    // Step 0: Prepare work directory
    enter_step(events, current, 0);
    // Validate the source before creating anything: a wrong install folder must not leave an
    // empty `_Factory_` behind, in the app directory or in a test's working directory.
    if !boot_wim_src.exists() {
        return Err(format!("boot.wim not found: {:?}", boot_wim_src));
    }
    // Tools are checked together with the source, so a package without `bin/x64` says so at step
    // 1 instead of dying at step 6 or 11 with a spawn error that reads like a code bug.
    let missing = missing_required_tools(&runner);
    if !missing.is_empty() {
        return Err(format!(
            "缺少构建工具: {}。把它们放进可执行文件旁 bin/x64（wimlib-imagex.exe 需要同目录的 libwim-15.dll），或加入 PATH。",
            missing.join("、")
        ));
    }
    log("info", &format!("创建工作目录: {:?}", target_dir));
    // Leftovers of a killed build are undone from this journal only - never by scanning `subst`,
    // `HKLM` or `dism /Get-MountedWimInfo`, which would also reach a mount, drive or hive the
    // user made. Each entry that comes back clean leaves the file; each one that does not is
    // logged with its reason and stays recorded for the next attempt. Images (`Kind::Iso`) are
    // not a build attachment: the interface holds the one step 1 reads from, so a build never
    // detaches one, and an `iso` line stays in the file for the interface to clear.
    if !book.journal.entries().is_empty() {
        log(
            "info",
            &format!("检查上次构建残留: {}", book.journal.path().display()),
        );
        let mut undo = MachineUndo {
            runner: &runner as &dyn crate::engine::tool_runner::RunsCommands,
            // Only a mount directory inside this build's own `_Factory_` may be undone, so the
            // folder the journal was written for has to travel with the host.
            output_dir: Some(app_root),
        };
        for outcome in
            book.journal
                .reconcile_kinds(&mut undo, &journal::BUILD_KINDS, Some(book.session))
        {
            let (text, level) = journal::describe(&outcome);
            log(level, &text);
        }
    }
    std::fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(factory_dir.join("log")).map_err(|e| e.to_string())?;

    if cancelled.load(Ordering::Relaxed) {
        return Err("Build cancelled".to_string());
    }

    step_done(events, 0);

    // Step 1: Copy boot.wim
    enter_step(events, current, 1);
    log(
        "info",
        &format!("复制 boot.wim: {:?} -> {:?}", boot_wim_src, boot_wim_dest),
    );
    std::fs::copy(&boot_wim_src, &boot_wim_dest).map_err(|e| e.to_string())?;

    if cancelled.load(Ordering::Relaxed) {
        return Err("Build cancelled".to_string());
    }

    step_done(events, 1);

    // Step 2: Mount WIM
    enter_step(events, current, 2);
    log(
        "info",
        &format!(
            "挂载 WIM: {:?} [{}] -> {:?}",
            boot_wim_dest, boot_index, mount_dir
        ),
    );

    // Get WIM info first
    {
        let wm = wim_manager.lock().await;
        if let Ok(info) = wm.get_info(&boot_wim_dest.to_string_lossy()) {
            ctx_pe_lang = info.lang.clone().unwrap_or_default();
        }
    }

    {
        let mut wm = wim_manager.lock().await;
        // Recorded before the spawn: `dism /Mount-Wim` can fail after the driver already attached
        // the image, and a build that dies here writes nothing afterwards.
        book.journal
            .record(Kind::Mount, &ctx_mount_dir, book.session)
            .map_err(|e| format!("Cannot record the mount in the journal: {e}"))?;
        wm.mount(
            &boot_wim_dest.to_string_lossy(),
            boot_index,
            &mount_dir.to_string_lossy(),
        )?;
    }

    // From here until the commit unmount the image is mounted on this machine: every exit out
    // of this region, error or cancel, must hand it back. A failed build that leaves the image
    // mounted locks the directory and the next run cannot mount into it (2027-01-01: a failed
    // build left `target\mounted` mounted with status Invalid, held open by antivirus handles).
    let mounted: Result<(), String> = async {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Build cancelled".to_string());
        }

        step_done(events, 2);

        // Step 3: SUBST drive
        enter_step(events, current, 3);
        let drive_letters = "XABCDEFGHIJKLMNOPQRSTUVWYZ";
        let mut subst_drive = "X:".to_string();
        for letter in drive_letters.chars() {
            let drive = format!("{}:\\", letter);
            if !std::path::Path::new(&drive).exists() {
                subst_drive = format!("{}:", letter);
                break;
            }
        }
        log(
            "info",
            &format!("映射驱动器: SUBST {} {:?}", subst_drive, mount_dir),
        );
        // Recorded before the mapping exists, released again if the command fails: a drive that
        // is on the machine but not in the journal is exactly the residue nobody finds.
        book.journal
            .record(Kind::Subst, &subst_drive, book.session)
            .map_err(|e| format!("Cannot record the SUBST drive in the journal: {e}"))?;
        match runner.run(
            "subst",
            &[
                subst_drive.clone(),
                mount_dir.to_string_lossy().into_owned(),
            ],
            RunOptions::default(),
        ) {
            Ok(_) => ctx_x_drive = subst_drive.clone(),
            Err(_) => {
                let _ = book.journal.release(Kind::Subst, &subst_drive);
                log(
                    "warn",
                    &format!("SUBST 失败，使用路径替代: {:?}", mount_dir),
                );
                ctx_x_drive = mount_dir.to_string_lossy().to_string();
            }
        }

        if cancelled.load(Ordering::Relaxed) {
            return Err("Build cancelled".to_string());
        }

        step_done(events, 3);

        // Step 4: Load registry
        enter_step(events, current, 4);
        let install_wim = PathBuf::from(&src_folder)
            .join("sources")
            .join("install.wim");
        let src_dir_str = src_dir.to_string_lossy().to_string();
        // Only keys this engine's journal recorded may be cleared by the engine itself when a
        // `reg load` finds them already mounted. Anything else is reported with the command to run
        // by hand: the same rule as every other leftover, prove it is ours before touching it.
        let own_hives: Vec<String> = book
            .journal
            .entries()
            .iter()
            // Only confirmed lines: a line written before `reg load` proves nothing about the
            // key, and a rejected one was refused as untrusted. Clearing a key needs both.
            .filter(|entry| entry.kind == Kind::Hive && entry.confirmed && entry.rejected.is_none())
            .map(|entry| entry.id.clone())
            .collect();
        // Every candidate key is written to the journal *before* `reg load` runs, so a process
        // killed between the two still leaves a line behind. The line stays unconfirmed until the
        // load returns: an unconfirmed hive line is reported, never unloaded, because `reg load`
        // fails when the key already exists and nothing proves the key was ours.
        let candidates =
            journal::hive_candidates(install_wim.exists().then_some(src_dir_str.as_str()));
        for key in &candidates {
            book.journal
                .record_intent(Kind::Hive, key, book.session)
                .map_err(|e| format!("Cannot record the hive {key} in the journal: {e}"))?;
        }
        let loaded = if install_wim.exists() {
            log("info", "提取源 WIM 注册表文件...");
            let outcome = extractor
                .extract_registry_files(&install_wim.to_string_lossy(), 1, &src_dir_str)
                .map_err(|e| format!("Failed to extract the source registry hives: {e}"))?;
            for pattern in &outcome.missing {
                log("warn", &format!("源映像没有 {pattern}"));
            }
            registry.load_pe_hives(
                &mount_dir.to_string_lossy(),
                Some(&src_dir_str),
                &own_hives,
                &log,
            )?
        } else {
            log("info", "加载 PE 注册表...");
            registry.load_pe_hives(&mount_dir.to_string_lossy(), None, &own_hives, &log)?
        };
        // Confirm what the load actually put in HKLM, and drop the candidates it skipped: a file
        // that was missing never became a key, so its line must not become a leftover to clear.
        for key in &candidates {
            match loaded.iter().any(|loaded_key| loaded_key == key) {
                true => book
                    .journal
                    .confirm(Kind::Hive, key)
                    .map_err(|e| format!("Cannot confirm the hive {key} in the journal: {e}"))?,
                false => {
                    let _ = book.journal.release(Kind::Hive, key);
                }
            }
        }
        log(
            "info",
            &format!("已加载注册表配置单元: {}", loaded.join(", ")),
        );

        // Query build version
        if let Ok(output) = registry.query(
            r"HKLM\Src_SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            Some("CurrentBuild"),
        ) {
            if let Some(caps) = regex::Regex::new(r"CurrentBuild\s+REG_SZ\s+(\d+)")
                .ok()
                .and_then(|re| re.captures(&output))
            {
                if let Some(m) = caps.get(1) {
                    ctx_pe_build = m.as_str().parse().unwrap_or(0);
                }
            }
        }
        if ctx_pe_build == 0 {
            log(
                "warn",
                "未能从源映像的 SOFTWARE 注册表读取 CurrentBuild，构建版本号按 0 处理",
            );
        } else {
            log("info", &format!("源映像构建版本号: {}", ctx_pe_build));
        }

        if cancelled.load(Ordering::Relaxed) {
            return Err("Build cancelled".to_string());
        }

        step_done(events, 4);

        // Step 5: Apply patches
        enter_step(events, current, 5);
        log("info", "开始应用补丁...");

        let patches = get_all_patches();
        let total_patches = patches.len();

        for (i, patch) in patches.iter().enumerate() {
            if cancelled.load(Ordering::Relaxed) {
                return Err("Build cancelled".to_string());
            }

            advance_inside(events, 5, i as u32, total_patches as u32);
            log(
                "info",
                &format!("[{}/{}] 应用补丁: {}", i + 1, total_patches, patch.name()),
            );

            let patch_ctx = PatchContext {
                src_wim: install_wim.to_string_lossy().to_string(),
                src_index: 1,
                mount_dir: ctx_mount_dir.clone(),
                x_drive: ctx_x_drive.clone(),
                app_root: app_root.to_string_lossy().to_string(),
                factory_dir: factory_dir.to_string_lossy().to_string(),
                tmp_dir: tmp_dir.to_string_lossy().to_string(),
                pe_build: ctx_pe_build,
                pe_arch: ctx_pe_arch.clone(),
                pe_lang: ctx_pe_lang.clone(),
                options: config.options.clone(),
                components: config.components.clone(),
                registry: &registry,
                extractor: &extractor,
                runner: &runner,
                log: &log,
            };

            patch
                .apply(&patch_ctx)
                .map_err(|e| format!("补丁 {} 失败: {}", patch.name(), e))?;
        }

        log("info", "所有补丁应用完成");

        if cancelled.load(Ordering::Relaxed) {
            return Err("Build cancelled".to_string());
        }

        step_done(events, 5);

        // Step 6: Unload registry
        enter_step(events, current, 6);
        log("info", "卸载注册表...");
        let remaining = registry.unload_pe_hives();
        // Release the session's hive lines, then put back only the ones that refused to unload, so
        // the journal never claims a key is loaded when it is not, and never forgets one that is.
        match book.journal.release_session(Kind::Hive, book.session) {
            Ok(()) => {}
            Err(error) => log("warn", &format!("更新注册表 journal 失败: {error}")),
        }
        for key in &remaining {
            if let Err(error) = book.journal.record(Kind::Hive, key, book.session) {
                log(
                    "warn",
                    &format!("未能把仍在加载的 {key} 写回 journal: {error}"),
                );
            }
        }
        if !remaining.is_empty() {
            log(
                "warn",
                &format!("以下注册表配置单元未能卸载: {}", remaining.join(", ")),
            );
        }

        step_done(events, 6);

        // Step 7: Cleanup log files
        enter_step(events, current, 7);
        log("info", "清理日志文件...");
        let config_dir = mount_dir.join("Windows").join("System32").join("config");
        if config_dir.exists() {
            if let Ok(entries) = std::fs::read_dir(&config_dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.ends_with(".LOG") || name.contains('{') {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
        }

        step_done(events, 7);

        // Step 8: Commit WIM
        enter_step(events, current, 8);
        // Delete SUBST first. Its line only goes once the mapping is verifiably gone: releasing it
        // on a failed `/D` deletes the only record that the drive is BanaPE's to remove.
        if ctx_x_drive != ctx_mount_dir {
            let mut bookkeeping = Vec::new();
            match remove_subst(&runner, book.journal, &ctx_x_drive, &mut bookkeeping) {
                SubstRemoval::Released => {}
                SubstRemoval::NeverMapped => {
                    log("info", &format!("SUBST {} 未映射，无需撤销", ctx_x_drive))
                }
                SubstRemoval::StillMapped(reason) => {
                    log("warn", &format!("撤销 SUBST 失败，映射仍存在: {reason}"))
                }
            }
            for error in bookkeeping {
                log("warn", &format!("更新 SUBST journal 失败: {error}"));
            }
        }
        log("info", "提交 WIM 映像...");
        {
            let mut wm = wim_manager.lock().await;
            wm.unmount(&mount_dir.to_string_lossy(), true)?;
        }
        // The image is committed and unmounted: its line goes, and only now.
        if let Err(error) = book.journal.release(Kind::Mount, &ctx_mount_dir) {
            log("warn", &format!("更新 WIM journal 失败: {error}"));
        }

        step_done(events, 8);
        Ok(())
    }
    .await;

    if let Err(message) = mounted {
        // Hand the machine back before reporting the failure: hives left loaded, a SUBST drive
        // left behind or a mounted image keep the files locked, and the original failure is
        // what the caller must see, so rollback problems are only logged.
        let mut wm = wim_manager.lock().await;
        let mut handback = MachineHandback {
            registry: &mut registry,
            tools: &runner,
            wim: &mut wm,
            journal: &mut *book.journal,
            session: book.session,
            errors: Vec::new(),
        };
        hand_back(&mut handback, &ctx_x_drive, &ctx_mount_dir, &log);
        // Journal bookkeeping that could not be written is reported here, after the rollback ran.
        // Every entry it failed to remove stays in the file for the next start.
        for error in handback.errors.drain(..) {
            log("warn", &format!("journal: {error}"));
        }
        return Err(message);
    }

    // Step 9: Export optimized WIM
    enter_step(events, current, 9);
    let exported_wim = target_dir.join("build").join("boot.wim");
    std::fs::create_dir_all(exported_wim.parent().unwrap()).map_err(|e| e.to_string())?;
    log("info", "导出优化 WIM...");
    {
        let wm = wim_manager.lock().await;
        wm.export(
            &boot_wim_dest.to_string_lossy(),
            &exported_wim.to_string_lossy(),
            1,
        )?;
    }

    step_done(events, 9);

    // Step 10: Create ISO
    enter_step(events, current, 10);
    let iso_dir = app_root.join("_ISO_");
    log("info", "创建启动 ISO...");
    let iso_creator = IsoCreator::new();
    let iso_path = iso_creator.create(
        &src_folder,
        &target_dir.to_string_lossy(),
        &factory_dir.to_string_lossy(),
        &iso_dir.to_string_lossy(),
    )?;
    // The path that leaves this function is the one the interface shows and the one the user
    // opens. `oscdimg` exiting 0 is not proof: the file has to be there.
    let produced = std::fs::metadata(&iso_path)
        .map_err(|e| format!("oscdimg 返回成功但 ISO 不存在: {iso_path} ({e})"))?;
    if produced.len() == 0 {
        return Err(format!("ISO 文件为 0 字节: {iso_path}"));
    }

    step_done(events, 10);
    log("info", &format!("构建完成! ISO: {}", iso_path));
    Ok(iso_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc as StdArc, Mutex as StdMutex};

    fn recording_sink() -> (EventSink, StdArc<StdMutex<Vec<CoreEvent>>>) {
        let seen = StdArc::new(StdMutex::new(Vec::new()));
        let sink_seen = seen.clone();
        let sink = EventSink::new(move |event| sink_seen.lock().unwrap().push(event));
        (sink, seen)
    }

    /// Premise: a caller hands over a config with no output folder - the state the interface had
    /// when the engine still fell back to the working directory.
    /// Expectation: the build refuses before creating anything, and the message says the folder is
    /// missing instead of blaming a step.
    /// A failure here is the 3.1 GB bug: the build writes into whatever directory it was started
    /// from and the completion screen names a folder that stays empty.
    #[test]
    fn a_build_without_an_output_folder_is_refused_by_name() {
        let message = resolve_output_dir(&AppConfig::default())
            .expect_err("an empty output_dir cannot start a build");
        assert!(message.contains("output_dir"), "{message}");
        assert!(!message.contains("[FAILED]"), "{message}");
        assert!(!message.contains("构建失败"), "{message}");

        let blank = AppConfig {
            output_dir: "   ".to_string(),
            ..Default::default()
        };
        assert!(resolve_output_dir(&blank).is_err(), "blank is not a choice");
    }

    /// Premise: the interface passes the folder relative (a hand-edited `config.json`, or a value
    /// copied out of a breadcrumb).
    /// Expectation: rejected, because a relative path resolves against whatever directory the
    /// process happens to have.
    /// A failure here means the output folder depends on how BanaPE was launched.
    #[test]
    fn a_relative_output_folder_is_refused() {
        let config = AppConfig {
            output_dir: "out".to_string(),
            ..Default::default()
        };
        let message = resolve_output_dir(&config).expect_err("relative folders are refused");
        assert!(message.contains("绝对路径"), "{message}");
        assert!(message.contains("out"), "{message}");
    }

    /// Premise: the interface stores the chosen folder as an absolute path.
    /// Expectation: it is used verbatim, trailing separator and all.
    /// A failure here means the build rewrites or normalizes the folder the user picked.
    #[test]
    fn an_absolute_output_folder_is_used_verbatim() {
        let config = AppConfig {
            output_dir: r"A:\tmp\banape-out".to_string(),
            ..Default::default()
        };
        assert_eq!(
            resolve_output_dir(&config).expect("absolute folder"),
            PathBuf::from(r"A:\tmp\banape-out")
        );

        let with_separator = AppConfig {
            output_dir: "A:\\tmp\\banape-out\\".to_string(),
            ..Default::default()
        };
        assert_eq!(
            resolve_output_dir(&with_separator).expect("absolute folder with separator"),
            PathBuf::from(r"A:\tmp\banape-out\")
        );
    }

    /// Premise: the tool folder is missing one of the three required parts at a time.
    /// Expectation: the check names exactly the part that is absent, before any spawn.
    /// A failure here means a build reaches step 8 and fails with STATUS_DLL_NOT_FOUND, or the
    /// interface asks the user to fix a tool that is already in place.
    #[test]
    fn the_preflight_names_the_part_that_is_missing() {
        let dir = crate::engine::scratch::root("preflight");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in REQUIRED_TOOL_PARTS {
            std::fs::write(dir.join(name), b"stub").unwrap();
        }
        let runner = ToolRunner::with_bin_dir(dir.clone());

        assert!(
            missing_required_tools(&runner).is_empty(),
            "all three parts are in place: {:?}",
            missing_required_tools(&runner)
        );

        std::fs::remove_file(dir.join("libwim-15.dll")).unwrap();
        let missing = missing_required_tools(&runner);
        assert_eq!(missing.len(), 1, "only the DLL is gone: {missing:?}");
        assert!(missing[0].contains("libwim-15.dll"), "{missing:?}");
        assert!(
            missing[0].contains("wimlib-imagex.exe"),
            "the message has to say where the DLL belongs: {missing:?}"
        );

        // The DLL back, the ISO writer gone: the other half of the pair.
        std::fs::write(dir.join("libwim-15.dll"), b"stub").unwrap();
        std::fs::remove_file(dir.join("oscdimg.exe")).unwrap();
        let missing = missing_required_tools(&runner);
        assert!(
            missing.iter().all(|part| part.starts_with("oscdimg")),
            "only oscdimg may be reported here (it is not on PATH on this host): {missing:?}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn weights_cover_the_dial_exactly() {
        let total: u32 = BUILD_STEPS.iter().map(|s| s.weight).sum();
        assert_eq!(total, 100, "weights must add up to the whole bar");
        assert_eq!(BUILD_STEPS.len(), 11);
        for (index, step) in BUILD_STEPS.iter().enumerate() {
            assert!(!step.name.is_empty(), "step {index} has no name");
            assert!(!step.desc.is_empty(), "step {index} has no description");
            assert!(step.weight > 0, "step {index} could never show progress");
            assert!(
                percent_before(index) < 100,
                "step {index} starts already complete"
            );
        }
        assert_eq!(percent_before(BUILD_STEPS.len()), 100);
        let mut previous = 0;
        for index in 0..BUILD_STEPS.len() {
            let start = percent_before(index);
            assert!(start >= previous, "step {index} moves the bar backwards");
            previous = start;
        }
    }

    /// Ties the table to the source order: a renamed or reordered step would silently shift every
    /// percentage, so the list is pinned by name.
    #[test]
    fn step_names_are_the_pipeline_order() {
        let names: Vec<&str> = BUILD_STEPS.iter().map(|s| s.name).collect();
        assert_eq!(
            names,
            vec![
                "准备工作目录",
                "复制 boot.wim",
                "挂载 WIM 映像",
                "映射驱动器 (SUBST)",
                "加载注册表",
                "应用补丁",
                "卸载注册表",
                "清理日志文件",
                "提交 WIM 映像",
                "导出优化 WIM",
                "创建启动 ISO",
            ]
        );
    }

    /// The heaviest step must not sit still: half of it lands halfway through its own band.
    #[test]
    fn progress_advances_inside_the_patch_step() {
        let (sink, seen) = recording_sink();
        advance_inside(&sink, 5, 1, 2);
        let events = seen.lock().unwrap();
        let percent = match events.last() {
            Some(CoreEvent::BuildProgress { percent, .. }) => *percent,
            other => panic!("expected a progress event, got {other:?}"),
        };
        assert_eq!(percent, percent_before(5) + BUILD_STEPS[5].weight / 2);
        assert!(percent < percent_before(6));
    }

    /// A step announcement carries the index the UI needs and the weight reached so far.
    #[test]
    fn entering_a_step_moves_the_cursor_and_the_dial() {
        let (sink, seen) = recording_sink();
        let mut current = 99;
        enter_step(&sink, &mut current, 3);
        assert_eq!(current, 3);
        let events = seen.lock().unwrap();
        match &events[0] {
            CoreEvent::BuildStep { index, name, .. } => {
                assert_eq!(*index, 3);
                assert_eq!(name, BUILD_STEPS[3].name);
            }
            other => panic!("expected a step event, got {other:?}"),
        }
        match &events[1] {
            CoreEvent::BuildLog { text, .. } => {
                assert_eq!(text, &format!("[Step 4/11] {}", BUILD_STEPS[3].name));
            }
            other => panic!("expected the numbered step log, got {other:?}"),
        }
        match &events[2] {
            CoreEvent::BuildProgress {
                percent,
                step_index,
                total_steps,
                ..
            } => {
                assert_eq!(*percent, percent_before(3));
                assert_eq!(*step_index, Some(3));
                assert_eq!(*total_steps, Some(11));
            }
            other => panic!("expected a progress event, got {other:?}"),
        }
    }

    /// A build with no source media must stop at the copy step and must never report success
    /// without work. The output folder is a scratch directory named in the config itself: core
    /// has no environment override for it any more, and the journal is a scratch file so this test
    /// never reads or writes the machine-wide one.
    #[test]
    fn a_missing_source_fails_instead_of_reporting_success() {
        let root = crate::engine::scratch::root("builder");
        let _ = std::fs::remove_dir_all(&root);
        let (sink, seen) = recording_sink();
        let config = AppConfig {
            src_folder: root.join("no-such-media").to_string_lossy().to_string(),
            output_dir: root.to_string_lossy().to_string(),
            ..Default::default()
        };
        let journal = Journal::open(root.join("journal.jsonl"));

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let manager = StdArc::new(tokio::sync::Mutex::new(WimManager::new()));
        let cancelled = StdArc::new(AtomicBool::new(false));
        let outcome = runtime.block_on(execute_build_with_journal(
            sink, config, &manager, cancelled, journal,
        ));

        let _ = std::fs::remove_dir_all(&root);

        let message = outcome.expect_err("a build without boot.wim cannot succeed");
        assert!(message.contains("boot.wim"), "unexpected error: {message}");

        let events = seen.lock().unwrap();
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, CoreEvent::BuildComplete { .. })),
            "success must not be reported for a build that did no work"
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, CoreEvent::BuildLog { text, level, .. }
                if level == "error" && text.starts_with("[FAILED]"))),
            "the failing step must be logged with [FAILED]"
        );
        let last_step = events.iter().rev().find_map(|e| match e {
            CoreEvent::BuildStep { index, .. } => Some(*index),
            _ => None,
        });
        assert_eq!(
            last_step,
            Some(0),
            "a missing source stops the build while preparing, before anything is written"
        );
    }
}
