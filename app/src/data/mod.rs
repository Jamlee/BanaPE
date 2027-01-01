pub mod glyph_outline;
pub mod icons;
// Static catalog, presets and grouping rules ported from the Vue app.
pub mod catalog;

pub use catalog::{COMPONENT_COUNT, COMPONENTS, features_for};

pub struct CategoryDef {
    pub key: &'static str,
    /// Icon name in assets/icons.json; stroked path, never a text glyph.
    pub icon: &'static str,
}

/// Nine top-level branches in tree order.
pub const CATEGORIES: &[CategoryDef] = &[
    CategoryDef {
        key: "configures",
        icon: "sliders",
    },
    CategoryDef {
        key: "adk_ocs",
        icon: "box",
    },
    CategoryDef {
        key: "components_shell",
        icon: "monitor",
    },
    CategoryDef {
        key: "components_network",
        icon: "globe",
    },
    CategoryDef {
        key: "components_audio",
        icon: "speaker",
    },
    CategoryDef {
        key: "components_system",
        icon: "cpu",
    },
    CategoryDef {
        key: "drivers",
        icon: "wrench",
    },
    CategoryDef {
        key: "apps",
        icon: "grid",
    },
    CategoryDef {
        key: "pematerial",
        icon: "book",
    },
];

pub const SUBGROUP_ORDER: &[&str] = &["core", "ime", "accessories", "runtime", "uwp"];

/// Second-level folder of the system category (WimBuilder2 splits it into five).
pub fn subgroup_of(category: &str, id: &str) -> Option<&'static str> {
    if category != "components_system" {
        return None;
    }
    for key in ["ime", "accessories", "runtime", "uwp"] {
        let prefix = match key {
            "ime" => "ime_",
            "accessories" => "acc_",
            "runtime" => "rt_",
            "uwp" => "uwp_",
            _ => unreachable!(),
        };
        if id.starts_with(prefix) {
            return Some(key);
        }
    }
    Some("core")
}

pub fn category_icon(key: &str) -> &'static str {
    CATEGORIES
        .iter()
        .find(|c| c.key == key)
        .map(|c| c.icon)
        .unwrap_or("grid")
}

pub fn wim_source(category: &'static str) -> &'static str {
    match category {
        "configures" => "00-Configures",
        "adk_ocs" => "01-ADK_OCs",
        "components_shell" => "01-Components\\00-Shell",
        "components_network" => "01-Components\\02-Network",
        "components_audio" => "01-Components\\03-Audio",
        "components_system" => "01-Components (MMC/DWM/IME/Accessories/Runtime/UWP)",
        "drivers" => "03-Drivers",
        "apps" => "02-Apps",
        "pematerial" => "02-PEMaterial",
        _ => "01-Components",
    }
}

pub const LEAN_IDS: &[&str] = &[
    "cfg_loader_network",
    "cfg_account_admin",
    "adk_settings",
    "adk_fonts",
    "adk_network",
    "adk_powershell",
    "shell_explorer",
    "shell_settings",
    "network_full",
    "patch_drvinst",
    "audio_core",
    "dwm",
    "ime_zhcn",
    "mmc",
    "msi",
    "syswow64_basic",
    "vcruntime",
    "acc_notepad",
    "acc_regedit",
    "drv_system",
    "app_7zip",
    "build_iso",
];

pub const LEAN_HIGHLIGHTS: &[&str] = &["shell_explorer", "network_full", "mmc", "app_7zip"];
pub const DAILY_HIGHLIGHTS: &[&str] = &[
    "shell_explorer",
    "network_full",
    "audio_core",
    "ime_zhcn",
    "app_7zip",
    "app_penetwork",
];
pub const FULL_HIGHLIGHTS: &[&str] = &[
    "remote_desktop",
    "devices_bluetooth",
    "mat_dismpp",
    "mat_potplayer",
    "app_chrome",
    "rt_directx",
];

pub const FULL_EXTRAS: &[&str] = &[
    "cfg_build_catalog",
    "cfg_system_fbwf",
    "cfg_customization_theme",
    "adk_setup",
    "shell_startmenu_classic",
    "rndis",
    "media_player",
    "bitlocker",
    "devices_bluetooth",
    "devices_camera",
    "devices_printer",
    "ime_zhtw",
    "ime_ja",
    "ime_ko",
    "mtp_support",
    "netfx",
    "remote_desktop",
    "search",
    "acc_mspaint",
    "acc_snippingtool",
    "acc_winphoto",
    "acc_accessibility",
    "rt_directx",
    "uwp_taskbar",
    "uwp_startmenu",
    "uwp_settings",
    "uwp_ime",
    "uwp_appxapps",
    "app_explorerpp",
    "app_imdisk",
    "app_hotswap",
    "app_yong_ime",
    "app_chrome",
    "mat_office2007",
    "mat_potplayer",
    "mat_dismpp",
    "mat_everything",
    "mat_sumatrapdf",
    "mat_winntsetup",
    "mat_mpcbe",
    "mat_libreoffice",
];

/// Rough per-component footprint, used only for the "estimated size" readout.
pub const MB_PER_COMPONENT: usize = 21;

pub struct PresetDef {
    pub id: &'static str,
    pub name_key: &'static str,
    pub desc_key: &'static str,
    /// Icon name in assets/icons.json; stroked path, never a text glyph.
    pub icon: &'static str,
    pub recommended: bool,
    pub ids: Vec<&'static str>,
    pub highlights: &'static [&'static str],
}

pub fn presets() -> Vec<PresetDef> {
    let daily: Vec<&'static str> = COMPONENTS
        .iter()
        .filter(|c| c.enabled_by_default)
        .map(|c| c.id)
        .collect();
    let mut full: Vec<&'static str> = daily.clone();
    for id in FULL_EXTRAS {
        if !full.contains(id) {
            full.push(id);
        }
    }
    vec![
        PresetDef {
            id: "lean",
            name_key: "wizard.plan_lean",
            desc_key: "wizard.plan_leanDesc",
            icon: "scissors",
            recommended: false,
            ids: LEAN_IDS.to_vec(),
            highlights: LEAN_HIGHLIGHTS,
        },
        PresetDef {
            id: "daily",
            name_key: "wizard.plan_daily",
            desc_key: "wizard.plan_dailyDesc",
            icon: "sparkle",
            recommended: true,
            ids: daily,
            highlights: DAILY_HIGHLIGHTS,
        },
        PresetDef {
            id: "full",
            name_key: "wizard.plan_full",
            desc_key: "wizard.plan_fullDesc",
            icon: "box",
            recommended: false,
            ids: full,
            highlights: FULL_HIGHLIGHTS,
        },
    ]
}

#[cfg(test)]
mod preset_contract_tests {
    // The catalog defaults and the recommended plan must be one set: a fresh profile has to
    // land on "daily" instead of "custom" or the lean row.
    use super::*;
    use std::collections::HashSet;

    fn ids_of(id: &str) -> HashSet<&'static str> {
        presets()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("preset {id} must exist"))
            .ids
            .into_iter()
            .collect()
    }

    #[test]
    fn catalog_defaults_equal_the_daily_preset() {
        let defaults: HashSet<&'static str> = COMPONENTS
            .iter()
            .filter(|c| c.enabled_by_default)
            .map(|c| c.id)
            .collect();
        assert_eq!(defaults, ids_of("daily"));
    }

    #[test]
    fn presets_are_strictly_nested() {
        let lean = ids_of("lean");
        let daily = ids_of("daily");
        let full = ids_of("full");
        assert!(lean.is_subset(&daily), "lean must be a subset of daily");
        assert!(daily.is_subset(&full), "daily must be a subset of full");
        assert_eq!((lean.len(), daily.len(), full.len()), (22, 30, 71));
    }
}
