// Five-locale message tables exported from the Vue frontend's i18n TS files.
// Each locale is embedded JSON; lookups use dotted paths ("wizard.planTitle")
// with optional `{name}` parameter substitution.
use serde_json::Value;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Locale {
    ZhCn,
    En,
    Ja,
    Ko,
    Ru,
}

impl Locale {
    pub const ALL: [Locale; 5] = [Locale::ZhCn, Locale::En, Locale::Ja, Locale::Ko, Locale::Ru];

    pub fn code(self) -> &'static str {
        match self {
            Locale::ZhCn => "zh-CN",
            Locale::En => "en",
            Locale::Ja => "ja",
            Locale::Ko => "ko",
            Locale::Ru => "ru",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            Locale::ZhCn => "简体中文",
            Locale::En => "English",
            Locale::Ja => "日本語",
            Locale::Ko => "한국어",
            Locale::Ru => "Русский",
        }
    }

    /// Parse a locale tag such as `zh-CN` or `ru`.
    pub fn from_code(code: &str) -> Option<Locale> {
        Locale::ALL.iter().copied().find(|l| l.code() == code)
    }

    /// Map a BCP-47 tag to a shipped table by its primary subtag alone, or `None`
    /// when that language is not shipped.
    pub fn from_tag(tag: &str) -> Option<Locale> {
        let primary = tag.split(['-', '_']).next().unwrap_or("");
        match primary.to_ascii_lowercase().as_str() {
            "zh" => Some(Locale::ZhCn),
            "en" => Some(Locale::En),
            "ja" => Some(Locale::Ja),
            "ko" => Some(Locale::Ko),
            "ru" => Some(Locale::Ru),
            _ => None,
        }
    }

    /// Map a BCP-47 tag to a table, matching only the primary subtag so that
    /// `zh-Hans-CN`, `zh-TW` and `ko-KR` all resolve. Unknown languages fall back to English.
    pub fn for_tag(tag: &str) -> Locale {
        Locale::from_tag(tag).unwrap_or(Locale::En)
    }

    /// First supported locale in an ordered preference list, e.g. the Windows
    /// display-language list. Unsupported tags are skipped, never allowed to mask a
    /// later supported one: `de-DE, ja-JP` resolves to Japanese, not English (M5).
    pub fn from_preferred(tags: &[String]) -> Option<Locale> {
        tags.iter().find_map(|tag| Locale::from_tag(tag))
    }

    /// Startup language, in SPEC 4.6 order: `BANAPE_LOCALE` env → the `locale` field of
    /// `config.json` (`pinned` here) → the OS UI language → English. Resolved once before
    /// the window opens so the first frame is already in the target language.
    pub fn resolve(pinned: Option<&str>) -> Locale {
        if let Ok(tag) = std::env::var("BANAPE_LOCALE")
            && !tag.is_empty()
        {
            return Locale::for_tag(&tag);
        }
        match pinned {
            Some(tag) if !tag.is_empty() => Locale::for_tag(tag),
            _ => Locale::system_ui(),
        }
    }

    /// OS UI language in Windows display-language order: the first *supported* entry of
    /// the user's preferred-UI-language list wins, then `GetUserDefaultUILanguage`, then
    /// English. `BANAPE_SYSTEM_LOCALE` overrides detection as one tag or a comma-separated
    /// preference list, so gates can pin one language or simulate "German first, Japanese
    /// second" (M5).
    pub fn system_ui() -> Locale {
        if let Ok(raw) = std::env::var("BANAPE_SYSTEM_LOCALE")
            && !raw.is_empty()
        {
            let tags: Vec<String> = raw.split(',').map(|s| s.trim().to_string()).collect();
            return Locale::from_preferred(&tags).unwrap_or(Locale::En);
        }
        if let Some(locale) = Locale::from_preferred(&ui_language_tags()) {
            return locale;
        }
        match ui_language_id() {
            Some(id) => Locale::for_ui_langid(id),
            None => Locale::En,
        }
    }

    /// Map a Win32 LANGID to a table by primary language id. SPEC 4.6 keeps a single
    /// simplified set, so `zh-TW` / `zh-HK` also resolve to `zh-CN`; anything unknown is English.
    pub fn for_ui_langid(id: u16) -> Locale {
        match id & 0x03ff {
            0x04 => Locale::ZhCn,
            0x11 => Locale::Ja,
            0x12 => Locale::Ko,
            0x19 => Locale::Ru,
            _ => Locale::En,
        }
    }

    fn table(self) -> &'static Value {
        static ZH: OnceLock<Value> = OnceLock::new();
        static EN: OnceLock<Value> = OnceLock::new();
        static JA: OnceLock<Value> = OnceLock::new();
        static KO: OnceLock<Value> = OnceLock::new();
        static RU: OnceLock<Value> = OnceLock::new();
        match self {
            Locale::ZhCn => ZH.get_or_init(|| parse(include_str!("../assets/i18n/zh-CN.json"))),
            Locale::En => EN.get_or_init(|| parse(include_str!("../assets/i18n/en.json"))),
            Locale::Ja => JA.get_or_init(|| parse(include_str!("../assets/i18n/ja.json"))),
            Locale::Ko => KO.get_or_init(|| parse(include_str!("../assets/i18n/ko.json"))),
            Locale::Ru => RU.get_or_init(|| parse(include_str!("../assets/i18n/ru.json"))),
        }
    }

    fn lookup(self, key: &str) -> Option<&'static str> {
        let mut node = self.table();
        for part in key.split('.') {
            node = match node {
                // Arrays are indexed with "0", "1", ... in dotted paths.
                Value::Array(items) => items.get(part.parse::<usize>().ok()?)?,
                other => other.get(part)?,
            };
        }
        node.as_str()
    }

    /// Translate a dotted key. Missing keys return the key itself so gaps are visible.
    pub fn tr(self, key: &str) -> String {
        match self.lookup(key) {
            Some(s) => s.to_string(),
            None => key.to_string(),
        }
    }

    /// Translate with `{name}` placeholders replaced in order.
    pub fn trf(self, key: &str, params: &[(&str, &str)]) -> String {
        let mut out = self.tr(key);
        for (name, value) in params {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        out
    }

    /// Component title. A locale that has not caught up falls back to the English name the
    /// catalogue carries, so a gap reads as a name rather than as a raw id.
    pub fn comp_name(self, id: &str) -> String {
        match self.lookup(&format!("components.{id}.name")) {
            Some(name) => name.to_string(),
            None => crate::data::COMPONENTS
                .iter()
                .find(|def| def.id == id)
                .map(|def| def.name)
                .unwrap_or(id)
                .to_string(),
        }
    }

    /// One-line component description, with the same fallback chain as `comp_name`.
    pub fn comp_desc(self, id: &str) -> String {
        match self.lookup(&format!("components.{id}.desc")) {
            Some(desc) => desc.to_string(),
            None => crate::data::COMPONENTS
                .iter()
                .find(|def| def.id == id)
                .map(|def| def.desc)
                .unwrap_or("")
                .to_string(),
        }
    }

    pub fn cat_name(self, key: &str) -> String {
        self.lookup(&format!("categories.{key}"))
            .unwrap_or(key)
            .to_string()
    }

    pub fn sub_name(self, key: &str) -> String {
        self.lookup(&format!("subcategories.{key}"))
            .unwrap_or(key)
            .to_string()
    }

    pub fn step_name(self, idx: usize) -> String {
        self.lookup(&format!("steps.{idx}.name"))
            .unwrap_or("")
            .to_string()
    }

    /// Caption for a build step in one of the three states (`pending` / `active` / `done`).
    /// Copy lives in `assets/build-steps-three-state.json` (SPEC section 8 item 2): the
    /// v14 table only had a single "in progress" sentence and showed it for every state.
    pub fn build_step_text(self, idx: usize, phase: StepsPhase) -> String {
        static ZH: OnceLock<Value> = OnceLock::new();
        static EN: OnceLock<Value> = OnceLock::new();
        static JA: OnceLock<Value> = OnceLock::new();
        static KO: OnceLock<Value> = OnceLock::new();
        static RU: OnceLock<Value> = OnceLock::new();
        let table: &'static Value = match self {
            Locale::ZhCn => {
                ZH.get_or_init(|| parse(include_str!("../assets/build-steps-three-state.json")))
            }
            Locale::En => {
                EN.get_or_init(|| parse(include_str!("../assets/build-steps-three-state.json")))
            }
            Locale::Ja => {
                JA.get_or_init(|| parse(include_str!("../assets/build-steps-three-state.json")))
            }
            Locale::Ko => {
                KO.get_or_init(|| parse(include_str!("../assets/build-steps-three-state.json")))
            }
            Locale::Ru => {
                RU.get_or_init(|| parse(include_str!("../assets/build-steps-three-state.json")))
            }
        };
        let field = match phase {
            StepsPhase::Pending => "pending",
            StepsPhase::Active => "active",
            StepsPhase::Done => "done",
        };
        table
            .get("locales")
            .and_then(|l| l.get(self.code()))
            .and_then(|l| l.get("steps"))
            .and_then(|s| s.get(idx))
            .and_then(|s| s.get(field))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    }
}

/// State of one cell in the eleven-step build grid.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StepsPhase {
    Pending,
    Active,
    Done,
}

fn parse(raw: &'static str) -> Value {
    serde_json::from_str(raw).expect("embedded i18n table must be valid JSON")
}

/// Tags of the user's preferred UI languages, most preferred first.
#[cfg(windows)]
fn ui_language_tags() -> Vec<String> {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

    let mut count: u32 = 0;
    let mut chars: u32 = 0;
    // First call only sizes the buffer.
    let sized = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            std::ptr::null_mut(),
            &mut chars,
        )
    };
    if sized == 0 || chars == 0 {
        return Vec::new();
    }
    let mut buffer = vec![0u16; chars as usize];
    let filled = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            buffer.as_mut_ptr(),
            &mut chars,
        )
    };
    if filled == 0 {
        return Vec::new();
    }
    // The list is NUL-separated and double-NUL-terminated.
    buffer
        .split(|&unit| unit == 0)
        .filter(|part| !part.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// No preference list off Windows; `Locale::for_tag` handles the POSIX tags instead.
#[cfg(not(windows))]
fn ui_language_tags() -> Vec<String> {
    Vec::new()
}

/// UI language id of the current user (a Win32 LANGID).
#[cfg(windows)]
fn ui_language_id() -> Option<u16> {
    use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
    let id = unsafe { GetUserDefaultUILanguage() };
    (id != 0).then_some(id)
}

/// No LANGID off Windows; `Locale::for_tag` handles the POSIX tags instead.
#[cfg(not(windows))]
fn ui_language_id() -> Option<u16> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// String leaves of an i18n table as `(dotted path, value)` pairs. Arrays expand element
    /// by element with numeric parts, the rule `Locale::lookup` resolves (`steps.0.name`), so
    /// an 11-step table contributes 22 leaves. Nothing here pins a count: totals are read
    /// from the copy, because a literal is only right until the next key is added.
    fn leaves(value: &Value, prefix: &str, out: &mut Vec<(String, String)>) {
        match value {
            Value::String(text) => out.push((prefix.to_string(), text.clone())),
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    let path = if prefix.is_empty() {
                        index.to_string()
                    } else {
                        format!("{prefix}.{index}")
                    };
                    leaves(item, &path, out);
                }
            }
            Value::Object(map) => {
                for (key, child) in map {
                    let path = if prefix.is_empty() {
                        key.clone()
                    } else {
                        format!("{prefix}.{key}")
                    };
                    leaves(child, &path, out);
                }
            }
            _ => {}
        }
    }

    fn all_leaves(locale: Locale) -> Vec<(String, String)> {
        let mut out = Vec::new();
        leaves(locale.table(), "", &mut out);
        out
    }

    /// `{name}` placeholders in order of appearance, each name once.
    fn placeholders(template: &str) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        let mut rest = template;
        while let Some(open) = rest.find('{') {
            let Some(close) = rest[open..].find('}') else {
                break;
            };
            let name = &rest[open + 1..open + close];
            if !name.is_empty() && !name.contains('{') && !names.iter().any(|n| n == name) {
                names.push(name.to_string());
            }
            rest = &rest[open + close + 1..];
        }
        names
    }

    // Premise: the leaf counter is given a table with a scalar, a two-element array and a
    // nested object.
    // Expected: 4 leaves; the array expands element by element and its path carries the
    // index (`b.1`). Counting an array as one leaf is what once turned 398 into 377.
    // On failure every per-locale total below is off by one leaf per step field.
    #[test]
    fn leaves_expand_arrays_element_by_element() {
        let table: Value =
            serde_json::from_str(r#"{"a": "x", "b": ["y", "z"], "c": {"d": "w"}}"#).unwrap();
        let mut out = Vec::new();
        leaves(&table, "", &mut out);
        assert_eq!(out.len(), 4);
        assert!(
            out.iter()
                .any(|(path, value)| path == "b.1" && value == "z")
        );
    }

    // Premise: the five locale tables are embedded from `app/assets/i18n/*.json`.
    // Expected: all five carry the same number of string leaves. The number is counted from
    // the copy, so adding a key needs no test edit and no literal can go stale.
    // On failure one locale is missing or carries an extra leaf (M4's shape), and a caller
    // that translates that key would print the raw dotted key in that language.
    #[test]
    fn every_locale_has_the_same_number_of_leaves() {
        let counts: Vec<(Locale, usize)> = Locale::ALL
            .iter()
            .map(|locale| (*locale, all_leaves(*locale).len()))
            .collect();
        let (first_locale, first_count) = counts[0];
        assert!(first_count > 0, "{first_locale:?} has no string leaves");
        for (locale, count) in &counts {
            assert_eq!(
                *count, first_count,
                "{locale:?}: {count} leaves, {first_locale:?}: {first_count}"
            );
        }
    }

    // Premise: every template carrying `{name}` placeholders, in every locale — one
    // placeholder (`{size}`), two (`{count}` / `{size}`, `wizard.buildPhase`'s `{current}` /
    // `{total}`), or three (`log.step`). A new template is covered the moment it lands.
    // Expected: `trf` fills every name it is given, the result holds no leftover brace, and
    // the placeholder names of a key are the same in all five locales.
    // On failure a screen would print `{current}` literally.
    #[test]
    fn every_placeholder_is_substituted_in_every_template() {
        let mut checked = 0usize;
        for (key, template) in all_leaves(Locale::En) {
            let mut expected = placeholders(&template);
            if expected.is_empty() {
                continue;
            }
            checked += 1;
            expected.sort();
            let values: Vec<(String, String)> = expected
                .iter()
                .map(|name| (name.clone(), format!("<{name}>")))
                .collect();
            for locale in Locale::ALL {
                let params: Vec<(&str, &str)> = values
                    .iter()
                    .map(|(name, value)| (name.as_str(), value.as_str()))
                    .collect();
                let text = locale.trf(&key, &params);
                assert!(
                    !text.contains('{') && !text.contains('}'),
                    "{locale:?} {key} left a brace: {text}"
                );
                for (name, value) in &values {
                    assert!(
                        text.contains(value.as_str()),
                        "{locale:?} {key} left {name} unfilled: {text}"
                    );
                }
                let mut here = placeholders(&locale.tr(&key));
                here.sort();
                assert_eq!(here, expected, "{locale:?} {key} placeholder names differ");
            }
        }
        assert!(checked > 0, "no template in en.json carries a placeholder");
    }

    #[test]
    fn ui_langid_maps_by_primary_language() {
        // zh-CN, zh-TW, zh-HK all collapse to the single simplified set (SPEC 4.6).
        assert_eq!(Locale::for_ui_langid(0x0804), Locale::ZhCn);
        assert_eq!(Locale::for_ui_langid(0x0404), Locale::ZhCn);
        assert_eq!(Locale::for_ui_langid(0x0c04), Locale::ZhCn);
        assert_eq!(Locale::for_ui_langid(0x0411), Locale::Ja);
        assert_eq!(Locale::for_ui_langid(0x0412), Locale::Ko);
        assert_eq!(Locale::for_ui_langid(0x0419), Locale::Ru);
        assert_eq!(Locale::for_ui_langid(0x0409), Locale::En);
        assert_eq!(Locale::for_ui_langid(0x0407), Locale::En);
    }

    #[test]
    fn system_tag_maps_by_primary_subtag() {
        assert_eq!(Locale::for_tag("zh-Hans-CN"), Locale::ZhCn);
        assert_eq!(Locale::for_tag("zh_TW"), Locale::ZhCn);
        assert_eq!(Locale::for_tag("ja-JP"), Locale::Ja);
        assert_eq!(Locale::for_tag("ko-KR"), Locale::Ko);
        assert_eq!(Locale::for_tag("ru-RU"), Locale::Ru);
        assert_eq!(Locale::for_tag("fr-FR"), Locale::En);
        assert_eq!(Locale::for_tag(""), Locale::En);
    }

    // Precondition: an ordered preference list whose first entry is a language the app
    // does not ship (for example German), followed by a shipped one.
    // Expected: the first *supported* entry wins; all-unsupported lists yield `None`.
    // Failure: a German-first machine falls back to English although its second preferred
    // language (Japanese) is shipped, which is M5.
    #[test]
    fn preferred_list_skips_unsupported_tags() {
        let tags = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            Locale::from_preferred(&tags(&["de-DE", "ja-JP", "zh-CN"])),
            Some(Locale::Ja)
        );
        assert_eq!(
            Locale::from_preferred(&tags(&["fr-FR", "ko-KR"])),
            Some(Locale::Ko)
        );
        assert_eq!(
            Locale::from_preferred(&tags(&["zh-Hans-CN", "en-US"])),
            Some(Locale::ZhCn)
        );
        assert_eq!(Locale::from_preferred(&tags(&["de-DE", "fr-FR"])), None);
        assert_eq!(Locale::from_preferred(&[]), None);
    }

    #[test]
    fn all_locales_load_and_translate() {
        for loc in Locale::ALL {
            assert!(!loc.tr("wizard.planTitle").is_empty(), "{:?}", loc);
            assert!(!loc.comp_name("cfg_build_catalog").is_empty());
            assert_ne!(loc.step_name(0), "");
            assert_eq!(loc.tr("definitely.missing.key"), "definitely.missing.key");
        }
    }

    /// Premise: every component row takes its title and description from `comp_name` / `comp_desc`.
    /// Expect: a catalogue id resolves to a name that is not the raw id in every shipped table, and
    /// an id nobody knows comes back unchanged (name) or empty (description) so the gap stays visible.
    /// Failure means a row shows `cfg_foo`, or a missing key silently borrows another component's copy.
    #[test]
    fn component_copy_falls_back_to_the_catalogue_then_to_the_id() {
        for loc in Locale::ALL {
            for def in crate::data::COMPONENTS {
                let name = loc.comp_name(def.id);
                assert!(!name.is_empty(), "{:?} {} has no title", loc, def.id);
                assert_ne!(name, def.id, "{:?} {} fell back to its id", loc, def.id);
                assert!(
                    !loc.comp_desc(def.id).is_empty(),
                    "{:?} {} has no description",
                    loc,
                    def.id
                );
            }
            assert_eq!(loc.comp_name("no_such_component"), "no_such_component");
            assert!(loc.comp_desc("no_such_component").is_empty());
        }
    }

    #[test]
    fn placeholders_are_substituted() {
        let s = Locale::ZhCn.trf("wizard.planMeta", &[("count", "30"), ("size", "630")]);
        assert!(s.contains("30") && s.contains("630"), "{s}");
    }

    // Precondition: the three-state table ships in `assets/` and every locale covers all eleven engine steps.
    // Expected: all three states carry copy and the running state never equals the finished one.
    // On failure the build grid would show an empty caption or keep "in progress" wording
    // after a step completed, which is the v14 defect this table replaces.
    #[test]
    fn build_step_copy_is_three_state() {
        for loc in Locale::ALL {
            for idx in 0..crate::theme::BUILD_STEPS {
                let pending = loc.build_step_text(idx, StepsPhase::Pending);
                let active = loc.build_step_text(idx, StepsPhase::Active);
                let done = loc.build_step_text(idx, StepsPhase::Done);
                assert!(!pending.is_empty(), "{:?} step {idx} pending", loc);
                assert!(!active.is_empty(), "{:?} step {idx} active", loc);
                assert!(!done.is_empty(), "{:?} step {idx} done", loc);
                assert_ne!(pending, done, "{:?} step {idx}", loc);
                assert_ne!(active, done, "{:?} step {idx}", loc);
            }
        }
        // Simplified Chinese: finished steps must not keep the progressive wording.
        for idx in 0..crate::theme::BUILD_STEPS {
            let done = Locale::ZhCn.build_step_text(idx, StepsPhase::Done);
            assert!(!done.contains("正在"), "step {idx}: {done}");
        }
    }
}
