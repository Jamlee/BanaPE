use crate::engine::tool_runner::{is_elevated, long_tool_timeout, RunOptions, ToolRunner};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WimImageInfo {
    pub image_count: Option<u32>,
    pub images: Vec<WimImage>,
    pub version: Option<String>,
    pub arch: Option<String>,
    pub lang: Option<String>,
    pub build: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WimImage {
    pub index: Option<u32>,
    pub name: Option<String>,
    pub arch: Option<String>,
    pub build: Option<String>,
    pub lang: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MountState {
    pub mounted: bool,
    pub mount_dir: Option<String>,
    pub wim_path: Option<String>,
    pub index: Option<u32>,
}

pub struct WimManager {
    runner: ToolRunner,
    pub mount_state: MountState,
}

impl Default for WimManager {
    fn default() -> Self {
        Self::new()
    }
}

impl WimManager {
    pub fn new() -> Self {
        Self {
            runner: ToolRunner::new(),
            mount_state: MountState {
                mounted: false,
                mount_dir: None,
                wim_path: None,
                index: None,
            },
        }
    }

    /// Get WIM image information.
    ///
    /// Parsed from the file itself: `wimlib-imagex` is not part of Windows, and `dism.exe` is
    /// manifested as requireAdministrator, so its read-only `/Get-WimInfo` also fails with 740
    /// when the app runs unelevated. Neither is a usable dependency for step 1.
    pub fn get_info(&self, wim_path: &str) -> Result<WimImageInfo, String> {
        crate::engine::wim_meta::read(wim_path)
    }

    /// Mount a WIM image
    pub fn mount(&mut self, wim_path: &str, index: u32, mount_dir: &str) -> Result<(), String> {
        if self.mount_state.mounted {
            return Err("WIM is already mounted. Please unmount first.".to_string());
        }

        let mount_path = PathBuf::from(mount_dir);
        if !mount_path.exists() {
            std::fs::create_dir_all(&mount_path)
                .map_err(|e| format!("Failed to create mount dir: {}", e))?;
        }

        let mount_dir_str = mount_dir.to_string();
        let wim_file_arg = format!("/WimFile:{}", wim_path);
        let index_arg = format!("/Index:{}", index);
        let mount_dir_arg = format!("/MountDir:{}", mount_dir_str);
        let args: Vec<String> = vec![
            "/Mount-Wim".to_string(),
            wim_file_arg,
            index_arg,
            mount_dir_arg,
        ];
        self.runner.run_with_timeout(
            "dism",
            &args,
            RunOptions {
                // /Mount-Wim loads the WIM filter driver: elevated only.
                admin: true,
                ignore_error: false,
            },
            // Expanding a multi-gigabyte image: the long deadline, not the bookkeeping one.
            long_tool_timeout(),
        )?;

        self.mount_state = MountState {
            mounted: true,
            mount_dir: Some(mount_dir.to_string()),
            wim_path: Some(wim_path.to_string()),
            index: Some(index),
        };

        Ok(())
    }

    /// Unmount a WIM image
    pub fn unmount(&mut self, mount_dir: &str, commit: bool) -> Result<(), String> {
        let mount_dir_str = mount_dir.to_string();
        let mount_dir_arg = format!("/MountDir:{}", mount_dir_str);
        let commit_arg = if commit { "/Commit" } else { "/Discard" };
        let args: Vec<String> = vec![
            "/Unmount-Wim".to_string(),
            mount_dir_arg,
            commit_arg.to_string(),
        ];

        self.runner.run_with_timeout(
            "dism",
            &args,
            RunOptions {
                // /Unmount-Wim writes the mounted image back: elevated only.
                admin: true,
                ignore_error: false,
            },
            // The commit rewrites the whole image; a slow disk is expected here, a hang is not.
            long_tool_timeout(),
        )?;

        self.mount_state = MountState {
            mounted: false,
            mount_dir: None,
            wim_path: None,
            index: None,
        };

        Ok(())
    }

    /// Discard the mounted image when a build ends in failure.
    ///
    /// This is the only command in the engine allowed to ask Windows for an administrator child:
    /// `unmount` runs `/Unmount-Wim` with `admin: true`, which refuses to spawn when the process
    /// holds no token, and a refused discard leaves the image mounted on the user's disk until
    /// someone opens an elevated prompt. An elevated build takes the direct path (no prompt); an
    /// unelevated one gets one `Start-Process -Verb RunAs` attempt and nothing more. The window
    /// close and source-switch paths never come here.
    pub fn discard_after_failure(&mut self, mount_dir: &str) -> Result<(), String> {
        if !self.mount_state.mounted {
            return Ok(());
        }
        let args = vec![
            "/Unmount-Wim".to_string(),
            format!("/MountDir:{}", mount_dir),
            "/Discard".to_string(),
        ];
        if is_elevated() {
            self.runner.run_with_timeout(
                "dism",
                &args,
                RunOptions {
                    admin: true,
                    ignore_error: false,
                },
                long_tool_timeout(),
            )?;
        } else {
            self.runner
                .run_once_elevated_within("dism", &args, long_tool_timeout())?;
        }
        self.mount_state = MountState {
            mounted: false,
            mount_dir: None,
            wim_path: None,
            index: None,
        };
        Ok(())
    }

    /// Get current mount state
    pub fn get_state(&self) -> &MountState {
        &self.mount_state
    }

    /// Dismounts the one image this manager mounted, if it still has one, and forgets it.
    ///
    /// Named for what it does: it is not a cleanup of the machine. It used to run two machine-wide
    /// commands as a fallback - `dism /Cleanup-Mountpoints` (repairs mount points this process
    /// never created) and a blind `subst X: /D` (that drive may be the user's) - and both are
    /// gone, because residue that is not ours is not ours to clear. Every other leftover is undone
    /// by the journal, entry by entry.
    ///
    /// The unmount attempt's own error is returned, not swallowed: this used to drop it and always
    /// answer `Ok`, which told the caller the image was dismounted when it was not. The state is
    /// forgotten either way - what this manager mounted is only knowable once, and re-running it
    /// would aim a second discard at a directory whose ownership we can no longer claim.
    pub fn unmount_own_mount(&mut self) -> Result<(), String> {
        let unmounted = match self.mount_state.mount_dir.clone() {
            Some(mount_dir) => self.unmount(&mount_dir, false),
            None => Ok(()),
        };

        self.mount_state = MountState {
            mounted: false,
            mount_dir: None,
            wim_path: None,
            index: None,
        };

        unmounted
    }

    /// Export WIM image (optimization)
    pub fn export(&self, src_wim: &str, dest_wim: &str, index: u32) -> Result<(), String> {
        let index_str = index.to_string();
        let args1: Vec<String> = vec![
            "export".to_string(),
            src_wim.to_string(),
            index_str,
            dest_wim.to_string(),
        ];
        match self.runner.run_with_timeout(
            "wimlib-imagex",
            &args1,
            RunOptions {
                admin: false,
                ignore_error: false,
            },
            // Recompressing the whole image.
            long_tool_timeout(),
        ) {
            Ok(_) => Ok(()),
            Err(_) => {
                // Fallback to DISM
                let src_arg = format!("/SourceImageFile:{}", src_wim);
                let src_idx_arg = format!("/SourceIndex:{}", index);
                let dest_arg = format!("/DestinationImageFile:{}", dest_wim);
                let args2: Vec<String> =
                    vec!["/Export-Image".to_string(), src_arg, src_idx_arg, dest_arg];
                self.runner.run_with_timeout(
                    "dism",
                    &args2,
                    RunOptions {
                        admin: false,
                        ignore_error: false,
                    },
                    long_tool_timeout(),
                )?;
                Ok(())
            }
        }
    }
}
