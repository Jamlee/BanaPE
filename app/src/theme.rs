// BanaPE GPUI theme table — Cobalt Porcelain v14.
// Extracted from the v14 stylesheet (the 53 `:root` tokens are verbatim; breakpoints, spacing,
// type roles and motion are read from the same sheet). The v14 sheet lives in
// `../ui-flow-v14.html`; the Vue app it came from is retired, so treat this file as the
// surviving copy of those values. This file is the only colour and
// type source for the GPUI shell. English comments only; do not round or retune without a design change.
// `Rgba` field names follow gpui 0.3.x (`pub struct Rgba { r, g, b, a }`); pin the crate version.
//
// The table is the complete token set of the design, not a list of what today's screens happen to
// consume, so dead-code analysis does not apply here: a token becomes live when a screen takes its
// value, and the design drops it when it publishes a shorter set.
#![allow(dead_code)]

use gpui::{BoxShadow, Div, Hsla, Rgba, Stateful, Styled, px};

/// Build an opaque colour from 0xRRGGBB.
pub const fn rgb(hex: u32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

/// Build a colour from 0xRRGGBB and an alpha in 0..=1.
pub const fn rgba(hex: u32, a: f32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a,
    }
}

// Surfaces — warm bone paper and white porcelain cards
pub const BG: Rgba = rgb(0xf1eee9);
pub const BG_RAIL: Rgba = rgb(0xfaf8f4);
pub const SURFACE: Rgba = rgb(0xffffff);
/// Empty drop card only (`baseline:A01`); every other card stays `SURFACE`. The
/// gate allows exactly one consumer, a second one fails "drop surface guard".
pub const SURFACE_DROP: Rgba = rgb(0xfcfbf8);
pub const SURFACE_2: Rgba = rgb(0xf6f3ee);
pub const SURFACE_3: Rgba = rgb(0xefebe4);
pub const FIELD: Rgba = rgb(0xffffff);
pub const FIELD_HOVER: Rgba = rgb(0xfffefc);
pub const FIELD_INSET: Rgba = rgb(0xf8f6f1);

// Lines — warm umber hairlines rather than neutral grey
pub const LINE: Rgba = rgba(0x2f2414, 0.09);
pub const LINE_SOFT: Rgba = rgba(0x2f2414, 0.06);
pub const LINE_STRONG: Rgba = rgba(0x2f2414, 0.15);
pub const LINE_INPUT: Rgba = rgb(0xdad3c7);
pub const LINE_INPUT_HOVER: Rgba = rgb(0xbeb5a5);

// Text — warm ink
pub const TEXT: Rgba = rgb(0x1e1b16);
pub const TEXT_2: Rgba = rgb(0x5a5449);
pub const TEXT_MUTED: Rgba = rgb(0x6e685c);
pub const ON_ACCENT: Rgba = rgb(0xffffff);
/// White at 16 %: the selected plan row's tag and icon-tile wash (`.plan.selected .tag`,
/// `.plan.selected .plan-chip`).
pub const ON_ACCENT_16: Rgba = rgba(0xffffff, 0.16);
/// White at 82 %: `.plan.selected .plan-desc{color:rgba(255,255,255,.82)}` (`a05-plans.html:115`).
pub const ON_ACCENT_82: Rgba = rgba(0xffffff, 0.82);

// Accent — cobalt, the one coloured voice
pub const ACCENT: Rgba = rgb(0x2350c8);
pub const ACCENT_STRONG: Rgba = rgb(0x1b43ac);
pub const ACCENT_DEEP: Rgba = rgb(0x16388f);
pub const ACCENT_SOFT: Rgba = rgb(0xeef2fd);
pub const ACCENT_SOFT_BORDER: Rgba = rgb(0xc3cff5);
pub const ACCENT_TINT: Rgba = rgba(0x2350c8, 0.06); // unused in v14 CSS
pub const ACCENT_RING: Rgba = rgba(0x2350c8, 0.2);
pub const NAV_CURRENT_HINT: Rgba = rgb(0xdbe4fb);
pub const CHAPTER_INK: Rgba = rgb(0xc7b49b);

// Status
pub const SUCCESS: Rgba = rgb(0x1c7a52);
pub const SUCCESS_TEXT: Rgba = rgb(0x187a50);
pub const SUCCESS_BG: Rgba = rgb(0xe8f4ed);
pub const SUCCESS_BORDER: Rgba = rgb(0xb8e0cc);
pub const ERROR: Rgba = rgb(0xc0392b);
pub const ERROR_TEXT: Rgba = rgb(0xb42318);
pub const ERROR_BG: Rgba = rgb(0xfdedea);
pub const ERROR_BORDER: Rgba = rgb(0xf3c6c0);

// Caption controls — Fluent full-bleed backplates in warm porcelain
pub const CAPTION_HOVER: Rgba = rgb(0xece7de);
pub const CAPTION_PRESS: Rgba = rgb(0xe0d8cc);
pub const CAPTION_CLOSE_HOVER: Rgba = rgb(0xc42b1c);
pub const CAPTION_CLOSE_PRESS: Rgba = rgb(0xa42216);

// Shape
pub const RADIUS_SM: f32 = 10.0;
pub const RADIUS: f32 = 16.0;
/// `.card` corner radius: 14 on all nine card shells (`a12`/`a13`/`a14`/`b05`/`c21`-`c25`,
/// `.card{...border-radius:14px;...overflow:hidden}`). `RADIUS` (16) stays the plan row's.
pub const CARD_RADIUS: f32 = 14.0;
/// Small square chips: notice icon, plan tag, tree twisty.
pub const RADIUS_CHIP: f32 = 7.0;
/// Rows in lists: tree rows and language popup rows.
pub const RADIUS_ROW: f32 = 8.0;
/// Brand mark tile, icon tiles, small buttons.
pub const RADIUS_MARK: f32 = 9.0;
/// Rail entries (current step keeps square left corners) and compact plan rows.
pub const RADIUS_NAV: f32 = 14.0;
/// 12 px boxes that sit inside a card: `.adv` (`a03-source.html:110`) and `.kv`
/// (`a03-source.html:105`). No other radius token is 12; `NAV_STEP_RADIUS_NARROW` shares the number
/// but names the narrow rail slab, not a card.
pub const RADIUS_INSET: f32 = 12.0;
// v14 geometry: control corner radius (inputs, buttons) 10 px, input row height 38 px.
// Renamed from BUTTON_H on 2027-01-01: the 38 px box is the input / secondary-button / select row
// (`.inp`, `.sbtn`, `.sel`, `.row-group`), never the primary button. The name now says what it is;
// no value changed. The five hardcoded 38s in `view.rs` now read this constant.
pub const INPUT_H: f32 = 38.0;
/// Narrow-tier input row (`b05-settings.html:188`): `.inp{…height:32px;font-size:12px}` against the
/// wide tier's 38 px / 13 px at `:114`.
pub const INPUT_H_NARROW: f32 = 32.0;
/// Tree-page search box: `.search{…height:40px;…font-size:12.5px}` is byte-identical in
/// `a07-tree.html:124` and `b02-tree.html:124`, so one value serves both tiers — no `_NARROW` twin.
pub const SEARCH_H: f32 = 40.0;
/// Select row (`.sel`, 38 px in `a12-settings.html:127`, `a13-test.html:127`, `b05-settings.html:127`;
/// `b05`'s narrow block never touches `.sel`). Same number as `INPUT_H`, different box: the input row
/// and the select keep separate names.
pub const SELECT_H: f32 = 38.0;
/// Primary button height, 44 px. `.btn` writes 44px in every shell; the app draws `primary_btn` at
/// 44 too (`view.rs:213`). Added on 2027-01-01 so 44 stops being a bare literal on both sides. The
/// empty-log 44 px square (`view.rs:3560`) is unrelated and keeps its own literal. Want to change
/// 44 or 38? Read the shells first: every `.btn` box is 44 and every `.inp` box is 38.
pub const BUTTON_H: f32 = 44.0;
/// The advanced-options row: `.adv{display:flex;align-items:center;gap:10px;height:48px;padding:0 16px}`
/// (`a03-source.html:110`). The shell draws this card as one row only; the app's expandable body is
/// product-only, so the fixed height governs the row, not the whole card.
pub const ADV_H: f32 = 48.0;
/// Secondary button (`.sbtn`): 38 px, `a12-settings.html:116`; same number as `INPUT_H`, different
/// box. Wide shells only: the old 32 px small variant is not this constant (ledger 248, `goSettings`).
pub const SECONDARY_BTN_H: f32 = 38.0;

// Motion
/// `cubic-bezier(0.2, 0, 0, 1)`; gpui animations take a duration plus an easing curve.
pub const EASE: [f32; 4] = [0.2, 0.0, 0.0, 1.0];
pub const DUR_FAST: u64 = 120; // ms, hover / colour swaps
pub const DUR_BASE: u64 = 150; // ms, default transitions
pub const DUR_SLOW: u64 = 180; // ms, transform / shadow

// Fonts
/// Families shipped inside the binary; see `SPEC.md` section 3 for the subset plan.
/// Locale `ko` switches the two CJK families to the KR companions below (SC fonts have no Hangul).
pub const FONT_SERIF: &str = "Noto Serif SC"; // headings, plan names, chapter numerals, dial figures, wordmark
pub const FONT_SANS: &str = "Noto Sans SC"; // CJK body text (fallback for Segoe UI Variable Text)
pub const FONT_SERIF_KO: &str = "Noto Serif KR"; // ko locale serif role
pub const FONT_SANS_KO: &str = "Noto Sans KR"; // ko locale body and labels
pub const FONT_MONO: &str = "Cascadia Mono"; // paths, logs, counts; falls back to Consolas
/// CSS fallback stacks, in order, for Font::fallbacks (non-ko locales).
pub const FONT_SERIF_FALLBACKS: &[&str] = &["Georgia", "Times New Roman"];
pub const FONT_SANS_FALLBACKS: &[&str] =
    &["Segoe UI Variable Text", "Segoe UI", "Microsoft YaHei UI"];
/// Mono never carries CJK; engine logs are Simplified Chinese, so they fall through to the sans family.
pub const FONT_MONO_FALLBACKS: &[&str] = &["Consolas", FONT_SANS];
/// `ko` stacks keep KR first and SC second: the KR subset lacks 87 Simplified Han characters
/// that still appear in engine logs and patch text.
pub const FONT_SERIF_FALLBACKS_KO: &[&str] = &[FONT_SERIF, "Georgia", "Times New Roman"];
pub const FONT_SANS_FALLBACKS_KO: &[&str] = &[
    FONT_SANS,
    "Segoe UI Variable Text",
    "Segoe UI",
    "Microsoft YaHei UI",
];
pub const FONT_MONO_FALLBACKS_KO: &[&str] = &["Consolas", FONT_SANS_KO, FONT_SANS];

// Latin lives in the system Segoe families; `--font-sans` / `--font-display` in the v14
// stylesheet put Segoe first and the Noto subset behind it, so Latin runs on Segoe metrics
// and CJK falls through per locale. `FONT_SANS` / `FONT_SERIF` above stay the CJK-only names.
/// Latin body and label family (system font, not shipped).
pub const FONT_TEXT: &str = "Segoe UI Variable Text";
/// Latin display family for `Family::Display` roles (keyboard-caption and tree labels).
pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";
pub const FONT_TEXT_FALLBACKS: &[&str] = &[
    "Segoe UI",
    FONT_SANS,
    "Microsoft YaHei UI",
    "Microsoft YaHei",
];
pub const FONT_DISPLAY_FALLBACKS: &[&str] = &[
    "Segoe UI",
    FONT_SANS,
    "Microsoft YaHei UI",
    "Microsoft YaHei",
];
pub const FONT_TEXT_FALLBACKS_KO: &[&str] =
    &["Segoe UI", FONT_SANS_KO, FONT_SANS, "Microsoft YaHei UI"];
pub const FONT_DISPLAY_FALLBACKS_KO: &[&str] =
    &["Segoe UI", FONT_SANS_KO, FONT_SANS, "Microsoft YaHei UI"];

pub fn text_family() -> &'static str {
    FONT_TEXT
}
pub fn display_family() -> &'static str {
    FONT_DISPLAY
}
pub fn text_fallbacks(locale: &str) -> &'static [&'static str] {
    if locale == "ko" {
        FONT_TEXT_FALLBACKS_KO
    } else {
        FONT_TEXT_FALLBACKS
    }
}
pub fn display_fallbacks(locale: &str) -> &'static [&'static str] {
    if locale == "ko" {
        FONT_DISPLAY_FALLBACKS_KO
    } else {
        FONT_DISPLAY_FALLBACKS
    }
}

pub fn serif_family(locale: &str) -> &'static str {
    if locale == "ko" {
        FONT_SERIF_KO
    } else {
        FONT_SERIF
    }
}
pub fn sans_family(locale: &str) -> &'static str {
    if locale == "ko" {
        FONT_SANS_KO
    } else {
        FONT_SANS
    }
}
pub fn serif_fallbacks(locale: &str) -> &'static [&'static str] {
    if locale == "ko" {
        FONT_SERIF_FALLBACKS_KO
    } else {
        FONT_SERIF_FALLBACKS
    }
}
pub fn sans_fallbacks(locale: &str) -> &'static [&'static str] {
    if locale == "ko" {
        FONT_SANS_FALLBACKS_KO
    } else {
        FONT_SANS_FALLBACKS
    }
}
pub fn mono_fallbacks(locale: &str) -> &'static [&'static str] {
    if locale == "ko" {
        FONT_MONO_FALLBACKS_KO
    } else {
        FONT_MONO_FALLBACKS
    }
}

/// Resolve a `Family` to the family name and fallback stack for a locale.
/// `Serif` / `Sans` are locale-sensitive (KR first for `ko`); `Display` / `Mono` are not.
impl Family {
    pub fn name(self, locale: &str) -> &'static str {
        match self {
            Family::Serif => serif_family(locale),
            Family::Sans => text_family(),
            Family::Display => display_family(),
            Family::Mono => FONT_MONO,
        }
    }

    pub fn fallbacks(self, locale: &str) -> &'static [&'static str] {
        match self {
            Family::Serif => serif_fallbacks(locale),
            Family::Sans => text_fallbacks(locale),
            Family::Display => display_fallbacks(locale),
            Family::Mono => mono_fallbacks(locale),
        }
    }
}

// Shadows (CSS multi-layer box-shadow; each layer maps to one gpui `BoxShadow`)
pub struct ShadowLayer {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Rgba,
    pub inset: bool,
}

impl ShadowLayer {
    /// One CSS layer as the gpui primitive. The token colour is `Rgba`; the renderer takes
    /// `Hsla`, so the colour crosses here instead of at every call site.
    ///
    /// `blur` is halved on the way across. CSS reads the third length as a blur radius whose
    /// standard deviation is half of it; gpui hands `blur_radius` straight to the shader as
    /// sigma (`gpui_renderer_d3d11-0.3.0/src/shaders.hlsl:977`, then `s = sigma * sqrt(2)`
    /// inside `prepare_blurred_rounded_rect`). Passing the CSS number unchanged doubles the
    /// blur: the dock grew a 48 px warm haze above the tray that the v14 baseline does not
    /// have, and its downward shadow fell from `R-B 12` to `R-B 11`.
    pub fn to_box_shadow(&self) -> BoxShadow {
        let color: Hsla = self.color.into();
        let shadow = BoxShadow::new(px(self.x), px(self.y), color)
            .blur_radius(px(self.blur / 2.0))
            .spread_radius(px(self.spread));
        if self.inset { shadow.inset() } else { shadow }
    }
}

/// gpui's own `shadow_sm` / `shadow_lg` presets are neutral black spread in every direction,
/// which greys warm paper. Elements take their shadow from the token table instead.
pub fn box_shadows(layers: &[ShadowLayer]) -> Vec<BoxShadow> {
    layers.iter().map(ShadowLayer::to_box_shadow).collect()
}

/// `--shadow-dock` (1 use in v14 CSS)
pub const SHADOW_DOCK: &[ShadowLayer] = &[
    ShadowLayer {
        x: 0.0,
        y: 1.0,
        blur: 2.0,
        spread: 0.0,
        color: rgba(0x3c2d19, 0.06),
        inset: false,
    },
    ShadowLayer {
        x: 0.0,
        y: 18.0,
        blur: 36.0,
        spread: -20.0,
        color: rgba(0x3c2d19, 0.3),
        inset: false,
    },
];

/// `--shadow-card` (2 uses in v14 CSS)
pub const SHADOW_CARD: &[ShadowLayer] = &[
    ShadowLayer {
        x: 0.0,
        y: 1.0,
        blur: 2.0,
        spread: 0.0,
        color: rgba(0x3c2d19, 0.05),
        inset: false,
    },
    ShadowLayer {
        x: 0.0,
        y: 10.0,
        blur: 24.0,
        spread: -14.0,
        color: rgba(0x3c2d19, 0.16),
        inset: false,
    },
];

/// `--shadow-raise` — six shells define it and no other shell does: `a05-plans.html:11`
/// and `c01`–`c05:11` all read
/// `0 10px 22px -12px rgba(35,80,200,.55), 0 1px 2px rgba(22,49,130,.28)`, a cobalt double
/// shadow. The warm pair this token used to carry came from the v14 CSS and has no shell
/// behind it; the shell is the reference (decision 305).
pub const SHADOW_RAISE: &[ShadowLayer] = &[
    ShadowLayer {
        x: 0.0,
        y: 10.0,
        blur: 22.0,
        spread: -12.0,
        color: rgba(0x2350c8, 0.55),
        inset: false,
    },
    ShadowLayer {
        x: 0.0,
        y: 1.0,
        blur: 2.0,
        spread: 0.0,
        color: rgba(0x163182, 0.28),
        inset: false,
    },
];

/// `--shadow-btn` (1 use in v14 CSS)
pub const SHADOW_BTN: &[ShadowLayer] = &[
    ShadowLayer {
        x: 0.0,
        y: 1.0,
        blur: 2.0,
        spread: 0.0,
        color: rgba(0x163182, 0.3),
        inset: false,
    },
    ShadowLayer {
        x: 0.0,
        y: 6.0,
        blur: 14.0,
        spread: -8.0,
        color: rgba(0x2350c8, 0.5),
        inset: false,
    },
    ShadowLayer {
        x: 0.0,
        y: 1.0,
        blur: 0.0,
        spread: 0.0,
        color: rgba(0xffffff, 0.18),
        inset: true,
    },
];

// ============================================================================
// GPUI theme table (beyond the CSS custom properties): breakpoints, spacing,
// typography roles, motion. Everything below is read verbatim from the v14
// stylesheet; `SPEC.md` explains how each entry maps to gpui calls.
// ============================================================================

// ----- Breakpoints (logical px, inclusive: width <= value takes that tier) --
// CSS: `@media (max-width: 1040px)` and `@media (max-width: 920px)`.
pub const BREAKPOINT_COMPACT: f32 = 1040.0;
pub const BREAKPOINT_NARROW: f32 = 920.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Breakpoint {
    Wide,
    Compact,
    Narrow,
}

impl Breakpoint {
    pub fn for_width(width: f32) -> Self {
        if width <= BREAKPOINT_NARROW {
            Self::Narrow
        } else if width <= BREAKPOINT_COMPACT {
            Self::Compact
        } else {
            Self::Wide
        }
    }
}

/// Whether the centered chapter folio is shown on this tier.
///
/// The 921 px evidence frame leaves at least 104 px between the folio and both flanking
/// clusters in ru and ja, so Compact keeps the folio at every width; only Narrow hides it.
pub fn spread_folio_visible(bp: Breakpoint) -> bool {
    bp != Breakpoint::Narrow
}

// ----- Window metrics (logical px) -------------------------------------------
// SPEC.md section 1: default 1100x720, minimum 800x550, frameless with a self-drawn
// caption. Caption tiles are 46 wide (42 on the Narrow tier) and fill the bar height.
pub const WINDOW_W: f32 = 1100.0;
pub const WINDOW_H: f32 = 720.0;
pub const WINDOW_MIN_W: f32 = 800.0;
pub const WINDOW_MIN_H: f32 = 550.0;
/// Caption bar height, including its 1 px bottom line.
pub const CAPTION_H: f32 = 48.0;
pub const CAPTION_BTN_W: f32 = 46.0;
pub const CAPTION_BTN_W_NARROW: f32 = 42.0;

// ----- Shell metrics (px) ----------------------------------------------------
// The rail and the command tray form the two edges of the bottom-left seam; their
// widths and insets are the only numbers that keep that seam closed, so they live
// here instead of in the view. Rule: the rail is a full-height column and the tray
// is docked inside the workspace, left edge at `nav_width + cmd_inset`.
pub const NAV_W: f32 = 92.0;
pub const NAV_W_COMPACT: f32 = 88.0;
pub const NAV_W_NARROW: f32 = 76.0;
pub const NAV_PAD_BOTTOM: f32 = 14.0; // equals CMD_BOTTOM: footer links and tray share one baseline
pub const CMD_H: f32 = 64.0;
pub const CMD_H_NARROW: f32 = 60.0;
pub const CMD_INSET: f32 = 16.0; // tray inset from the rail and from the right window edge
pub const CMD_INSET_NARROW: f32 = 10.0;
pub const CMD_BOTTOM: f32 = 14.0;
pub const CMD_BOTTOM_NARROW: f32 = 10.0;
pub const CMD_RADIUS: f32 = 18.0;
pub const CMD_RADIUS_NARROW: f32 = 16.0;

pub fn nav_width(bp: Breakpoint) -> f32 {
    match bp {
        Breakpoint::Wide => NAV_W,
        Breakpoint::Compact => NAV_W_COMPACT,
        Breakpoint::Narrow => NAV_W_NARROW,
    }
}

pub fn cmd_height(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        CMD_H_NARROW
    } else {
        CMD_H
    }
}

pub fn cmd_inset(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        CMD_INSET_NARROW
    } else {
        CMD_INSET
    }
}

pub fn cmd_bottom(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        CMD_BOTTOM_NARROW
    } else {
        CMD_BOTTOM
    }
}

pub fn cmd_radius(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        CMD_RADIUS_NARROW
    } else {
        CMD_RADIUS
    }
}

// ----- Rail step mark (px) ----------------------------------------------------
// v14 overrides `.nav-step-index` on the 92 px icon rail into a bare numeral:
// `border: 0; border-radius: 0; background: transparent; font-size: 25px`. There is
// no chip and no ring on the rail; the numeral itself is the mark.
pub const NAV_STEP_NO_BOX: f32 = 34.0;
pub const NAV_STEP_DONE_ICON: f32 = 16.0;
pub const NAV_STEP_MIN_H: f32 = 74.0;
pub const NAV_STEP_MIN_H_NARROW: f32 = 62.0;
pub const NAV_STEP_RADIUS: f32 = 14.0;
pub const NAV_STEP_RADIUS_NARROW: f32 = 12.0;
/// The current step keeps v14's right bleed so the slab ends on the rail hairline.
pub const NAV_STEP_BLEED: f32 = 8.0;
pub const NAV_STEP_BLEED_NARROW: f32 = 6.0;
pub const NAV_STEP_GAP: f32 = 2.0;
pub const NAV_STEP_GAP_NARROW: f32 = 1.0;
/// Left inset of the step content inside the slab: `.rail-step{padding-left:18px}`, 14 px at Narrow
/// (`b04-building.html:165`).
pub const NAV_STEP_PAD_LEFT: f32 = 18.0;
pub const NAV_STEP_PAD_LEFT_NARROW: f32 = 14.0;
/// The rail's own horizontal padding: `padding:16px 8px 14px` (`a13-test.html:48`) and
/// `14px 6px 10px` where `b01`–`b05` override it (`b01-empty.html:104`). `.rail` is
/// `align-items:stretch`, so all three children (head, steps, footer) take this inset once; the head
/// adds its own 8 / 6 on top of it (`NAV_HEAD_PAD_X`). Renamed from `NAV_STEPS_PAD_X` on 2027-01-02:
/// the 8 never changed, the name did, because three children read it now and one of them is not a
/// step. Grep for the old name to find the ledger lines that still say it.
pub const NAV_RAIL_PAD_X: f32 = 8.0;
pub const NAV_RAIL_PAD_X_NARROW: f32 = 6.0;
/// Left accent bar of the current step (SPEC 8.1).
pub const NAV_CURRENT_BAR: f32 = 3.0;

pub fn nav_step_min_h(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        NAV_STEP_MIN_H_NARROW
    } else {
        NAV_STEP_MIN_H
    }
}

pub fn nav_step_radius(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        NAV_STEP_RADIUS_NARROW
    } else {
        NAV_STEP_RADIUS
    }
}

pub fn nav_step_bleed(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        NAV_STEP_BLEED_NARROW
    } else {
        NAV_STEP_BLEED
    }
}

pub fn nav_step_gap(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        NAV_STEP_GAP_NARROW
    } else {
        NAV_STEP_GAP
    }
}

pub fn nav_step_pad_left(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        NAV_STEP_PAD_LEFT_NARROW
    } else {
        NAV_STEP_PAD_LEFT
    }
}

// ----- Rail head, step ink and footer entries (px) ----------------------------
// `.rail-head` stacks its own padding on the rail's: `padding:0 8px 12px` with 10 px mono type
// (`a13-test.html:49`), and `0 6px 8px` with 9 px type where `b01`–`b05` override it
// (`b01-empty.html:105`). The rail is `align-items:stretch`, so the head spans the content box and
// its ink starts 16 px wide / 12 px narrow from the rail's outer edge. Only the sizes the ladder has
// no step for are named here: the wide halves read `TEXT_10`, `TEXT_25`, `TEXT_12` and `TEXT_10_5`,
// because two names for one number is how a token table starts lying.
pub const NAV_HEAD_PAD_X: f32 = 8.0;
pub const NAV_HEAD_PAD_X_NARROW: f32 = 6.0;
pub const NAV_HEAD_PAD_BOTTOM: f32 = 12.0;
pub const NAV_HEAD_PAD_BOTTOM_NARROW: f32 = 8.0;
/// `.rail-head{font-size:9px}` at Narrow (`b01-empty.html:105`); the wide half is `TEXT_10`
/// (10 px, `a13-test.html:49`).
pub const NAV_HEAD_SIZE_NARROW: f32 = 9.0;
/// `.rail-step .no{font-size:22px}` at Narrow (`b01-empty.html:109`); the wide half is `TEXT_25`
/// (25 px, `a13-test.html:51`). The numeral is serif 600 in both tiers.
pub const NAV_STEP_NO_SIZE_NARROW: f32 = 22.0;
/// `.rail-step .nm{font-size:11.5px}` at Narrow (`b01-empty.html:110`); the wide half is `TEXT_12`
/// (12 px, `a13-test.html:54`).
pub const NAV_STEP_NM_SIZE_NARROW: f32 = 11.5;
/// `.rail-step .nm{line-height:1.3}` (`a13-test.html:54`); the five narrow shells (`b01`–`b05`)
/// override the size only, so one value serves both tiers.
pub const NAV_STEP_NM_LH: f32 = 1.3;
/// `.rail-foot{gap:10px}` (`a13-test.html:59`) / `gap:6px` (`b01-empty.html:111`).
pub const NAV_FOOT_GAP: f32 = 10.0;
pub const NAV_FOOT_GAP_NARROW: f32 = 6.0;
/// `.rail-foot .entry`: `padding:8px 0; gap:4px; font-size:10.5px` (`a13-test.html:60`) and
/// `padding:6px 0; gap:3px; font-size:10px` (`b01-empty.html:112`). The wide size is `TEXT_10_5`.
pub const NAV_ENTRY_PAD_Y: f32 = 8.0;
pub const NAV_ENTRY_PAD_Y_NARROW: f32 = 6.0;
pub const NAV_ENTRY_GAP: f32 = 4.0;
pub const NAV_ENTRY_GAP_NARROW: f32 = 3.0;
pub const NAV_ENTRY_SIZE_NARROW: f32 = 10.0;

pub fn nav_rail_pad_x(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        NAV_RAIL_PAD_X_NARROW
    } else {
        NAV_RAIL_PAD_X
    }
}

pub fn nav_head_pad_x(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        NAV_HEAD_PAD_X_NARROW
    } else {
        NAV_HEAD_PAD_X
    }
}

pub fn nav_head_pad_bottom(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        NAV_HEAD_PAD_BOTTOM_NARROW
    } else {
        NAV_HEAD_PAD_BOTTOM
    }
}

pub fn nav_foot_gap(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        NAV_FOOT_GAP_NARROW
    } else {
        NAV_FOOT_GAP
    }
}

pub fn nav_entry_pad_y(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        NAV_ENTRY_PAD_Y_NARROW
    } else {
        NAV_ENTRY_PAD_Y
    }
}

pub fn nav_entry_gap(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        NAV_ENTRY_GAP_NARROW
    } else {
        NAV_ENTRY_GAP
    }
}

// ----- Card heads (`.card-head`, px) ------------------------------------------
// One 43 px row (34 at Narrow), 26 px side padding (16 at Narrow) and an 18 px gap between
// the numeral and the title. The shell fixes the row height and centres its children, so
// there is no vertical padding (a12-settings.html:107-109, b05-settings.html:184-185).
pub const SECTION_HEAD_H: f32 = 43.0;
pub const SECTION_HEAD_H_NARROW: f32 = 34.0;
pub const SECTION_HEAD_PAD_X: f32 = 26.0;
pub const SECTION_HEAD_PAD_X_NARROW: f32 = 16.0;
pub const SECTION_HEAD_GAP: f32 = 18.0;

// ----- Plan list and plan row (px) --------------------------------------------
// A flat row: numeral, icon tile, name block, fact column, radio and enter button are six
// direct children spaced by their own margins, with no `.plan-foot` wrapper
// (a05-plans.html:96-113). Narrow-tier values have no shell among the 45 and keep their
// pre-round-7 numbers; where a value shared by both tiers moved, the `_NARROW` twin holds
// the old number so the narrow row does not move.
pub const PLAN_LIST_GAP: f32 = 11.0;
pub const PLAN_LIST_GAP_NARROW: f32 = 12.0;
pub const PLAN_PAD_TOP: f32 = 13.0;
pub const PLAN_PAD_BOTTOM: f32 = 13.0;
pub const PLAN_PAD_RIGHT: f32 = 18.0;
pub const PLAN_PAD_LEFT: f32 = 20.0;
pub const PLAN_PAD_TOP_NARROW: f32 = 10.0;
pub const PLAN_PAD_BOTTOM_NARROW: f32 = 10.0;
pub const PLAN_PAD_RIGHT_NARROW: f32 = 12.0;
pub const PLAN_PAD_LEFT_NARROW: f32 = 12.0;
/// `.plan{min-height:124px}` — accepted in decision 43.5 (the fixed height only holds for
/// Chinese; long languages push the plan name out of the card).
pub const PLAN_MIN_H: f32 = 124.0;
pub const PLAN_MIN_H_NARROW: f32 = 98.0;
/// `.plan-no` box width; the numeral itself stays `PLAN_NO_SIZE`.
pub const PLAN_NO_W: f32 = 43.0;
pub const PLAN_NO_W_NARROW: f32 = 32.0;
pub const PLAN_NO_SIZE: f32 = 34.0;
pub const PLAN_NO_SIZE_NARROW: f32 = 26.0;
/// `.plan-chip`: 36 square, 9 px corners, 18 px glyph.
pub const PLAN_TILE: f32 = 36.0;
pub const PLAN_TILE_NARROW: f32 = 40.0;
pub const PLAN_TILE_RADIUS: f32 = 9.0;
pub const PLAN_TILE_RADIUS_NARROW: f32 = 10.0;
pub const PLAN_TILE_ICON: f32 = 18.0;
pub const PLAN_TILE_ICON_NARROW: f32 = 22.0;
pub const PLAN_NAME_SIZE: f32 = 21.0;
pub const PLAN_NAME_SIZE_NARROW: f32 = 18.0;
/// `.plan-main{margin-left:26px}` — the name block's distance from the icon tile.
pub const PLAN_MAIN_ML: f32 = 26.0;
pub const PLAN_MAIN_ML_NARROW: f32 = 12.0;
pub const PLAN_DESC_MT: f32 = 4.0;
pub const PLAN_DESC_LH: f32 = 1.5;
pub const PLAN_DESC_LH_NARROW: f32 = 1.55;
/// `.plan-desc{max-width:344px}` — the measure the shell gives the description line.
pub const PLAN_DESC_MAX_W: f32 = 344.0;
/// `.plan-fact` is a fixed 142 px right-aligned column (decision 43.1): the three cards'
/// numbers line up vertically, and 142 still holds ru's widest line at 133.8. The old
/// 116 px cap would clip it, so `PLAN_META_MAX_W` is retired; narrow keeps its 112 px cap.
pub const PLAN_FACT_W: f32 = 142.0;
pub const PLAN_FACT_W_NARROW: f32 = 112.0;
pub const PLAN_META_MAX_W_NARROW: f32 = 112.0;
pub const PLAN_TAG_H: f32 = 21.0;
pub const PLAN_TAG_H_NARROW: f32 = 19.0;
pub const PLAN_TAG_PAD_X: f32 = 7.0;
pub const PLAN_TAG_PAD_X_NARROW: f32 = 6.0;
pub const PLAN_TAG_RADIUS: f32 = 7.0;
pub const PLAN_TAG_RADIUS_NARROW: f32 = 5.0;
pub const PLAN_TAGS_GAP: f32 = 6.0;
pub const PLAN_TAGS_GAP_NARROW: f32 = 4.0;
pub const PLAN_TAGS_MT: f32 = 8.0;
pub const PLAN_TAGS_MT_NARROW: f32 = 4.0;
pub const PLAN_RADIO: f32 = 20.0;
pub const PLAN_RADIO_NARROW: f32 = 22.0;
pub const PLAN_RADIO_BORDER: f32 = 1.5;
pub const PLAN_RADIO_BORDER_NARROW: f32 = 1.0;
pub const PLAN_RADIO_CHECK: f32 = 12.0;
pub const PLAN_RADIO_CHECK_NARROW: f32 = 11.0;
pub const PLAN_ENTER: f32 = 22.0;
pub const PLAN_ENTER_NARROW: f32 = 26.0;
pub const PLAN_ENTER_ICON: f32 = 15.0;
pub const PLAN_ENTER_ICON_NARROW: f32 = 13.0;
/// `.radio{margin-left:14px}` and `.plan-arrow{margin-left:14px}`.
pub const PLAN_TRAIL_ML: f32 = 14.0;
pub const PLAN_TRAIL_ML_NARROW: f32 = 8.0;

// ----- Plan chips on the tree page (`.chip-plan`) ----------------------------
// `.chip-plan{flex:1;height:44px;...;gap:10px;padding:0 14px;border-radius:12px;
// box-shadow:var(--shadow-card)}` in all eight shells that draw the chips row
// (`a06-custom.html:108`, `a07-tree.html:108`, `b02-tree.html:108`, `c06`–`c10-tree-*:108`). The only
// narrow override is `b02-tree.html:208`: `height:36px;padding:0 10px;gap:8px;min-width:0`.
// The 44 is shared with nine other selectors, so it carries its own name rather than a global height.
pub const CHIP_PLAN_H: f32 = 44.0;
pub const CHIP_PLAN_H_NARROW: f32 = 36.0;
pub const CHIP_PLAN_PAD_X: f32 = 14.0;
pub const CHIP_PLAN_PAD_X_NARROW: f32 = 10.0;
pub const CHIP_PLAN_GAP: f32 = 10.0;
pub const CHIP_PLAN_GAP_NARROW: f32 = 8.0;
/// `.chips{...gap:12px}` (`a07-tree.html:107`); `b02-tree.html:207` moves only `margin-top`.
pub const CHIPS_GAP: f32 = 12.0;
/// `.chip-plan .cnt`: a 20 px pill with 7 px side padding and `RADIUS_CHIP` corners
/// (`a07-tree.html:111`).
pub const CHIP_PLAN_CNT_H: f32 = 20.0;
pub const CHIP_PLAN_CNT_PAD_X: f32 = 7.0;
/// `.chip-plan .radio{width:18px;height:18px;margin-left:10px;border:1.5px solid var(--line-strong)}`
/// (`a07-tree.html:112`).
pub const CHIP_PLAN_RADIO: f32 = 18.0;
pub const CHIP_PLAN_RADIO_ML: f32 = 10.0;
pub const CHIP_PLAN_RADIO_BORDER: f32 = 1.5;

pub fn chip_plan_h(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        CHIP_PLAN_H_NARROW
    } else {
        CHIP_PLAN_H
    }
}

pub fn chip_plan_pad_x(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        CHIP_PLAN_PAD_X_NARROW
    } else {
        CHIP_PLAN_PAD_X
    }
}

pub fn chip_plan_gap(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        CHIP_PLAN_GAP_NARROW
    } else {
        CHIP_PLAN_GAP
    }
}

// ----- Narrow spread header (px) ---------------------------------------------
// At <= 920 px the spread masthead collapses into one 52 px row: eyebrow, title and
// the chapter folio side by side, page description hidden.
pub const SPREAD_HEAD_MIN_H_NARROW: f32 = 52.0;
pub const SPREAD_HEAD_PAD_NARROW_X: f32 = 20.0;
pub const SPREAD_HEAD_PAD_NARROW_Y: f32 = 10.0;
pub const SPREAD_TITLE_SIZE_NARROW: f32 = 26.0;
/// Wide-tier spread page title (the pair of the 26 above): every shell's `.masthead h1` is 40 px —
/// `a02/a05/a10` read one by one, and the three 42 px runs in them are `.spread{padding-top:42px}`.
/// Component-specific, off the v14 type scale.
pub const SPREAD_TITLE_SIZE: f32 = 40.0;
pub const SPREAD_CHAPTER_LINE_NARROW: f32 = 1.0;
pub const EYEBROW_RULE: f32 = 22.0;
pub const EYEBROW_RULE_NARROW: f32 = 14.0;
pub const EYEBROW_GAP: f32 = 10.0;
pub const EYEBROW_GAP_NARROW: f32 = 6.0;

// ----- Build screen (px) ------------------------------------------------------
// Eleven engine steps in a fixed four-column grid on every tier (SPEC 6.4): rows
// of 4 / 4 / 3 with the trailing slot empty. Percent comes straight from the
// engine weights, never from the step index.
pub const BUILD_STEPS_COLS: usize = 4;
pub const BUILD_STEPS: usize = 11;
pub const BUILD_STAGE_GAP: f32 = 12.0;
pub const BUILD_STAGE_GAP_NARROW: f32 = 10.0;
pub const BUILD_CARD_PAD_X: f32 = 15.0;
pub const BUILD_CARD_PAD_TOP: f32 = 14.0;
pub const BUILD_CARD_PAD_BOTTOM: f32 = 2.0;
pub const BUILD_CARD_PAD_X_NARROW: f32 = 14.0;
pub const BUILD_CARD_PAD_TOP_NARROW: f32 = 10.0;
pub const BUILD_CARD_PAD_BOTTOM_NARROW: f32 = 4.0;
pub const BUILD_DIAL: f32 = 116.0;
pub const BUILD_DIAL_NARROW: f32 = 92.0;
pub const BUILD_STEPS_PAD_TOP: f32 = 0.0;
pub const BUILD_STEPS_PAD_TOP_NARROW: f32 = 7.0;
pub const BUILD_STEPS_MARGIN_TOP: f32 = 8.0;
pub const BUILD_STEPS_MARGIN_TOP_NARROW: f32 = 6.0;
pub fn build_steps_pad_top(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        BUILD_STEPS_PAD_TOP_NARROW
    } else {
        BUILD_STEPS_PAD_TOP
    }
}
pub fn build_steps_margin_top(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        BUILD_STEPS_MARGIN_TOP_NARROW
    } else {
        BUILD_STEPS_MARGIN_TOP
    }
}
pub const BUILD_STEP_CELL_HEIGHT: f32 = 60.0;
pub const BUILD_STEP_CELL_HEIGHT_NARROW: f32 = 40.0;
pub const BUILD_STEP_MARK: f32 = 24.0;
pub const BUILD_STEP_MARK_NARROW: f32 = 22.0;
pub const BUILD_STEP_GAP: f32 = 2.0;
pub const BUILD_STEP_GAP_NARROW: f32 = 3.0;
pub const BUILD_STEP_PAD_RIGHT: f32 = 12.0;
pub const BUILD_STEP_PAD_RIGHT_NARROW: f32 = 12.0;
pub const BUILD_STEP_NAME_SIZE: f32 = 12.5;
pub const BUILD_STEP_NAME_LINE_HEIGHT: f32 = 1.3;
pub const BUILD_LOG_HEAD_MIN_H: f32 = 48.0;

pub fn build_dial(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        BUILD_DIAL_NARROW
    } else {
        BUILD_DIAL
    }
}

pub fn build_card_pad_x(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        BUILD_CARD_PAD_X_NARROW
    } else {
        BUILD_CARD_PAD_X
    }
}

pub fn build_card_pad_top(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        BUILD_CARD_PAD_TOP_NARROW
    } else {
        BUILD_CARD_PAD_TOP
    }
}

pub fn build_card_pad_bottom(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        BUILD_CARD_PAD_BOTTOM_NARROW
    } else {
        BUILD_CARD_PAD_BOTTOM
    }
}

pub fn build_step_cell_height(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        BUILD_STEP_CELL_HEIGHT_NARROW
    } else {
        BUILD_STEP_CELL_HEIGHT
    }
}

/// Columns per row for the eleven step cells: four on every tier, so the grid draws
/// 4 / 4 / 3 with the trailing slot empty (SPEC 6.4).
pub fn build_step_cols() -> usize {
    BUILD_STEPS_COLS
}

pub fn build_step_mark(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        BUILD_STEP_MARK_NARROW
    } else {
        BUILD_STEP_MARK
    }
}

pub fn build_step_gap(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        BUILD_STEP_GAP_NARROW
    } else {
        BUILD_STEP_GAP
    }
}

pub fn build_step_pad_right(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        BUILD_STEP_PAD_RIGHT_NARROW
    } else {
        BUILD_STEP_PAD_RIGHT
    }
}

// ----- Spacing scale (px) ----------------------------------------------------
// v14 CSS has no spacing tokens. These thirteen even steps cover the dominant
// padding / gap / margin values (each used 6+ times in the v14 stylesheet).
// Hairline borders, 1 px offsets and the one-off values 3, 5, 7, 9, 11, 13, 15,
// 17, 22, 26, 30, 34, 36, 38, 40, 42, 44, 54, 70, 78, 88, 132 stay local to the
// component that owns them and never become general spacing.
pub const HAIRLINE: f32 = 1.0;
pub const SPACE_2: f32 = 2.0;
pub const SPACE_4: f32 = 4.0;
pub const SPACE_6: f32 = 6.0;
pub const SPACE_8: f32 = 8.0;
pub const SPACE_10: f32 = 10.0;
pub const SPACE_12: f32 = 12.0;
pub const SPACE_14: f32 = 14.0;
pub const SPACE_16: f32 = 16.0;
pub const SPACE_18: f32 = 18.0;
pub const SPACE_20: f32 = 20.0;
pub const SPACE_24: f32 = 24.0;
pub const SPACE_28: f32 = 28.0;
pub const SPACE_32: f32 = 32.0;

// ----- Typography roles ------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Serif,
    Sans,
    Display,
    Mono,
}

#[derive(Clone, Copy, Debug)]
pub struct Role {
    pub family: Family,
    /// Nominal size in px. Roles scaled by window width use `size_at(width)`.
    pub size: f32,
    /// CSS font-weight. Fold when the font ships static instances: 450 -> 500,
    /// 550 -> 600, 650 -> 600; 500 / 600 / 700 stay.
    pub weight: u16,
    /// Unitless line-height multiplier; `None` inherits the body value 1.6.
    pub line_height: Option<f32>,
    /// Letter-spacing in em.
    pub tracking_em: f32,
    /// CSS `clamp(min, vw, max)` size, used only by the two spread roles.
    pub clamp: Option<(f32, f32, f32)>,
}

impl Role {
    /// Resolve the px size for a given window width; plain roles ignore the width.
    pub fn size_at(&self, width: f32) -> f32 {
        match self.clamp {
            Some((min, vw, max)) => (width * vw / 100.0).clamp(min, max),
            None => self.size,
        }
    }

    /// Scope the role's family for a locale: `Serif` / `Sans` swap to the KR companions on `ko`.
    pub fn family_name(&self, locale: &str) -> &'static str {
        self.family.name(locale)
    }

    pub fn fallbacks(&self, locale: &str) -> &'static [&'static str] {
        self.family.fallbacks(locale)
    }

    /// The weight the shipped static instances can actually draw; see `fold_weight`.
    pub fn weight_folded(&self) -> u16 {
        fold_weight(self.weight)
    }
}

/// Fold a CSS font-weight onto the weights the shipped static instances provide:
/// 450 -> 500, 550 -> 600, 650 -> 600; 400 / 500 / 600 / 700 pass through.
pub fn fold_weight(weight: u16) -> u16 {
    match weight {
        450 => 500,
        550 | 650 => 600,
        other => other,
    }
}

// Type scale: one step per font size the shipped GPUI views draw, in px. Measured from
// app/src/view.rs on 2027-01-01; the 36 semantic v14 roles (BODY, PAGE_TITLE, CHAPTER_NO ...)
// are retired because most were never drawn at their stated size. Family, weight and
// line-height are set where the text is drawn; a step only carries its size:
// `.text_size(px(t::TEXT_12_5.size))`. Narrow overrides stay as named px constants below.
// 22 and 24 are not steps: the only calls that spelled them sat on icon-only containers.
// 9.5 went the same way once the rail head took the shells' 10 / 9 (`a13-test.html:49`,
// `b01-empty.html:105`): no view draws 9.5 any more, so the step left the ladder.

pub const TEXT_10: Role = Role {
    family: Family::Sans,
    size: 10.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_10_5: Role = Role {
    family: Family::Sans,
    size: 10.5,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_11: Role = Role {
    family: Family::Sans,
    size: 11.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_11_5: Role = Role {
    family: Family::Sans,
    size: 11.5,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_12: Role = Role {
    family: Family::Sans,
    size: 12.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_12_5: Role = Role {
    family: Family::Sans,
    size: 12.5,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_13: Role = Role {
    family: Family::Sans,
    size: 13.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_13_5: Role = Role {
    family: Family::Sans,
    size: 13.5,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_14: Role = Role {
    family: Family::Sans,
    size: 14.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_15: Role = Role {
    family: Family::Sans,
    size: 15.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_16: Role = Role {
    family: Family::Sans,
    size: 16.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_19: Role = Role {
    family: Family::Sans,
    size: 19.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_20: Role = Role {
    family: Family::Sans,
    size: 20.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_25: Role = Role {
    family: Family::Sans,
    size: 25.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_26: Role = Role {
    family: Family::Sans,
    size: 26.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_27: Role = Role {
    family: Family::Sans,
    size: 27.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_28: Role = Role {
    family: Family::Sans,
    size: 28.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_36: Role = Role {
    family: Family::Sans,
    size: 36.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};
pub const TEXT_40: Role = Role {
    family: Family::Sans,
    size: 40.0,
    weight: 400,
    line_height: None,
    tracking_em: 0.0,
    clamp: None,
};

// Narrow-tier (<= 920 px) size overrides for the same roles, px.
pub const NARROW_BRAND_NAME: f32 = 15.0;
/// Narrow-tier `.eyebrow`: the spread head keeps the step marker at 10 px.
pub const NARROW_EYEBROW: f32 = 10.0;
pub const NARROW_CHAPTER_NO: f32 = 64.0;
pub const NARROW_SPREAD_CHAPTER_NO: f32 = 40.0;
/// Narrow tier tree mode: `.page-spread.tree-mode .spread .chapter-no` is 32 px, not the
/// base-tier `TREE_CHAPTER_NO_SIZE` 36.
pub const NARROW_TREE_CHAPTER_NO: f32 = 32.0;
pub const NARROW_EMPTY_DROP_TITLE: f32 = 19.0;
pub const NARROW_PLAN_NO: f32 = 26.0;
pub const NARROW_PLAN_DESC: f32 = 12.0;
pub const NARROW_PLAN_META: f32 = 11.0;
pub const NARROW_PROGRESS_FIGURE: f32 = 34.0;
pub const NARROW_PROGRESS_DIAL: f32 = 30.0;
pub const NARROW_CHAPTER_CAPTION: f32 = 8.5;
/// `≤920` spread caption: 8 px, one step below `NARROW_CHAPTER_CAPTION` (that one is `.page`).
pub const NARROW_SPREAD_CHAPTER_CAPTION: f32 = 8.0;
/// Tree-mode header overrides (base tier): page title 24, chapter number 36 with a 1.5 px stroke.
pub const TREE_PAGE_TITLE: f32 = 24.0;
pub const TREE_CHAPTER_NO_SIZE: f32 = 36.0;
/// Detail panel component title: 21 serif on wide and compact, 17 serif on narrow
/// (SPEC 4.3), where the 84 px title slot wraps it to two lines instead of clipping.
pub const DETAIL_TITLE_SIZE: f32 = 21.0;
pub const DETAIL_TITLE_SIZE_NARROW: f32 = 17.0;

pub fn detail_title_size(bp: Breakpoint) -> f32 {
    if bp == Breakpoint::Narrow {
        DETAIL_TITLE_SIZE_NARROW
    } else {
        DETAIL_TITLE_SIZE
    }
}

// ----- Motion ----------------------------------------------------------------
// Keyframes (`@keyframes` in the v14 stylesheet) and the local offsets they read.
/// `pageEnter`: opacity 0 -> 1 with a 10 px upward settle; 0.28 s.
pub const PAGE_ENTER_MS: u64 = 280;
pub const PAGE_ENTER_OFFSET_Y: f32 = 10.0;
/// `spreadHeadIn`: head slides in horizontally; 0.24 s.
pub const SPREAD_HEAD_IN_MS: u64 = 240;
/// `spreadStageIn`: stage slides in horizontally; 0.26 s with 0.02 s delay.
pub const SPREAD_STAGE_IN_MS: u64 = 260;
pub const SPREAD_STAGE_IN_DELAY_MS: u64 = 20;
/// Local offsets `--head-from` / `--stage-from`: forward means moving to the next step.
pub const SPREAD_HEAD_FROM_FORWARD: f32 = -22.0;
pub const SPREAD_STAGE_FROM_FORWARD: f32 = 26.0;
pub const SPREAD_HEAD_FROM_BACK: f32 = 22.0;
pub const SPREAD_STAGE_FROM_BACK: f32 = -26.0;
/// `spin`: 360 deg rotation, linear, infinite.
pub const SPIN_MS: u64 = 800;
/// `pulse`: opacity 1 -> 0.35 -> 1, ease-in-out, infinite.
pub const PULSE_MS: u64 = 1600;
pub const PULSE_MIN_OPACITY: f32 = 0.35;
/// Progress arc sweep (the dial's stroke-dashoffset was 0.12 s linear).
pub const PROGRESS_ARC_MS: u64 = 120;
/// Wide state swaps such as the cobalt completion cover: 0.3 s.
pub const STATE_SWAP_MS: u64 = 300;

// ----- GPUI-only additions, kept after every sync from `BanaPE-design/gpui/tokens.rs` --
pub const ON_ACCENT_20: Rgba = rgba(0xffffff, 0.2);
pub const ON_ACCENT_28: Rgba = rgba(0xffffff, 0.28);
pub const TRANSPARENT: Rgba = rgba(0x000000, 0.0);

/// Elements take their shadow from the theme token table; gpui's own presets are neutral black
/// spread in every direction, which greys warm paper.
pub trait WarmShadow: Sized {
    fn warm_shadow(self, layers: &'static [ShadowLayer]) -> Self;
}

impl WarmShadow for Div {
    fn warm_shadow(mut self, layers: &'static [ShadowLayer]) -> Self {
        self.style().box_shadow = Some(box_shadows(layers));
        self
    }
}

impl WarmShadow for Stateful<Div> {
    fn warm_shadow(mut self, layers: &'static [ShadowLayer]) -> Self {
        self.style().box_shadow = Some(box_shadows(layers));
        self
    }
}

#[cfg(test)]
mod layout_tests {
    // `use gpui::*` re-exports the attribute macro `gpui::test`, which shadows the built-in
    // `#[test]` (docs/mistakes.md M30), so the built-in is named explicitly.
    use super::*;
    use std::prelude::v1::test;

    /// Premise: the eleven build steps on every breakpoint tier (SPEC 4.2, 6.4).
    /// Expect: four columns on wide, compact and narrow, eleven cells in rows of 4 / 4 / 3.
    /// Failure means a tier changed its column count again and the grid no longer matches
    /// the verified 4 / 4 / 3 frames (narrow three columns pushed the log body off screen).
    #[test]
    fn the_step_grid_keeps_four_columns_on_every_tier() {
        assert_eq!(BUILD_STEPS, 11);
        assert_eq!(BUILD_STEPS_COLS, 4);
        assert_eq!(build_step_cols(), 4);
    }

    /// Premise: the detail panel title on the three breakpoint tiers (SPEC 4.3).
    /// Expect: 21 serif on wide and compact, 17 serif on narrow (84 px title slot, two lines).
    /// Failure means narrow renders the title at 21 or falls back to an off-spec size.
    #[test]
    fn the_detail_title_drops_to_17_on_narrow() {
        assert_eq!(detail_title_size(Breakpoint::Wide), 21.0);
        assert_eq!(detail_title_size(Breakpoint::Compact), 21.0);
        assert_eq!(detail_title_size(Breakpoint::Narrow), 17.0);
    }

    /// Premise: the centered chapter folio on each breakpoint tier (SPEC 4.2, ledger 134).
    /// Expect: Wide and Compact show it; Narrow hides it.
    /// Failure means a retired width threshold still hides the folio inside Compact.
    #[test]
    fn the_folio_shows_on_wide_and_compact_and_hides_on_narrow() {
        assert!(spread_folio_visible(Breakpoint::Wide));
        assert!(spread_folio_visible(Breakpoint::Compact));
        assert!(!spread_folio_visible(Breakpoint::Narrow));
    }

    /// Premise: build step cells on the wide, compact and narrow tiers (SPEC 6.4, ledger 160).
    /// Expect: fixed cell heights of 60 / 60 / 40 px give the row pitch with no row-gap, the
    /// mark-to-name gap is 2 px on wide/compact and 3 px on narrow, non-last cells reserve a
    /// 12 px right pad and 1 px border on every tier, and names stay 12.5 px with a 1.3 line
    /// height. Failure means rows drift off the 60/40 pitch or names clip again.
    #[test]
    fn build_cells_keep_the_frame_padding_and_name_size_on_every_tier() {
        assert_eq!(build_step_cell_height(Breakpoint::Wide), 60.0);
        assert_eq!(build_step_cell_height(Breakpoint::Compact), 60.0);
        assert_eq!(build_step_cell_height(Breakpoint::Narrow), 40.0);
        assert_eq!(build_step_gap(Breakpoint::Wide), 2.0);
        assert_eq!(build_step_gap(Breakpoint::Compact), 2.0);
        assert_eq!(build_step_gap(Breakpoint::Narrow), 3.0);
        assert_eq!(build_step_pad_right(Breakpoint::Wide), 12.0);
        assert_eq!(build_step_pad_right(Breakpoint::Compact), 12.0);
        assert_eq!(build_step_pad_right(Breakpoint::Narrow), 12.0);
        assert_eq!(BUILD_STEP_NAME_SIZE, 12.5);
        assert_eq!(BUILD_STEP_NAME_LINE_HEIGHT, 1.3);
        assert!((BUILD_STEP_NAME_SIZE * BUILD_STEP_NAME_LINE_HEIGHT - 16.25).abs() < 0.01);
    }

    /// Premise: the progress card top, side and bottom padding on both tiers (ledger 160).
    /// Expect: wide and compact use 14 / 15 / 2 px; narrow uses 10 / 14 / 4 px.
    /// Failure means the old step-card padding (22 / 16 / 14) leaks back into the progress card.
    #[test]
    fn build_card_padding_matches_the_progress_card_on_both_tiers() {
        assert_eq!(build_card_pad_top(Breakpoint::Wide), 14.0);
        assert_eq!(build_card_pad_x(Breakpoint::Wide), 15.0);
        assert_eq!(build_card_pad_bottom(Breakpoint::Wide), 2.0);
        assert_eq!(build_card_pad_top(Breakpoint::Compact), 14.0);
        assert_eq!(build_card_pad_x(Breakpoint::Compact), 15.0);
        assert_eq!(build_card_pad_bottom(Breakpoint::Compact), 2.0);
        assert_eq!(build_card_pad_top(Breakpoint::Narrow), 10.0);
        assert_eq!(build_card_pad_x(Breakpoint::Narrow), 14.0);
        assert_eq!(build_card_pad_bottom(Breakpoint::Narrow), 4.0);
    }

    /// Premise: the six window metrics every view derives its geometry from (SPEC.md section 1:
    /// default 1100x720, minimum 800x550, 48 px caption, 46 px caption tiles).
    /// Expect: those six numbers, unchanged. The card widths the views end up with are layout
    /// results computed from them, not constants of their own, so this is the input side.
    /// Failure means the whole shell - card, caption tiles, breakpoint transitions - moved with a
    /// metric nobody meant to change, and no other case in this module would notice.
    #[test]
    fn the_window_metrics_stay_at_the_specified_values() {
        assert_eq!(WINDOW_W, 1100.0);
        assert_eq!(WINDOW_H, 720.0);
        assert_eq!(WINDOW_MIN_W, 800.0);
        assert_eq!(WINDOW_MIN_H, 550.0);
        assert_eq!(CAPTION_H, 48.0);
        assert_eq!(CAPTION_BTN_W, 46.0);
    }
}
