// All screens of the GPUI front end. Layout is built with GPUI's flexbox
// element API; every colour comes from `theme`.

use crate::app::*;
use crate::data::{self, COMPONENTS};
use crate::i18n::Locale;
use crate::theme as t;
use crate::theme::WarmShadow;
use gpui::prelude::*;
use gpui::*;

const W_SEMI: FontWeight = FontWeight::SEMIBOLD;
const W_MED: FontWeight = FontWeight::MEDIUM;
const W_BOLD: FontWeight = FontWeight::BOLD;
const W_REG: FontWeight = FontWeight::NORMAL;

fn s2(v: String) -> SharedString {
    SharedString::from(v)
}

/// One stroked line icon from `data::icons`, sized in px.
///
/// Icons replace text symbols because the bundled font subsets carry no geometric glyphs:
/// the gear, grid and chevron characters would draw as empty boxes on a clean Windows install.
fn icon_el(name: &'static str, size: f32, color: Rgba) -> impl IntoElement {
    data::icons::icon(name, size, color)
}

// ---------- small style helpers ----------

/// SPEC 5.1 treats the solid numeral as the shipped choice and keeps the stroked
/// outline as an appendix option. Flip this to `true` to render the hollow variant.
const STROKE_CHAPTER_NUMERAL: bool = false;

/// Width of the press strip that belongs to the language pill, measured leftwards from the
/// pill's right edge. The pill's own label is narrower than this, so the strip also covers the
/// gap before the window controls.
const PILL_PRESS_W: f32 = 200.0;

/// Whether a window-space press belongs to the language pill rather than to the menu's dismissal.
///
/// The pill toggles the menu on the same press the menu's dismisser sees, so a press inside this
/// strip must not close it: closing here would let the toggle re-open it in the same frame and the
/// menu could never be closed by its own control.
pub(crate) fn press_is_on_locale_pill(
    position: Point<Pixels>,
    width: f32,
    controls_w: f32,
) -> bool {
    let pill_edge = width - (controls_w * 3.0 + 10.0);
    position.x >= px(pill_edge - PILL_PRESS_W)
        && position.x <= px(pill_edge + 4.)
        && position.y <= px(t::CAPTION_H)
}

/// The pill's answer to one click: `(menu open, press already spent)`.
///
/// A click that follows a press on the pill belongs to that press, which already toggled the
/// menu, so it must not toggle it back. A click with no press behind it — an assistive action,
/// or a press the caption's drag area swallowed — still opens the menu, which is what keeps the
/// control usable when the press never arrives.
pub(crate) fn pill_after_click(open: bool, press_opened: bool) -> (bool, bool) {
    if press_opened {
        (open, false)
    } else {
        (true, false)
    }
}

/// Chapter numeral for the editorial spread: solid `CHAPTER_INK` serif by default,
/// hollow stroked outline when `STROKE_CHAPTER_NUMERAL` is on.
fn chapter_numeral(text: &'static str, height: f32) -> AnyElement {
    if STROKE_CHAPTER_NUMERAL {
        return stroked_chapter(text, height);
    }
    div()
        .font_family(t::FONT_SERIF)
        .font_weight(W_BOLD)
        .text_size(px(height))
        .line_height(px(height * 0.86))
        .text_color(t::CHAPTER_INK)
        .child(text)
        .into_any_element()
}

/// Hollow numeral stroked from the shipped serif outlines (SPEC 5.1 appendix, option A).
/// Width is reserved up front from glyph advances so the surrounding layout does not
/// reflow when the canvas paints.
fn stroked_chapter(text: &'static str, height: f32) -> AnyElement {
    let stroke = if height >= 120. { 2.0 } else { 1.5 };
    let width: f32 = text
        .chars()
        .map(|ch| crate::data::glyph_outline::digit_width(ch, height))
        .sum();
    let chars: Vec<char> = text.chars().collect();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let mut x = bounds.origin.x;
            for ch in &chars {
                let origin = point(x, bounds.origin.y);
                if let Some((path, advance)) =
                    crate::data::glyph_outline::stroked_digit(*ch, height, px(stroke), origin)
                {
                    window.paint_path(path, t::CHAPTER_INK);
                    x += px(advance);
                }
            }
        },
    )
    .w(px(width))
    .h(px(height))
    .into_any_element()
}

/// Round progress ring. GPUI has no arc primitive, so the circle is stroked as a
/// polyline and the arc is drawn on top of the track.
fn progress_ring(progress: f32, track: Rgba, arc: Rgba) -> Canvas<()> {
    let fraction = progress.clamp(0., 1.);
    let tau = std::f32::consts::TAU;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let width: f32 = bounds.size.width.into();
            let height: f32 = bounds.size.height.into();
            let radius = width.min(height) * 0.5 - 4.0;
            // paint_path works in window coordinates, so offset by the element origin.
            let center = point(
                bounds.origin.x + px(width * 0.5),
                bounds.origin.y + px(height * 0.5),
            );
            let steps = 160usize;

            let mut ring = PathBuilder::stroke(px(6.));
            for i in 0..=steps {
                let angle = -std::f32::consts::FRAC_PI_2 + i as f32 / steps as f32 * tau;
                let p = point(
                    center.x + px(radius * angle.cos()),
                    center.y + px(radius * angle.sin()),
                );
                if i == 0 {
                    ring.move_to(p);
                } else {
                    ring.line_to(p);
                }
            }
            if let Ok(path) = ring.build() {
                window.paint_path(path, track);
            }

            if fraction > 0.0 {
                let end = ((fraction * steps as f32).ceil() as usize).max(1);
                let mut sweep = PathBuilder::stroke(px(6.));
                for i in 0..=end {
                    let angle = -std::f32::consts::FRAC_PI_2 + i as f32 / steps as f32 * tau;
                    let p = point(
                        center.x + px(radius * angle.cos()),
                        center.y + px(radius * angle.sin()),
                    );
                    if i == 0 {
                        sweep.move_to(p);
                    } else {
                        sweep.line_to(p);
                    }
                }
                if let Ok(path) = sweep.build() {
                    window.paint_path(path, arc);
                }
            }
        },
    )
    .size_full()
}

/// The `.card` slab: white porcelain, one warm hairline, 14 px corners and clipped content
/// (`a12-settings.html:106`, same rule in a13/a14/b05/c21-c25). The clip lives here because
/// every shell card carries `overflow:hidden`; call sites no longer add it themselves.
fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .bg(t::SURFACE)
        .border_1()
        .border_color(t::LINE)
        .rounded(px(t::CARD_RADIUS))
        .warm_shadow(t::SHADOW_CARD)
        .overflow_hidden()
}

/// `.btn-primary` colours per state: cobalt on white when it acts, warm grey with muted ink
/// when it does not. Split from the element so the disabled pair can be asserted without a
/// window; the note on `primary_btn` below records why disabled is a grey control, not a
/// faded cobalt.
fn primary_btn_colors(enabled: bool) -> (Rgba, Rgba) {
    if enabled {
        (t::ACCENT, t::ON_ACCENT)
    } else {
        (t::SURFACE_3, t::TEXT_MUTED)
    }
}

/// The one notice shape in this UI: the error bar. The note beside the detach bar below says
/// there is no separate warn bar, so both bars read this pair instead of repeating the tokens.
fn notice_colors() -> (Rgba, Rgba) {
    (t::ERROR_BG, t::ERROR_TEXT)
}

/// `.btn-primary`: cobalt fill, white label, `SHADOW_BTN`; both fade away when it is enabled.
/// Disabled is a solid warm-grey control with muted ink, not a faded cobalt: white on the pale
/// accent is about 1.9:1 (WCAG 2.1 AA 1.4.3 asks 4.5:1 for text), cobalt stays reserved for the
/// actionable step, and the owner called the faded version "融合得不好". v14's own
/// `.btn-primary:disabled` fades the fill and keeps the label white at 2.15:1; that baseline
/// value is not what ships. The hairline keeps the silhouette readable on the white tray
/// without glowing or blending into it, and a disabled control drops the shadow.
fn primary_btn(label: SharedString, narrow: bool, enabled: bool) -> Div {
    let (fill, ink) = primary_btn_colors(enabled);
    let mut el = div()
        .h(px(t::BUTTON_H))
        .min_w(px(if narrow { 84. } else { 138. }))
        .px(px(if narrow { 14. } else { 20. }))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .rounded(px(12.))
        .bg(fill)
        .text_color(ink)
        .text_size(px(t::TEXT_13_5.size))
        .font_weight(W_SEMI);
    if enabled {
        el = el.warm_shadow(t::SHADOW_BTN);
    } else {
        el = el.border_1().border_color(t::LINE_STRONG);
    }
    el.child(label)
        // v14 `.cmd-actions .btn-primary` trails a 15 px arrowRight.
        .child(icon_el("arrowRight", 15.0, ink))
}

/// `.cmd-actions .btn-secondary` in v14 is a ghost: no fill, no hairline, 6% warm hover.
/// Disabled fades the label colour instead of the whole control.
fn ghost_btn(label: SharedString, enabled: bool) -> Div {
    div()
        .h(px(40.))
        .px(px(13.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .rounded(px(12.))
        .bg(t::TRANSPARENT)
        .text_color(if enabled { t::TEXT_2 } else { t::TEXT_MUTED })
        .text_size(px(t::TEXT_13.size))
        .font_weight(W_MED)
        .when(enabled, |s| s.hover(|s| s.bg(t::SURFACE_2)))
        .child(label)
}

/// Secondary button (`.sbtn`): 38 px high, `0 16px` padding, 12.5 px type, 10 px radius
/// (`a12-settings.html:116`). Height, horizontal padding, type size and radius are all required
/// arguments: the shell has three boxes and no single default fits them, so every call site states
/// its own set. The label weight does not vary: all three classes write `font-weight:600`.
fn secondary_btn(label: SharedString, h: f32, pad: f32, size: f32, radius: f32) -> Div {
    // Padding and radius belong to the class and are never derived from the height: `.btn-small` is
    // `0 12px` / 10 px (`a03-source.html:104`), `.browse` is `0 14px` at both of its heights and the
    // only 8 px corner in the set (`a08-review.html`, `b03-review.html`), and `.sbtn` is `0 16px` /
    // 10 px (`a12-settings.html:116`).
    div()
        .h(px(h))
        .px(px(pad))
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded(px(radius))
        .border_1()
        .border_color(t::LINE_INPUT)
        .bg(t::SURFACE)
        .text_color(t::TEXT)
        .text_size(px(size))
        // `font-weight:600` in all three shells (`.btn-small` `a03-source.html:104`, `.browse`
        // `a08-review.html:120` / `b03-review.html:120`, `.sbtn` `a12-settings.html:116`), so the
        // label is `W_SEMI` = 600; `W_MED` = 500 was the old value.
        .font_weight(W_SEMI)
        .child(label)
}

/// Text-only action (`.log-acts .act`): the shell box sets no height (`a10-building.html:236`) and
/// inherits `.log-acts`' 12 px / muted ink (`a10-building.html`, `.log-acts` rule), so a text action
/// must not grow a button box of its own.
fn text_action(label: SharedString, size: f32) -> Div {
    div()
        .text_size(px(size))
        .font_weight(W_MED)
        .text_color(t::TEXT_MUTED)
        .child(label)
}

fn link_btn(label: SharedString) -> Div {
    div()
        .text_size(px(t::TEXT_12_5.size))
        .font_weight(W_SEMI)
        .text_color(t::ACCENT)
        .child(label)
}

/// Tri-state / on-off switch drawn from two divs.
fn switch(on: bool, mixed: bool, small: bool) -> Div {
    let (w, h, thumb) = if small {
        (30., 18., 12.)
    } else {
        (38., 22., 16.)
    };
    let track = if mixed {
        t::ACCENT_SOFT
    } else if on {
        t::ACCENT
    } else {
        t::LINE_INPUT
    };
    let mut el = div()
        .w(px(w))
        .h(px(h))
        .rounded(px(999.))
        .flex()
        .items_center()
        .bg(track)
        .px(px(3.));
    if mixed {
        el = el
            .border_1()
            .border_color(t::ACCENT_SOFT_BORDER)
            .justify_center();
        el = el.child(div().w(px(8.)).h(px(2.)).rounded(px(1.)).bg(t::ACCENT));
    } else if on {
        el = el.justify_end().child(
            div()
                .size(px(thumb))
                .rounded(px(999.))
                .bg(t::ON_ACCENT)
                .warm_shadow(t::SHADOW_RAISE),
        );
    } else {
        el = el.child(
            div()
                .size(px(thumb))
                .rounded(px(999.))
                .bg(t::ON_ACCENT)
                .warm_shadow(t::SHADOW_RAISE),
        );
    }
    el
}

fn status_dot(color: Rgba) -> Div {
    div().size(px(7.)).rounded(px(999.)).bg(color)
}

// ---------- root render ----------

impl Render for BanaPe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let width: f32 = viewport.width.into();
        // SPEC 4.2: three tiers, inclusive at the top edge — > 1040 wide, <= 1040 compact, <= 920 narrow.
        let bp = t::Breakpoint::for_width(width);
        let narrow = bp == t::Breakpoint::Narrow;
        // The language menu floats above everything. `deferred` paints it in its own pass after
        // every normal child, so no later-painted panel can cover it, and `anchored` keeps it
        // inside the window and flips it above the pill when there is no room below.
        let controls_w = if narrow {
            t::CAPTION_BTN_W_NARROW
        } else {
            t::CAPTION_BTN_W
        };
        let pill_right = controls_w * 3.0 + 10.0;
        let menu = self.locale_open.then(|| {
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .position(point(px(width - pill_right), px(t::CAPTION_H + 6.)))
                    // A window too short for the menu below the pill gets it flipped above, and one
                    // narrower than the pill keeps an 8 px margin instead of hanging off the edge.
                    .snap_to_window_with_margin(px(8.))
                    .child(
                        div()
                            .id("locale-menu")
                            // A press outside the panel dismisses it even when it lands on a control
                            // that stops propagation and so never reaches the root. The pill is
                            // exempt: it toggles the menu on the same press, so closing here would
                            // only make that toggle re-open it.
                            .on_mouse_down_out(cx.listener(
                                move |this, ev: &MouseDownEvent, _, cx| {
                                    if !this.locale_open {
                                        return;
                                    }
                                    if press_is_on_locale_pill(ev.position, width, controls_w) {
                                        return;
                                    }
                                    this.dismiss_locale_menu(cx);
                                },
                            ))
                            .child(self.locale_menu(cx)),
                    ),
            )
            .with_priority(1)
            .into_any_element()
        });

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(t::BG)
            .text_color(t::TEXT)
            .font_family(self.sans_family())
            .text_size(px(t::TEXT_13_5.size))
            .child(self.render_titlebar(window, cx, bp))
            // SPEC 8.11: the rail runs the full height of the body and its right border is
            // never covered; the command tray belongs to the workspace column only.
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_nav(cx, narrow, bp))
                    .child(self.render_workspace(window, cx, narrow, bp)),
            )
            .children(menu)
            // SPEC 5.2: a click anywhere outside the menu dismisses it. The pill and the menu
            // stop propagation, so this only sees clicks that land elsewhere.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    if this.locale_open {
                        this.dismiss_locale_menu(cx);
                    }
                }),
            )
            // SPEC 5.2 keyboard table: the root handles the same language-menu keys as the
            // pill and rows, so focus on any of them reaches one handler.
            .track_focus(&self.root_focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if !this.locale_open {
                    return;
                }
                if this.handle_locale_menu_key(ev, window, cx) {
                    cx.stop_propagation();
                }
            }))
    }
}

impl BanaPe {
    // ======================================================================
    // Title bar — brand | folio | language | window controls
    // ======================================================================

    /// One activatable language-menu row: `Role::Button` with click/Invoke, a label naming the
    /// language, selected/toggled state for the current choice, focus tracking for keyboard
    /// navigation, and a 1 px ACCENT border for the keyboard highlight (SPEC 5.2).
    fn locale_row(
        &self,
        cx: &mut Context<Self>,
        index: usize,
        id: SharedString,
        display: String,
        selected: bool,
    ) -> Stateful<Div> {
        let highlighted = self.locale_highlight == index;
        let language = self.locale.tr("wizard.language");
        let a11y = locale_row_a11y(&language, &display, selected);
        div()
            .id(id)
            .role(a11y.role)
            .aria_label(a11y.label)
            .aria_selected(a11y.selected)
            .aria_toggled(a11y.toggled)
            .track_focus(&self.locale_row_focus[index])
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if this.handle_locale_menu_key(ev, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .h(px(30.))
            .px(px(8.))
            .rounded(px(6.))
            .border_1()
            .border_color(if highlighted {
                t::ACCENT
            } else {
                t::TRANSPARENT
            })
            .flex()
            .items_center()
            .text_size(px(t::TEXT_12_5.size))
            .font_weight(if selected { W_SEMI } else { FontWeight::NORMAL })
            .text_color(if selected { t::ACCENT } else { t::TEXT_2 })
            .bg(if selected {
                t::ACCENT_SOFT
            } else {
                t::TRANSPARENT
            })
            .cursor_pointer()
            .child(display)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.choose_locale_row(index, window, cx);
            }))
    }

    /// Language menu body. It carries no coordinates of its own: the root wraps it in
    /// `deferred(anchored(..))`, which places it under the pill and keeps it inside the window
    /// (SPEC 5.2). Its width follows the widest row so no label is clipped, never narrower than
    /// the pill it hangs from. Rows are `Role::Button` so assistive technology can invoke
    /// them; keyboard focus moves row by row alongside the highlight.
    fn locale_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let locale = self.locale;
        let follow = self.locale_follow_system;
        div()
            .id("locale-menu")
            .min_w(px(156.))
            .p(px(4.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .bg(t::SURFACE)
            .border_1()
            .border_color(t::LINE)
            .rounded(px(10.))
            .warm_shadow(t::SHADOW_RAISE)
            // Clicks inside the menu must not reach the root dismisser.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            )
            .child(self.locale_row(
                cx,
                0,
                SharedString::from("locale-follow"),
                self.locale.tr("locale.followSystem"),
                follow,
            ))
            // SPEC 5.2: one separator between "follow system" and the five languages.
            .child(div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(t::LINE))
            .children(
                LOCALE_MENU_ORDER
                    .into_iter()
                    .enumerate()
                    .map(|(index, loc)| {
                        // While following the system only the "follow system" row is the choice; the
                        // language the system happens to resolve to is shown by the pill, not as a
                        // second selected row.
                        let current = loc == locale && !follow;
                        self.locale_row(
                            cx,
                            index + 1,
                            SharedString::from(format!("locale-{}", loc.code())),
                            loc.native_name().to_string(),
                            current,
                        )
                    }),
            )
    }

    fn render_titlebar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        bp: t::Breakpoint,
    ) -> impl IntoElement + use<> {
        let narrow = bp == t::Breakpoint::Narrow;
        let controls_w = if narrow {
            t::CAPTION_BTN_W_NARROW
        } else {
            t::CAPTION_BTN_W
        };
        let locale_open = self.locale_open;

        let bar = div()
            .relative()
            .h(px(t::CAPTION_H))
            .w_full()
            .flex()
            .items_center()
            .pl(px(if narrow { 14. } else { 20. }))
            .bg(t::BG_RAIL)
            .border_b_1()
            .border_color(t::LINE)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .size(px(26.))
                            .rounded(px(7.))
                            .bg(t::ACCENT)
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(self.serif_family())
                            .font_weight(W_BOLD)
                            .text_size(px(t::TEXT_15.size))
                            .text_color(t::ON_ACCENT)
                            .child("B"),
                    )
                    .child(
                        div()
                            .font_family(self.serif_family())
                            .font_weight(W_BOLD)
                            .text_size(px(t::TEXT_16.size))
                            .child("BanaPE"),
                    )
                    .child(
                        div()
                            .px(px(6.))
                            .h(px(16.))
                            .rounded(px(999.))
                            .bg(t::SURFACE_3)
                            .flex()
                            .items_center()
                            .font_family(t::FONT_MONO)
                            .text_size(px(t::TEXT_10_5.size))
                            .font_weight(W_SEMI)
                            .text_color(t::TEXT_2)
                            .child(SharedString::from(self.version.clone())),
                    )
                    .when(!narrow, |el| {
                        el.child(
                            div()
                                .ml(px(4.))
                                .mr(px(4.))
                                .w(px(1.))
                                .h(px(14.))
                                .bg(t::LINE_STRONG),
                        )
                        .child(
                            div()
                                .text_size(px(t::TEXT_12_5.size))
                                .text_color(t::TEXT_MUTED)
                                .child(self.locale.tr("app.subtitle")),
                        )
                    }),
            )
            // Dragging lives on an explicit hitbox instead of `start_window_move()`:
            // gpui 0.3.0 leaves that call empty on Windows (`platform.rs:1472`), so the
            // caption could not be dragged at all. A control area of `Drag` maps to
            // HTCAPTION (`gpui_platform_windows/src/events.rs:991`), which also brings the
            // native double-click-to-maximize and system menu. The pill and the three
            // window buttons sit after this spacer, so their own presses never hit it.
            .child(
                div()
                    .id("caption-drag")
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            // centered folio (absolute at 50% of the window). The breakpoint decides: Wide and
            // Compact show the folio, Narrow hides it (SPEC 4.2).
            .when(t::spread_folio_visible(bp), |el| {
                el.child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .right(px(0.))
                        .flex()
                        .justify_center()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(26.)).h(px(1.)).bg(t::LINE_STRONG))
                        .child(
                            div()
                                .font_family(self.serif_family())
                                .font_weight(W_BOLD)
                                .text_size(px(t::TEXT_15.size))
                                .text_color(t::ACCENT)
                                .child(self.titlebar_folio()),
                        )
                        .child(
                            div()
                                .text_size(px(t::TEXT_12_5.size))
                                .font_weight(W_MED)
                                .text_color(t::TEXT_2)
                                .child(self.titlebar_chapter()),
                        )
                        .child(div().w(px(26.)).h(px(1.)).bg(t::LINE_STRONG)),
                )
            })
            // right cluster: language pill + window controls
            .child(
                div()
                    .ml_auto()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(
                        div().relative().mr(px(10.)).child(
                            div()
                                .id("locale-pill")
                                // A screen reader hears the control's purpose and its current
                                // value; "Language: English" is both, composed from copy.
                                .role(Role::Button)
                                .aria_label(format!(
                                    "{}: {}",
                                    self.locale.tr("wizard.language"),
                                    self.locale_label()
                                ))
                                .h(px(32.))
                                .px(px(10.))
                                .rounded(px(999.))
                                .border_1()
                                .border_color(if locale_open {
                                    t::ACCENT
                                } else {
                                    t::LINE_INPUT
                                })
                                .bg(t::SURFACE)
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_size(px(t::TEXT_12_5.size))
                                .font_weight(W_MED)
                                .text_color(t::TEXT_2)
                                .cursor_pointer()
                                .track_focus(&self.locale_pill_focus)
                                .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                                    if this.handle_locale_menu_key(ev, window, cx) {
                                        cx.stop_propagation();
                                    }
                                }))
                                .child(icon_el("globe", 13.0, t::TEXT_2))
                                .child(self.locale_label())
                                .child(icon_el("chevron", 12.0, t::TEXT_2))
                                // A menu button opens on press, like every Windows menu: the
                                // release is not needed, so a click that jitters a pixel still
                                // opens. The press is also kept off the caption's drag handler.
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _: &MouseDownEvent, window, cx| {
                                        if this.locale_open {
                                            this.locale_open = false;
                                            window.focus(&this.locale_pill_focus, cx);
                                            cx.notify();
                                        } else {
                                            this.open_locale_menu(window, cx);
                                        }
                                        // The click that follows this press belongs to it: it must
                                        // not toggle the menu the press just opened or closed.
                                        this.locale_press_opened = true;
                                        cx.stop_propagation();
                                    }),
                                )
                                // A click with no press behind it — an assistive action, or a
                                // press the caption drag swallowed — still opens the menu and
                                // moves focus into the current row.
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let was_open = this.locale_open;
                                    let (open, press_opened) = pill_after_click(
                                        this.locale_open,
                                        this.locale_press_opened,
                                    );
                                    this.locale_press_opened = press_opened;
                                    if open && !was_open {
                                        this.open_locale_menu(window, cx);
                                    } else if !open {
                                        this.locale_open = false;
                                        cx.notify();
                                    }
                                    cx.stop_propagation();
                                })),
                        ),
                    )
                    // window controls
                    .child(
                        div()
                            .h_full()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .id("win-min")
                                    .role(Role::Button)
                                    .aria_label(self.locale.tr("window.minimize"))
                                    .w(px(controls_w))
                                    .h(px(47.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(t::TEXT_14.size))
                                    .text_color(t::TEXT_2)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(t::CAPTION_HOVER))
                                    .child("—")
                                    .on_click(
                                        cx.listener(|_, _, window, _| window.minimize_window()),
                                    ),
                            )
                            .child({
                                let maxed = window.is_maximized();
                                div()
                                    .id("win-max")
                                    .role(Role::Button)
                                    .aria_label(self.locale.tr(if maxed {
                                        "window.restore"
                                    } else {
                                        "window.maximize"
                                    }))
                                    .w(px(controls_w))
                                    .h(px(47.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(t::TEXT_13.size))
                                    .text_color(t::TEXT_2)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(t::CAPTION_HOVER))
                                    .child(if maxed {
                                        icon_el("fold", 13.0, t::TEXT_2)
                                    } else {
                                        icon_el("unfold", 13.0, t::TEXT_2)
                                    })
                                    .on_click(cx.listener(|_, _, window, _| window.zoom_window()))
                            })
                            .child(
                                div()
                                    .id("win-close")
                                    .role(Role::Button)
                                    .aria_label(self.locale.tr("window.close"))
                                    .w(px(controls_w))
                                    .h(px(47.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(t::TEXT_13.size))
                                    .text_color(t::TEXT_2)
                                    .cursor_pointer()
                                    .hover(|s| {
                                        s.bg(t::CAPTION_CLOSE_HOVER).text_color(t::ON_ACCENT)
                                    })
                                    .child(icon_el("x", 13.0, t::TEXT_2))
                                    .on_click(
                                        cx.listener(|_, _, window, _| window.remove_window()),
                                    ),
                            ),
                    ),
            );

        // Dragging comes from the `WindowControlArea::Drag` spacer above. `start_window_move()`
        // is empty on Windows in gpui 0.3.0, so binding it here only rearranged nothing; the
        // language pill keeps its own press handler and stops propagation.
        bar
    }

    // ======================================================================
    // Chapter rail
    // ======================================================================

    fn render_nav(
        &mut self,
        cx: &mut Context<Self>,
        narrow: bool,
        bp: t::Breakpoint,
    ) -> impl IntoElement + use<> {
        let width = t::nav_width(bp);
        let current = self.step;
        let aux = self.aux;
        let steps: [(&'static str, usize); 4] = [
            ("wizard.stepSource", 0),
            ("wizard.stepComponents", 1),
            ("wizard.stepOutput", 2),
            ("wizard.stepBuild", 3),
        ];

        div()
            .w(px(width))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            // The shell's `.rail` padding is `16px 8px 14px` on the 44 wide shells and `14px 6px 10px`
            // where `b01`–`b05` override it, so the top and bottom follow the tier too. The horizontal
            // halves are not set here: each of the three children (head, steps, footer) is stretched
            // into the content box and applies `nav_rail_pad_x` itself, which is what `align-items:
            // stretch` does for `.rail-head`, `.rail-step` and `.rail-foot` in the shell.
            .pt(px(if narrow { 14. } else { 16. }))
            // The shell keeps two bottom paddings: 14 px on the wide rail (`a13:48` `.rail`
            // `padding:16px 8px 14px`) and 10 px where the narrow shells (`b01`–`b05`) override it.
            .pb(px(if narrow { 10. } else { t::NAV_PAD_BOTTOM }))
            .bg(t::BG_RAIL)
            .border_r_1()
            .border_color(t::LINE)
            .child(
                div()
                    // The rail root sets no horizontal padding, so this wrapper owns the rail's own
                    // 8 / 6 (`a13-test.html:48`, `b01-empty.html:104`) and `.rail-head` stacks its
                    // `padding:0 8px 12px` on top of it: the ink starts 16 px wide / 12 px narrow from
                    // the rail's outer edge (`a13-test.html:49`, `b01-empty.html:105`). `.rail` is
                    // `align-items:stretch`, so the head spans what is left — 92 − 8 − 8 − 1 = 75 px
                    // wide, 76 − 6 − 6 − 1 = 63 px narrow (the 1 px is the rail hairline).
                    .w_full()
                    .px(px(t::nav_rail_pad_x(bp)))
                    .child(
                        div()
                            .w_full()
                            .px(px(t::nav_head_pad_x(bp)))
                            // `.rail-head` holds one text node and nothing else (`a13-test.html:176`
                            // is `<div class="rail-head">@@wizard.workflow@@</div>`): no rule under
                            // it, no second child, so the label starts at the padding edge and the
                            // box contributes only its 12 px wide / 8 px narrow bottom.
                            .items_start()
                            .mb(px(t::nav_head_pad_bottom(bp)))
                            .child(
                                div()
                                    // `.rail-head{font-family:var(--font-mono);font-size:10px;
                                    // font-weight:600;color:var(--muted)}` (`a13-test.html:49`), 9 px
                                    // where `b01`–`b05` override it (`b01-empty.html:105`); the wide
                                    // half is the ladder's `TEXT_10`. 44 of 44 shells ask for mono.
                                    // Letter-spacing is `.04em` in 34 shells and `.18em` in the ten
                                    // en/ru ones; GPUI 0.3 has no letter-spacing property (theme.rs).
                                    .font_family(t::FONT_MONO)
                                    .text_size(px(if narrow {
                                        t::NAV_HEAD_SIZE_NARROW
                                    } else {
                                        t::TEXT_10.size
                                    }))
                                    .font_weight(W_SEMI)
                                    .text_color(t::TEXT_MUTED)
                                    .child(self.locale.tr("wizard.workflow")),
                            ),
                    ),
            )
            .children(steps.into_iter().map(|(key, i)| {
                let is_current = aux.is_none() && i == current;
                let is_done = i < current;
                let reachable = self.step_reachable(i);
                let locale = self.locale;
                div()
                    .id(SharedString::from(format!("nav-{i}")))
                    .w_full()
                    // One of the three stretched children that take the rail's own 8 / 6; the
                    // container sets none, so no step inset is counted twice.
                    .px(px(t::nav_rail_pad_x(bp)))
                    .child(
                        div()
                            .id(SharedString::from(format!("nav-step-{i}")))
                            // A screen reader gets the numeral and the step's own name, and the
                            // role says these four are the workflow's tab stops.
                            .role(Role::Tab)
                            .aria_label(format!("{} {}", i + 1, locale.tr(key)))
                            .w_full()
                            .min_h(px(t::nav_step_min_h(bp)))
                            .pl(px(t::nav_step_pad_left(bp)))
                            // v14 bleeds the block to the hairline: width 100% + 8 px, only the
                            // left corners are rounded (radius 14, 12 at Narrow).
                            .mr(px(-t::nav_step_bleed(bp)))
                            .flex()
                            .flex_row()
                            .items_center()
                            .rounded_tl(px(t::nav_step_radius(bp)))
                            .rounded_bl(px(t::nav_step_radius(bp)))
                            // SPEC 8.1: the current step is a soft tint with a 3px cobalt
                            // spine, not a solid cobalt block; plan rows keep the solid fill.
                            .bg(if is_current {
                                t::ACCENT_SOFT
                            } else {
                                t::TRANSPARENT
                            })
                            .when(!reachable, |el| el.opacity(0.5)) // baseline: nav-step-locked
                            .cursor_pointer()
                            .when(!is_current, |el| el.hover(|s| s.bg(t::SURFACE_2)))
                            .child(
                                // The spine spans the whole step box: the shell draws it full height
                                // rather than as a fixed block (was 46 / 56 px).
                                div()
                                    .w(px(t::NAV_CURRENT_BAR))
                                    .self_stretch()
                                    .flex_none()
                                    .when(is_current, |el| el.bg(t::ACCENT)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .items_start()
                                    .justify_center()
                                    .gap(px(t::nav_step_gap(bp)))
                                    .child(
                                        // SPEC 8.1: a bare serif numeral in a 34 px box — no ring,
                                        // no fill, no border; done swaps in a 16 px check glyph.
                                        div()
                                            .size(px(t::NAV_STEP_NO_BOX))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(is_done, |el| {
                                                el.text_size(px(t::NAV_STEP_DONE_ICON))
                                                    .text_color(t::SUCCESS_TEXT)
                                                    .child(icon_el(
                                                        "check",
                                                        t::NAV_STEP_DONE_ICON,
                                                        t::SUCCESS_TEXT,
                                                    ))
                                            })
                                            .when(!is_done, |el| {
                                                el.font_family(self.serif_family())
                                                    // `.rail-step .no` is 600 and
                                                    // `.rail-step.current .no` is 700 (`a13-test.html:51`,
                                                    // `:57`); the narrow shells never touch the weight.
                                                    .font_weight(if is_current {
                                                        W_BOLD
                                                    } else {
                                                        W_SEMI
                                                    })
                                                    // `.rail-step .no`: 25 px (`a13-test.html:51`),
                                                    // 22 px at Narrow (`b01-empty.html:109`).
                                                    .text_size(px(if narrow {
                                                        t::NAV_STEP_NO_SIZE_NARROW
                                                    } else {
                                                        t::TEXT_25.size
                                                    }))
                                                    .text_color(if is_current {
                                                        t::ACCENT
                                                    } else {
                                                        t::TEXT_MUTED
                                                    })
                                                    .child((i + 1).to_string())
                                            }),
                                    )
                                    .child(
                                        div()
                                            // `.rail-step .nm{font-size:12px;font-weight:400;
                                            // line-height:1.3}` (`a13-test.html:54`), 11.5 px narrow
                                            // (`b01-empty.html:110`). The step's own colour is
                                            // `--muted`, `--accent` on the current step; there is no
                                            // `.rail-step.current .nm` weight or colour rule.
                                            .text_size(px(if narrow {
                                                t::NAV_STEP_NM_SIZE_NARROW
                                            } else {
                                                t::TEXT_12.size
                                            }))
                                            .font_weight(W_REG)
                                            .line_height(relative(t::NAV_STEP_NM_LH))
                                            .text_color(if is_current {
                                                t::ACCENT
                                            } else {
                                                t::TEXT_MUTED
                                            })
                                            .child(locale.tr(key)),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.go_step(i, cx))),
                    )
            }))
            .child(
                div()
                    .mt_auto()
                    .w_full()
                    // The footer links sit on the rail's own 8 px wide / 6 px narrow, the same inset
                    // the head wrapper and the step wrapper take (`padding:16px 8px 14px`,
                    // `padding:14px 6px 10px`).
                    .px(px(t::nav_rail_pad_x(bp)))
                    .flex()
                    .flex_col()
                    .items_center()
                    // `.rail-foot{gap:10px}` (`a13-test.html:59`), 6 px at Narrow
                    // (`b01-empty.html:111`).
                    .gap(px(t::nav_foot_gap(bp)))
                    .child(self.nav_link(
                        "settings",
                        "gear",
                        "toolbar.settings",
                        aux == Some(Aux::Settings),
                        bp,
                        cx,
                    ))
                    .child(self.nav_link(
                        "about",
                        "info",
                        "toolbar.about",
                        aux == Some(Aux::About),
                        bp,
                        cx,
                    )),
            )
    }

    fn nav_link(
        &self,
        id: &'static str,
        icon: &'static str,
        key: &'static str,
        active: bool,
        bp: t::Breakpoint,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let locale = self.locale;
        let view = if id == "settings" {
            Aux::Settings
        } else {
            Aux::About
        };
        div()
            .id(SharedString::from(format!("nav-link-{id}")))
            .w_full()
            // Every number below is `.rail-foot .entry`'s: `padding:8px 0; gap:4px;
            // font-size:10.5px` wide (`a13-test.html:60`) and `padding:6px 0; gap:3px;
            // font-size:10px` narrow (`b01-empty.html:112`).
            .py(px(t::nav_entry_pad_y(bp)))
            .rounded(px(10.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(t::nav_entry_gap(bp)))
            // `.entry.active{background:var(--surface);color:var(--accent);
            // box-shadow:var(--shadow-card)}` (`a12-settings.html:141` and the eight shells that share
            // that line): the active entry has a card shadow and no border at all.
            .bg(if active { t::SURFACE } else { t::TRANSPARENT })
            .when(active, |el| el.warm_shadow(t::SHADOW_CARD))
            .text_color(if active { t::ACCENT } else { t::TEXT_MUTED })
            .cursor_pointer()
            .hover(|s| s.bg(if active { t::SURFACE } else { t::SURFACE_2 }))
            .child(icon_el(
                icon,
                16.0,
                if active { t::ACCENT } else { t::TEXT_MUTED },
            ))
            .child(
                div()
                    // `.rail-foot .entry` type: 10.5 px wide (`a13-test.html:60`), 10 px narrow
                    // (`b01-empty.html:112`); no `font-weight` rule in any shell, so 400.
                    .text_size(px(if bp == t::Breakpoint::Narrow {
                        t::NAV_ENTRY_SIZE_NARROW
                    } else {
                        t::TEXT_10_5.size
                    }))
                    .font_weight(W_REG)
                    .child(locale.tr(key)),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.open_aux(view, cx)))
    }

    // ======================================================================
    // Workspace dispatch
    // ======================================================================

    fn render_workspace(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        narrow: bool,
        bp: t::Breakpoint,
    ) -> impl IntoElement + use<> {
        let inner: AnyElement = if self.weights_demo {
            self.render_weights().into_any_element()
        } else if let Some(aux) = self.aux {
            match aux {
                Aux::Settings => self.render_settings(cx, narrow).into_any_element(),
                Aux::About => self.render_about(cx).into_any_element(),
                Aux::Test => self.render_test(cx, narrow).into_any_element(),
            }
        } else {
            match self.step {
                0 => self.render_source(window, cx, narrow).into_any_element(),
                1 => self.render_plans(window, cx, narrow, bp).into_any_element(),
                2 => self.render_review(cx, narrow).into_any_element(),
                _ => self.render_build(window, cx, narrow, bp).into_any_element(),
            }
        };
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().w_full().flex().child(inner))
            .child(self.render_command_bar(cx, narrow, bp))
    }

    /// Dev-only page: the same line at 500 / 600 / 700 in both shipped families.
    /// Answers whether the text pipeline resolves weights to the static faces.
    fn render_weights(&self) -> impl IntoElement + use<> {
        let sample = "BanaPE 简体中文 가나다 500";
        let mut column = div()
            .size_full()
            .bg(t::BG)
            .p(px(32.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .font_family(self.sans_family())
                    .font_weight(W_SEMI)
                    .text_size(px(t::TEXT_12_5.size))
                    .text_color(t::TEXT_MUTED)
                    .child(
                        "WEIGHTS 500 / 600 / 700 — Noto Serif SC + Noto Sans SC (static instances)",
                    ),
            );
        for (weight, label) in [(W_MED, "500"), (W_SEMI, "600"), (W_BOLD, "700")] {
            column = column
                .child(
                    div()
                        .font_family(self.serif_family())
                        .font_weight(weight)
                        .text_size(px(t::TEXT_40.size))
                        .child(s2(format!("{label} — {sample}"))),
                )
                .child(
                    div()
                        .font_family(self.sans_family())
                        .font_weight(weight)
                        .text_size(px(t::TEXT_26.size))
                        .child(s2(format!("{label} — {sample}"))),
                );
        }
        column
    }
    // ---------- editorial spread frame ----------

    // The spread takes one argument per editorial slot (chapter, step, title, description, stage)
    // because each screen fills them in a different order; a struct here would only move the names.
    #[allow(clippy::too_many_arguments)]
    fn spread(
        &self,
        cx: &mut Context<Self>,
        narrow: bool,
        tree_mode: bool,
        chapter_no: &'static str,
        current: usize,
        title_key: &'static str,
        desc: String,
        stage: AnyElement,
    ) -> impl IntoElement + use<> {
        let locale = self.locale;
        let step_of = locale.trf(
            "wizard.stepOf",
            &[("current", &current.to_string()), ("total", "4")],
        );
        let head = if narrow {
            // SPEC 4.3: at <=920 the spread head collapses to one 52 px row — eyebrow with a
            // 14x2 cobalt rule, the title, and the chapter block on the right — closed by a
            // hairline. The description paragraph is dropped instead of squeezed.
            div()
                .w_full()
                .flex_none()
                .min_h(px(t::SPREAD_HEAD_MIN_H_NARROW))
                .px(px(t::SPREAD_HEAD_PAD_NARROW_X))
                .py(px(t::SPREAD_HEAD_PAD_NARROW_Y))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .bg(t::BG)
                .border_b_1()
                .border_color(t::LINE_SOFT)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(t::EYEBROW_GAP_NARROW))
                        .min_w_0()
                        .child(
                            div()
                                .w(px(t::EYEBROW_RULE_NARROW))
                                .h(px(2.))
                                .flex_none()
                                .bg(t::ACCENT),
                        )
                        .child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .text_size(px(t::NARROW_EYEBROW))
                                .font_weight(W_SEMI)
                                .text_color(t::ACCENT)
                                .child(step_of),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .font_family(self.serif_family())
                                .font_weight(W_SEMI)
                                .text_size(px(t::SPREAD_TITLE_SIZE_NARROW))
                                .line_height(px(t::SPREAD_TITLE_SIZE_NARROW * 1.15))
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(self.headline(title_key)),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_end()
                        .child(
                            div()
                                .text_size(px(t::NARROW_SPREAD_CHAPTER_CAPTION))
                                .font_weight(W_SEMI)
                                .text_color(t::TEXT_MUTED)
                                .child("CHAPTER"),
                        )
                        .child(
                            div()
                                .font_family(self.serif_family())
                                .font_weight(W_BOLD)
                                .text_size(px(t::NARROW_SPREAD_CHAPTER_NO))
                                .line_height(px(t::NARROW_SPREAD_CHAPTER_NO))
                                .text_color(t::CHAPTER_INK)
                                .child(chapter_no),
                        ),
                )
        } else if tree_mode {
            div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .px(px(24.))
                .py(px(11.))
                .bg(t::BG)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(18.)).h(px(2.)).bg(t::ACCENT))
                        .child(
                            div()
                                .font_family(self.serif_family())
                                .font_weight(W_SEMI)
                                .text_size(px(if narrow {
                                    t::TREE_PAGE_TITLE
                                } else {
                                    t::SPREAD_TITLE_SIZE
                                }))
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(self.headline(title_key)),
                        ),
                )
                .child(
                    div()
                        .font_family(self.serif_family())
                        .font_weight(W_BOLD)
                        .text_size(px(if narrow {
                            t::NARROW_TREE_CHAPTER_NO
                        } else {
                            t::TREE_CHAPTER_NO_SIZE
                        }))
                        .text_color(t::CHAPTER_INK)
                        .child(chapter_no),
                )
        } else {
            div()
                .w(px(330.))
                .h_full()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(12.))
                .px(px(34.))
                .pt(px(34.))
                .pb(px(22.))
                .bg(t::BG)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(18.)).h(px(2.)).bg(t::ACCENT))
                        .child(
                            div()
                                .text_size(px(t::TEXT_11.size))
                                .font_weight(W_SEMI)
                                .text_color(t::ACCENT)
                                .child(locale.trf(
                                    "wizard.stepOf",
                                    &[("current", &current.to_string()), ("total", "4")],
                                )),
                        ),
                )
                .child(
                    div()
                        .font_family(self.serif_family())
                        .font_weight(W_SEMI)
                        .text_size(px(t::SPREAD_TITLE_SIZE))
                        .line_height(px(48.))
                        .child(self.headline(title_key)),
                )
                .child(
                    div()
                        .text_size(px(t::TEXT_14.size))
                        .line_height(relative(1.72))
                        .text_color(t::TEXT_2)
                        .child(desc),
                )
                .child(
                    div()
                        .mt_auto()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(div().size(px(5.)).bg(t::ACCENT))
                                .child(
                                    div()
                                        .text_size(px(t::TEXT_10.size))
                                        .font_weight(W_SEMI)
                                        .text_color(t::TEXT_MUTED)
                                        .child("CHAPTER"),
                                ),
                        )
                        .child(chapter_numeral(chapter_no, 148.)),
                )
        };

        let spread = div()
            .flex()
            .when(narrow || tree_mode, |el| el.flex_col())
            .size_full()
            .child(head)
            .child(
                div()
                    .id("spread-body")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .bg(t::BG_RAIL)
                    .when(!narrow && !tree_mode, |el| {
                        el.border_l_1().border_color(t::LINE_SOFT)
                    })
                    .px(px(if narrow { 18. } else { 30. }))
                    .pt(px(if narrow {
                        14.
                    } else if tree_mode {
                        8.
                    } else {
                        24.
                    }))
                    .pb(px(if narrow {
                        14.
                    } else if tree_mode {
                        8.
                    } else {
                        22.
                    }))
                    // SPEC 4.3: at <=920 the body scrolls instead of clipping whatever does
                    // not fit above the command tray.
                    .when(narrow, |el| el.overflow_y_scroll())
                    .when(!narrow, |el| el.overflow_hidden())
                    .child(stage),
            );
        let _ = cx;
        div().size_full().child(spread)
    }

    fn centered(stage: AnyElement, narrow: bool) -> AnyElement {
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .max_w(px(840.))
            .mx_auto()
            .flex()
            .flex_col()
            .when(!narrow, |el| el.justify_center())
            .gap_3()
            .id("centered-stage")
            .overflow_y_scroll()
            .child(stage)
            .into_any_element()
    }

    // ======================================================================
    // Step 1 — installation source
    // ======================================================================

    fn render_source(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        narrow: bool,
    ) -> impl IntoElement + use<> {
        let locale = self.locale;
        let stage: AnyElement = if self.wim.is_none() && !self.wim_error {
            card()
                // SPEC 5.x: the empty drop card is the one card that is not pure white.
                .bg(t::SURFACE_DROP)
                .p(px(40.))
                .items_center()
                .gap_4()
                .child(
                    div()
                        .size(px(64.))
                        .rounded(px(999.))
                        .bg(t::ACCENT)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(t::ON_ACCENT)
                        .child(icon_el("folder", 24.0, t::ON_ACCENT)),
                )
                .child(
                    div()
                        .font_family(self.serif_family())
                        .font_weight(W_SEMI)
                        .text_size(px(t::TEXT_20.size))
                        .child(locale.tr("wizard.emptySourceTitle")),
                )
                .child(
                    div()
                        .max_w(px(480.))
                        .text_center()
                        .text_size(px(t::TEXT_12_5.size))
                        .line_height(relative(1.65))
                        .text_color(t::TEXT_2)
                        .child(locale.tr("wizard.emptySourceDesc")),
                )
                .child(
                    div()
                        .id("pick-source-empty")
                        .role(Role::Button)
                        .aria_label(locale.tr("wizard.pickSourceBtn"))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.pick_source_folder(cx)))
                        .child(primary_btn(
                            s2(locale.tr("wizard.pickSourceBtn")),
                            narrow,
                            true,
                        )),
                )
                .into_any_element()
        } else if self.wim_error {
            let (bg, ink) = notice_colors();
            card()
                .p(px(22.))
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px(px(12.))
                        .py(px(10.))
                        .rounded(px(10.))
                        .bg(bg)
                        .text_color(ink)
                        .text_size(px(t::TEXT_12_5.size))
                        // 3.6: a missing-file notice is information, not a failure, so it
                        // carries the info mark rather than a cross.
                        .child(icon_el("info", 13.0, ink))
                        .child(self.source_notice()),
                )
                .child(
                    div()
                        .id("pick-source-error")
                        .role(Role::Button)
                        .aria_label(locale.tr("wizard.pickSourceBtn"))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.pick_source_folder(cx)))
                        .child(primary_btn(
                            s2(locale.tr("wizard.pickSourceBtn")),
                            narrow,
                            true,
                        )),
                )
                .into_any_element()
        } else {
            let wim = self.wim.clone().unwrap();
            let images = wim.images;
            let boot_index = self.boot_index;
            let info = locale.trf(
                "pages.source.detected",
                &[
                    ("filename", wim.filename.as_str()),
                    ("version", wim.version.as_str()),
                    ("size", wim.size.as_str()),
                ],
            );
            let ready = card()
                .p(px(22.))
                .gap_4()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .size(px(40.))
                                .rounded(px(999.))
                                .bg(t::SUCCESS_BG)
                                .border_1()
                                .border_color(t::SUCCESS_BORDER)
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(t::SUCCESS_TEXT)
                                .font_weight(W_BOLD)
                                .child(icon_el("check", 20.0, t::SUCCESS_TEXT)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .flex_1()
                                .child(
                                    div()
                                        .font_family(self.serif_family())
                                        .font_weight(W_SEMI)
                                        .text_size(px(t::TEXT_19.size))
                                        .child(locale.tr("wizard.sourceReadyTitle")),
                                )
                                .child(
                                    div()
                                        .text_size(px(t::TEXT_12_5.size))
                                        .text_color(t::TEXT_2)
                                        .child(info),
                                ),
                        )
                        .child(
                            div()
                                .id("source-change")
                                .role(Role::Button)
                                .aria_label(locale.tr("wizard.change"))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| this.pick_source_folder(cx)))
                                .child(secondary_btn(
                                    s2(locale.tr("wizard.change")),
                                    30.,
                                    12.,
                                    12.5,
                                    10.,
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .when(narrow, |el| el.flex_col())
                        .rounded(px(10.))
                        .border_1()
                        .border_color(t::LINE_SOFT)
                        .bg(t::FIELD_INSET)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .p(px(12.))
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(t::TEXT_11.size))
                                        .text_color(t::TEXT_MUTED)
                                        .child(locale.tr("pages.source.pathLabel")),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .font_family(t::FONT_MONO)
                                        .text_size(px(t::TEXT_12_5.size))
                                        .font_weight(W_MED)
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(s2(self.source_folder.clone())),
                                ),
                        )
                        .child(if narrow {
                            div().flex_none().w_full().h(px(1.)).bg(t::LINE_SOFT)
                        } else {
                            div().flex_none().w(px(1.)).bg(t::LINE_SOFT)
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .p(px(12.))
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(t::TEXT_11.size))
                                        .text_color(t::TEXT_MUTED)
                                        .child(locale.tr("pages.source.bootIndex")),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_size(px(t::TEXT_12_5.size))
                                        .font_weight(W_MED)
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(s2(format!(
                                            "{} / {}",
                                            locale.trf(
                                                "pages.source.image",
                                                &[("index", &boot_index.to_string())]
                                            ),
                                            images
                                        ))),
                                ),
                        ),
                );

            let adv_body = if self.show_advanced {
                div()
                    .flex()
                    .flex_col()
                    .border_t_1()
                    .border_color(t::LINE_SOFT)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .px(px(18.))
                            .py(px(14.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(t::TEXT_12_5.size))
                                            .font_weight(W_SEMI)
                                            .child(locale.tr("pages.source.bootIndex")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(t::TEXT_11_5.size))
                                            .text_color(t::TEXT_MUTED)
                                            .child(locale.tr("wizard.bootIndexHelp")),
                                    ),
                            )
                            .child(
                                div()
                                    .id("boot-index")
                                    .h(px(36.))
                                    .px(px(12.))
                                    .rounded(px(10.))
                                    .border_1()
                                    .border_color(t::LINE_INPUT)
                                    .bg(t::SURFACE)
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_size(px(t::TEXT_12_5.size))
                                    .cursor_pointer()
                                    .child(s2(locale.trf(
                                        "pages.source.image",
                                        &[("index", &boot_index.to_string())],
                                    )))
                                    .child(icon_el("chevron", 12.0, t::TEXT_2))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.boot_index = if this.boot_index >= images {
                                            1
                                        } else {
                                            this.boot_index + 1
                                        };
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .px(px(18.))
                            .py(px(14.))
                            .border_t_1()
                            .border_color(t::LINE_SOFT)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(t::TEXT_12_5.size))
                                            .font_weight(W_SEMI)
                                            .child(locale.tr("pages.source.adkPathLabel")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(t::TEXT_11_5.size))
                                            .text_color(t::TEXT_MUTED)
                                            .child(locale.tr("wizard.adkEnvNote")),
                                    ),
                            )
                            .child(
                                div()
                                    .id("adv-open-settings")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_aux(Aux::Settings, cx)
                                    }))
                                    // `wizard.goSettings` has no box in the shell (0 hits across the
                                    // 45 templates), so there is no shell height or padding to copy.
                                    // 32 / 12 / 12 is exactly what this call site rendered before the
                                    // split. Ledger 248 sunset clause: the design side rules, and
                                    // nothing is invented here in the meantime.
                                    .child(secondary_btn(
                                        s2(locale.tr("wizard.goSettings")),
                                        32.,
                                        12.,
                                        12.,
                                        10.,
                                    )),
                            ),
                    )
                    .into_any_element()
            } else {
                div().into_any_element()
            };

            let adv = div()
                .flex()
                .flex_col()
                // `.adv{...background:var(--bg-rail);border:1px solid var(--line);
                // border-radius:12px;box-shadow:var(--shadow-card)}` (`a03-source.html:110`).
                .bg(t::BG_RAIL)
                .border_1()
                .border_color(t::LINE)
                .rounded(px(t::RADIUS_INSET))
                .warm_shadow(t::SHADOW_CARD)
                .overflow_hidden()
                .child(
                    div()
                        .id("adv-toggle")
                        // `.adv{display:flex;align-items:center;gap:10px;height:48px;
                        // padding:0 16px}` (`a03-source.html:110`): the shell draws one fixed row.
                        // The expandable body below it is product-only, so the 48 px governs the row,
                        // not the card.
                        .h(px(t::ADV_H))
                        .px(px(16.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .cursor_pointer()
                        .hover(|s| s.bg(t::SURFACE_2))
                        .child(div().text_color(t::TEXT_MUTED).child(icon_el(
                            "list",
                            15.0,
                            t::TEXT_MUTED,
                        )))
                        .child(
                            div()
                                // `.adv .t{font-size:12.5px;font-weight:600;color:var(--ink-2)}`
                                // (`a03-source.html:111`).
                                .text_size(px(t::TEXT_12_5.size))
                                .font_weight(W_SEMI)
                                .text_color(t::TEXT_2)
                                .child(locale.tr("wizard.advancedOptions")),
                        )
                        .child(
                            div()
                                // `.adv .d{font-size:12.5px;color:var(--muted)}`
                                // (`a03-source.html:112`).
                                .text_size(px(t::TEXT_12_5.size))
                                .text_color(t::TEXT_MUTED)
                                .child(locale.tr("wizard.advancedNote")),
                        )
                        .child(div().ml_auto().text_color(t::TEXT_MUTED).child(
                            if self.show_advanced {
                                icon_el("chevron", 15.0, t::TEXT_MUTED)
                            } else {
                                icon_el("chevronRight", 15.0, t::TEXT_MUTED)
                            },
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_advanced = !this.show_advanced;
                            cx.notify();
                        })),
                )
                .child(adv_body);

            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(ready)
                .child(adv)
                .into_any_element()
        };

        // A replaced ISO whose silent detach was refused is still attached: step 1 says so
        // above the card, in the same notice tokens A04 measures (ERROR_BG / ERROR_TEXT, info
        // mark) — this UI has one notice shape, the error bar; there is no separate warn bar.
        // The copy key ships from design; while it is missing, `detach_notice` returns None
        // and the bar is skipped instead of printing the raw key.
        let (bg, ink) = notice_colors();
        let stage: AnyElement = match self.detach_notice() {
            Some(text) => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px(px(12.))
                        .py(px(10.))
                        .rounded(px(10.))
                        .bg(bg)
                        .text_color(ink)
                        .text_size(px(t::TEXT_12_5.size))
                        .child(icon_el("info", 13.0, ink))
                        .child(text),
                )
                .child(stage)
                .into_any_element(),
            None => stage,
        };

        self.spread(
            cx,
            narrow,
            false,
            "01",
            1,
            "wizard.sourceTitle",
            locale.tr("wizard.sourceDesc"),
            Self::centered(stage, narrow),
        )
    }

    // ======================================================================
    // Step 2 — feature plans + component tree
    // ======================================================================

    fn render_plans(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        narrow: bool,
        bp: t::Breakpoint,
    ) -> impl IntoElement + use<> {
        let locale = self.locale;
        let matched = self.matched_preset();
        let show_custom = self.show_custom;

        let presets_el = if show_custom {
            div()
                .flex()
                // `.chips{margin-top:7px;display:flex;gap:12px}` (`a07-tree.html:107`); the row's
                // `margin-top` is not replicated here because the parent column already spaces it.
                .gap(px(t::CHIPS_GAP))
                .w_full()
                .children(self.presets.iter().map(|p| {
                    let selected = matched == p.id;
                    let pid = p.id;
                    let count = p.ids.len();
                    div()
                        .id(SharedString::from(format!("plan-chip-{pid}")))
                        // `.chip-plan{flex:1;height:44px;...;gap:10px;padding:0 14px}` in every wide
                        // shell (`a07-tree.html:108`); `height:36px;padding:0 10px;gap:8px;
                        // min-width:0` at narrow (`b02-tree.html:208`).
                        .flex_1()
                        .h(px(t::chip_plan_h(bp)))
                        .px(px(t::chip_plan_pad_x(bp)))
                        .gap(px(t::chip_plan_gap(bp)))
                        .rounded(px(t::RADIUS_INSET))
                        .border_1()
                        .border_color(if selected { t::ACCENT } else { t::LINE })
                        .bg(if selected { t::ACCENT } else { t::SURFACE })
                        .warm_shadow(t::SHADOW_CARD)
                        .when(narrow, |el| el.min_w_0())
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .child(icon_el(
                            p.icon,
                            15.0,
                            if selected { t::ON_ACCENT } else { t::ACCENT },
                        ))
                        .child(
                            div()
                                // `.chip-plan .nm{font-size:12.5px;font-weight:600;color:var(--ink)}`
                                // (`a07-tree.html:110`): the body family, so no serif here; 11.5 px
                                // with nowrap + hidden overflow at narrow (`b02-tree.html:209`).
                                .flex_1()
                                .min_w_0()
                                .font_weight(W_SEMI)
                                .text_size(px(if narrow {
                                    t::TEXT_11_5.size
                                } else {
                                    t::TEXT_12_5.size
                                }))
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(if selected { t::ON_ACCENT } else { t::TEXT })
                                .child(locale.tr(p.name_key)),
                        )
                        .child(
                            // `.chip-plan .cnt{margin-left:auto;flex:none;white-space:nowrap;
                            // height:20px;padding:0 7px;border-radius:7px;background:var(--surface-2);
                            // color:var(--ink-2);font-size:11.5px;font-weight:600}`
                            // (`a07-tree.html:111`). The narrow shells do not override the pill, so it
                            // stays visible at both tiers.
                            div()
                                .ml_auto()
                                .flex_none()
                                .h(px(t::CHIP_PLAN_CNT_H))
                                .px(px(t::CHIP_PLAN_CNT_PAD_X))
                                .rounded(px(t::RADIUS_CHIP))
                                // Selected chips are product-only (no `.chip-plan.on` in any shell), so
                                // the wash follows the plan card's white-on-cobalt rule.
                                .bg(if selected {
                                    t::ON_ACCENT_16
                                } else {
                                    t::SURFACE_2
                                })
                                .flex()
                                .items_center()
                                .whitespace_nowrap()
                                .text_size(px(t::TEXT_11_5.size))
                                .font_weight(W_SEMI)
                                .text_color(if selected { t::ON_ACCENT } else { t::TEXT_2 })
                                .child(s2(locale.trf(
                                    "wizard.summaryComponents",
                                    &[("count", &count.to_string())],
                                ))),
                        )
                        .child(
                            // `.chip-plan .radio{width:18px;height:18px;margin-left:10px;
                            // border-radius:50%;border:1.5px solid var(--line-strong);
                            // background:var(--surface);flex:none}` (`a07-tree.html:112`), an empty rim
                            // with no dot; the selected look is product-only as above.
                            div()
                                .flex_none()
                                .ml(px(t::CHIP_PLAN_RADIO_ML))
                                .size(px(t::CHIP_PLAN_RADIO))
                                .rounded(px(t::CHIP_PLAN_RADIO / 2.0))
                                .border(px(t::CHIP_PLAN_RADIO_BORDER))
                                .border_color(if selected {
                                    t::ON_ACCENT
                                } else {
                                    t::LINE_STRONG
                                })
                                .bg(if selected { t::ON_ACCENT } else { t::SURFACE }),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.apply_preset(pid, cx)))
                }))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(if narrow {
                    t::PLAN_LIST_GAP_NARROW
                } else {
                    t::PLAN_LIST_GAP
                }))
                .w_full()
                .children(self.presets.iter().enumerate().map(|(idx, p)| {
                    let selected = matched == p.id;
                    let pid = p.id;
                    let count = p.ids.len();
                    let size = count * data::MB_PER_COMPONENT;
                    let meta = locale.trf(
                        "wizard.planMeta",
                        &[("count", &count.to_string()), ("size", &size.to_string())],
                    );
                    let highlights: Vec<SharedString> = p
                        .highlights
                        .iter()
                        .take(3)
                        .map(|id| s2(locale.comp_name(id)))
                        .collect();
                    let more = p.highlights.len().saturating_sub(3);

                    // Selected-row washes come from `.plan.selected` (a05-plans.html:113-120):
                    // tags and the icon tile sit on white at 16 %, ink on the cobalt slab is
                    // `--on-accent`.
                    let tag_bg = if selected {
                        t::ON_ACCENT_16
                    } else {
                        t::SURFACE_2
                    };
                    let tag_fg = if selected { t::ON_ACCENT } else { t::TEXT_2 };

                    div()
                        .id(SharedString::from(format!("plan-{pid}")))
                        .relative()
                        .w_full()
                        .min_h(px(if narrow {
                            t::PLAN_MIN_H_NARROW
                        } else {
                            t::PLAN_MIN_H
                        }))
                        .pt(px(if narrow {
                            t::PLAN_PAD_TOP_NARROW
                        } else {
                            t::PLAN_PAD_TOP
                        }))
                        .pb(px(if narrow {
                            t::PLAN_PAD_BOTTOM_NARROW
                        } else {
                            t::PLAN_PAD_BOTTOM
                        }))
                        .pr(px(if narrow {
                            t::PLAN_PAD_RIGHT_NARROW
                        } else {
                            t::PLAN_PAD_RIGHT
                        }))
                        .pl(px(if narrow {
                            t::PLAN_PAD_LEFT_NARROW
                        } else {
                            t::PLAN_PAD_LEFT
                        }))
                        .flex()
                        .items_center()
                        .rounded(px(if narrow {
                            t::NAV_STEP_RADIUS_NARROW
                        } else {
                            t::RADIUS
                        }))
                        .border_1()
                        .border_color(if selected { t::ACCENT } else { t::LINE })
                        .bg(if selected { t::ACCENT } else { t::SURFACE })
                        .warm_shadow(if selected {
                            t::SHADOW_RAISE
                        } else {
                            t::SHADOW_CARD
                        })
                        .cursor_pointer()
                        .when(!selected, |el| el.hover(|s| s.bg(t::SURFACE_2)))
                        // `.plan.selected` carries background, border-color and `--shadow-raise`
                        // (`a05-plans.html:113`) and nothing else: the white spine this row used to
                        // draw has no shell element (decision 304) and is gone.
                        .child(
                            div()
                                .w(px(if narrow {
                                    t::PLAN_NO_W_NARROW
                                } else {
                                    t::PLAN_NO_W
                                }))
                                .flex_none()
                                .whitespace_nowrap()
                                .font_family(self.serif_family())
                                .font_weight(W_SEMI)
                                .text_size(px(if narrow {
                                    t::PLAN_NO_SIZE_NARROW
                                } else {
                                    t::PLAN_NO_SIZE
                                }))
                                .text_color(if selected { t::ON_ACCENT } else { t::TEXT })
                                .child(format!("{:02}", idx + 1)),
                        )
                        .child(
                            div()
                                .size(px(if narrow {
                                    t::PLAN_TILE_NARROW
                                } else {
                                    t::PLAN_TILE
                                }))
                                .flex_none()
                                .rounded(px(if narrow {
                                    t::PLAN_TILE_RADIUS_NARROW
                                } else {
                                    t::PLAN_TILE_RADIUS
                                }))
                                .bg(if selected {
                                    t::ON_ACCENT_16
                                } else {
                                    t::ACCENT_SOFT
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon_el(
                                    p.icon,
                                    if narrow {
                                        t::PLAN_TILE_ICON_NARROW
                                    } else {
                                        t::PLAN_TILE_ICON
                                    },
                                    if selected { t::ON_ACCENT } else { t::ACCENT },
                                )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .ml(px(if narrow {
                                    t::PLAN_MAIN_ML_NARROW
                                } else {
                                    t::PLAN_MAIN_ML
                                }))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .font_family(self.serif_family())
                                                .font_weight(W_SEMI)
                                                .text_size(px(if narrow {
                                                    t::PLAN_NAME_SIZE_NARROW
                                                } else {
                                                    t::PLAN_NAME_SIZE
                                                }))
                                                .text_color(if selected {
                                                    t::ON_ACCENT
                                                } else {
                                                    t::TEXT
                                                })
                                                .child(locale.tr(p.name_key)),
                                        )
                                        .when(p.recommended, |el| {
                                            el.child(
                                                div()
                                                    .px(px(8.))
                                                    .h(px(19.))
                                                    .rounded(px(999.))
                                                    .bg(if selected {
                                                        t::ON_ACCENT
                                                    } else {
                                                        t::ACCENT
                                                    })
                                                    .text_color(if selected {
                                                        t::ACCENT
                                                    } else {
                                                        t::ON_ACCENT
                                                    })
                                                    .text_size(px(t::TEXT_10_5.size))
                                                    .font_weight(W_BOLD)
                                                    .flex()
                                                    .items_center()
                                                    .child(locale.tr("wizard.planRecommended")),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .mt(px(t::PLAN_DESC_MT))
                                        .text_size(px(t::TEXT_12_5.size))
                                        .line_height(relative(if narrow {
                                            t::PLAN_DESC_LH_NARROW
                                        } else {
                                            t::PLAN_DESC_LH
                                        }))
                                        // `.plan.selected .plan-desc{color:rgba(255,255,255,.82)}`
                                        // (`a05-plans.html:115`); unselected is `--muted`.
                                        .text_color(if selected {
                                            t::ON_ACCENT_82
                                        } else {
                                            t::TEXT_MUTED
                                        })
                                        .when(!narrow, |el| el.max_w(px(t::PLAN_DESC_MAX_W)))
                                        .when(narrow, |el| el.whitespace_nowrap().text_ellipsis())
                                        .child(locale.tr(p.desc_key)),
                                )
                                .child(
                                    div()
                                        .mt(px(if narrow {
                                            t::PLAN_TAGS_MT_NARROW
                                        } else {
                                            t::PLAN_TAGS_MT
                                        }))
                                        .flex()
                                        .items_center()
                                        .gap(px(if narrow {
                                            t::PLAN_TAGS_GAP_NARROW
                                        } else {
                                            t::PLAN_TAGS_GAP
                                        }))
                                        .children(highlights.into_iter().map(move |name| {
                                            div()
                                                .px(px(if narrow {
                                                    t::PLAN_TAG_PAD_X_NARROW
                                                } else {
                                                    t::PLAN_TAG_PAD_X
                                                }))
                                                .h(px(if narrow {
                                                    t::PLAN_TAG_H_NARROW
                                                } else {
                                                    t::PLAN_TAG_H
                                                }))
                                                .rounded(px(if narrow {
                                                    t::PLAN_TAG_RADIUS_NARROW
                                                } else {
                                                    t::PLAN_TAG_RADIUS
                                                }))
                                                .bg(tag_bg)
                                                .text_color(tag_fg)
                                                .text_size(px(t::TEXT_11_5.size))
                                                .font_weight(W_MED)
                                                .flex()
                                                .items_center()
                                                .child(name)
                                        }))
                                        // The shell's count is one more `.tag`
                                        // (`a05-plans.html:195`, `<span class="tag">+1</span>`),
                                        // not a dashed placeholder box.
                                        .when(more > 0, |el| {
                                            el.child(
                                                div()
                                                    .px(px(if narrow {
                                                        t::PLAN_TAG_PAD_X_NARROW
                                                    } else {
                                                        t::PLAN_TAG_PAD_X
                                                    }))
                                                    .h(px(if narrow {
                                                        t::PLAN_TAG_H_NARROW
                                                    } else {
                                                        t::PLAN_TAG_H
                                                    }))
                                                    .rounded(px(if narrow {
                                                        t::PLAN_TAG_RADIUS_NARROW
                                                    } else {
                                                        t::PLAN_TAG_RADIUS
                                                    }))
                                                    .bg(tag_bg)
                                                    .text_color(tag_fg)
                                                    .text_size(px(t::TEXT_11_5.size))
                                                    .font_weight(W_MED)
                                                    .flex()
                                                    .items_center()
                                                    .child(s2(format!("+{more}"))),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            // `.plan-fact` owns a fixed 142 px box: the three cards' numbers stay
                            // in one column (decision 43.1) and 142 still holds ru's 133.8 line.
                            div()
                                .flex_none()
                                .w(px(if narrow {
                                    t::PLAN_FACT_W_NARROW
                                } else {
                                    t::PLAN_FACT_W
                                }))
                                .when(narrow, |el| el.max_w(px(t::PLAN_META_MAX_W_NARROW)))
                                .flex()
                                .items_center()
                                .justify_end()
                                .whitespace_nowrap()
                                .text_size(px(if narrow {
                                    t::NARROW_PLAN_META
                                } else {
                                    t::TEXT_12.size
                                }))
                                .font_weight(W_SEMI)
                                .text_color(if selected { t::ON_ACCENT } else { t::TEXT_2 })
                                .child(meta),
                        )
                        .child(
                            // `.radio`: 20 px rim of 1.5 px; the selected row fills it white and
                            // draws the 12 px check inside.
                            div()
                                .flex_none()
                                .ml(px(if narrow {
                                    t::PLAN_TRAIL_ML_NARROW
                                } else {
                                    t::PLAN_TRAIL_ML
                                }))
                                .size(px(if narrow {
                                    t::PLAN_RADIO_NARROW
                                } else {
                                    t::PLAN_RADIO
                                }))
                                .rounded(px(999.))
                                .border(px(if narrow {
                                    t::PLAN_RADIO_BORDER_NARROW
                                } else {
                                    t::PLAN_RADIO_BORDER
                                }))
                                .border_color(if selected {
                                    t::ON_ACCENT
                                } else {
                                    t::LINE_STRONG
                                })
                                .bg(if selected { t::ON_ACCENT } else { t::SURFACE })
                                .flex()
                                .items_center()
                                .justify_center()
                                // Check and enter arrow come from icons.json: the bundled
                                // subsets carry neither glyph.
                                .when(selected, |el| {
                                    el.child(icon_el(
                                        "check",
                                        if narrow {
                                            t::PLAN_RADIO_CHECK_NARROW
                                        } else {
                                            t::PLAN_RADIO_CHECK
                                        },
                                        t::ACCENT,
                                    ))
                                }),
                        )
                        .child(
                            div()
                                .flex_none()
                                .ml(px(if narrow {
                                    t::PLAN_TRAIL_ML_NARROW
                                } else {
                                    t::PLAN_TRAIL_ML
                                }))
                                .size(px(if narrow {
                                    t::PLAN_ENTER_NARROW
                                } else {
                                    t::PLAN_ENTER
                                }))
                                .rounded(px(999.))
                                .bg(if selected {
                                    t::ON_ACCENT
                                } else {
                                    t::TRANSPARENT
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon_el(
                                    "arrowRight",
                                    if narrow {
                                        t::PLAN_ENTER_ICON_NARROW
                                    } else {
                                        t::PLAN_ENTER_ICON
                                    },
                                    if selected { t::ACCENT } else { t::TEXT_MUTED },
                                )),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.apply_preset(pid, cx)))
                }))
                .into_any_element()
        };

        let custom_notice = if matched == "custom" {
            div()
                .flex()
                .items_center()
                .gap_2()
                .px(px(12.))
                .py(px(9.))
                .rounded(px(10.))
                .border_1()
                .border_color(t::ACCENT_SOFT_BORDER)
                .bg(t::ACCENT_SOFT)
                .text_size(px(t::TEXT_12_5.size))
                .text_color(t::ACCENT_DEEP)
                .child(icon_el("dot", 8.0, t::ACCENT_DEEP))
                .child(div().flex_1().child(locale.tr("wizard.planCustomNote")))
                .child(
                    div()
                        .id("reset-plan")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.apply_preset("daily", cx)))
                        .child(
                            div()
                                .text_size(px(t::TEXT_12_5.size))
                                .font_weight(W_SEMI)
                                .text_color(t::ACCENT)
                                .child(locale.tr("wizard.resetPlan")),
                        ),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let custom_bar = div()
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .child(
                div()
                    .id("custom-toggle")
                    .h(px(40.))
                    .px(px(14.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(if show_custom {
                        t::ACCENT
                    } else {
                        t::LINE_INPUT
                    })
                    .bg(t::SURFACE)
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(|s| s.border_color(t::LINE_INPUT_HOVER))
                    .child(
                        div()
                            .text_size(px(t::TEXT_13.size))
                            .font_weight(W_SEMI)
                            .child(locale.tr(if show_custom {
                                "wizard.customToggleHide"
                            } else {
                                "wizard.customToggleShow"
                            })),
                    )
                    .child(
                        div()
                            .px(px(8.))
                            .h(px(20.))
                            .rounded(px(999.))
                            .bg(t::ACCENT_SOFT)
                            .text_color(t::ACCENT)
                            .text_size(px(t::TEXT_11_5.size))
                            .font_weight(W_SEMI)
                            .flex()
                            .items_center()
                            .child(s2(locale.trf(
                                "wizard.summaryComponents",
                                &[("count", &self.enabled_count().to_string())],
                            ))),
                    )
                    .child(div().text_color(t::TEXT_MUTED).child(if show_custom {
                        icon_el("chevron", 12.0, t::TEXT_MUTED)
                    } else {
                        icon_el("chevronRight", 12.0, t::TEXT_MUTED)
                    }))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_custom = !this.show_custom;
                        if this.show_custom {
                            window.focus(&this.search_focus, cx);
                        }
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(t::TEXT_12_5.size))
                    .text_color(t::TEXT_MUTED)
                    .child(locale.tr("wizard.customToggleNote")),
            );

        let stage: AnyElement = if show_custom {
            let tree_panel = self.render_tree(window, cx);
            let detail_panel = self.render_detail(cx, bp);
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .gap_2()
                .child(presets_el)
                .child(custom_notice)
                .child(custom_bar)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .gap_3()
                        .child(tree_panel)
                        .child(detail_panel),
                )
                .into_any_element()
        } else {
            Self::centered(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(presets_el)
                    .child(custom_notice)
                    .child(custom_bar)
                    .into_any_element(),
                narrow,
            )
        };

        self.spread(
            cx,
            narrow,
            show_custom,
            "02",
            2,
            "wizard.planTitle",
            locale.tr("wizard.planDesc"),
            stage,
        )
    }

    fn render_tree(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let locale = self.locale;
        let query = self.search.trim().to_lowercase();
        let selected = self.selected;

        let mut rows: Vec<AnyElement> = Vec::new();
        for cat in data::CATEGORIES {
            let cat_items: Vec<&'static str> = COMPONENTS
                .iter()
                .filter(|c| c.category == cat.key && self.matches(c.id, &query))
                .map(|c| c.id)
                .collect();
            if cat_items.is_empty() {
                continue;
            }
            let open = self.is_branch_open(cat.key);
            let (on, total) = self.branch_state(cat.key);
            rows.push(self.branch_row(
                cat.key,
                locale.cat_name(cat.key),
                on,
                total,
                open,
                false,
                cx,
            ));

            if open {
                if cat.key == "components_system" {
                    for sg in data::SUBGROUP_ORDER {
                        let sub_items: Vec<&'static str> = cat_items
                            .iter()
                            .copied()
                            .filter(|id| data::subgroup_of("components_system", id) == Some(*sg))
                            .collect();
                        if sub_items.is_empty() {
                            continue;
                        }
                        let sub_open = self.is_branch_open(sg);
                        let (son, stotal) = self.branch_state(sg);
                        rows.push(self.branch_row(
                            sg,
                            locale.sub_name(sg),
                            son,
                            stotal,
                            sub_open,
                            true,
                            cx,
                        ));
                        if sub_open {
                            for id in sub_items {
                                rows.push(self.leaf_row(id, selected == Some(id), cx));
                            }
                        }
                    }
                } else {
                    for id in cat_items {
                        rows.push(self.leaf_row(id, selected == Some(id), cx));
                    }
                }
            }
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .py(px(36.))
                    .text_color(t::TEXT_MUTED)
                    .child(icon_el("search", 22.0, t::TEXT_MUTED))
                    .child(
                        div()
                            .text_size(px(t::TEXT_12_5.size))
                            .child(locale.tr("wizard.noMatch")),
                    )
                    .into_any_element(),
            );
        }

        card()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .p(px(12.))
                    .child(
                        div()
                            .id("search-box")
                            .track_focus(&self.search_focus)
                            .flex_1()
                            .h(px(t::SEARCH_H))
                            .px(px(12.))
                            .rounded(px(10.))
                            .border_1()
                            .border_color(if self.search_focus.is_focused(window) {
                                t::ACCENT
                            } else {
                                t::LINE_INPUT
                            })
                            .bg(t::SURFACE)
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(t::TEXT_12_5.size))
                            .cursor_text()
                            .when(self.search.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_color(t::TEXT_MUTED)
                                        .child(locale.tr("wizard.searchComponents")),
                                )
                            })
                            .when(!self.search.is_empty(), |el| {
                                el.child(s2(self.search.clone()))
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                window.focus(&this.search_focus, cx);
                                cx.notify();
                            }))
                            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                                apply_search_key(this, ev, cx);
                            })),
                    )
                    .child(
                        div()
                            .id("tree-expand")
                            .size(px(36.))
                            .rounded(px(10.))
                            .border_1()
                            .border_color(t::LINE_INPUT)
                            .bg(t::SURFACE)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .child(icon_el("unfold", 13.0, t::TEXT_2))
                            .on_click(cx.listener(|this, _, _, cx| this.expand_all(cx))),
                    )
                    .child(
                        div()
                            .id("tree-collapse")
                            .size(px(36.))
                            .rounded(px(10.))
                            .border_1()
                            .border_color(t::LINE_INPUT)
                            .bg(t::SURFACE)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .child(icon_el("fold", 13.0, t::TEXT_2))
                            .on_click(cx.listener(|this, _, _, cx| this.collapse_all(cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(14.))
                    .pb(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_size(px(t::TEXT_12.size))
                                    .font_weight(W_SEMI)
                                    .child(locale.tr("wizard.componentTree")),
                            )
                            .child(
                                div()
                                    .px(px(7.))
                                    .h(px(18.))
                                    .rounded(px(999.))
                                    .bg(t::ACCENT_SOFT)
                                    .text_color(t::ACCENT)
                                    .text_size(px(t::TEXT_11.size))
                                    .font_weight(W_SEMI)
                                    .flex()
                                    .items_center()
                                    .child(s2(locale.trf(
                                        "wizard.treeSummary",
                                        &[
                                            ("enabled", &self.enabled_count().to_string()),
                                            ("total", &self.total_count().to_string()),
                                        ],
                                    ))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .id("bulk-on")
                                    .cursor_pointer()
                                    .on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.set_all_filtered(true, cx)
                                        }),
                                    )
                                    .child(link_btn(s2(locale.tr("wizard.enableAll")))),
                            )
                            .child(
                                div()
                                    .id("bulk-off")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_all_filtered(false, cx)
                                    }))
                                    .child(link_btn(s2(locale.tr("wizard.disableAll")))),
                            ),
                    ),
            )
            .child(
                div()
                    .id("tree-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb(px(8.))
                    .children(rows),
            )
    }

    // A branch row is described by its branch counters (`on` of `total`), its open state and its
    // depth; bundling those four into a struct would hide which one a call site passes.
    #[allow(clippy::too_many_arguments)]
    fn branch_row(
        &mut self,
        key: &'static str,
        label: String,
        on: usize,
        total: usize,
        open: bool,
        subgroup: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mixed = on > 0 && on < total;
        let state_on = total > 0 && on == total;
        // Subgroup rows sit on the section background, same as their parent, so the indent is the
        // only cue that separates the levels.
        let bg = t::TRANSPARENT;
        let row = div()
            .flex()
            .items_center()
            .gap_2()
            .h(px(if subgroup { 32. } else { 38. }))
            .pl(px(if subgroup { 28. } else { 12. }))
            .pr(px(12.))
            .bg(bg)
            .child(
                div()
                    .id(SharedString::from(format!("twisty-{key}")))
                    .w(px(20.))
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(t::TEXT_11.size))
                    .text_color(t::TEXT_MUTED)
                    .cursor_pointer()
                    .child(if open {
                        icon_el("chevron", 12.0, t::TEXT_MUTED)
                    } else {
                        icon_el("chevronRight", 12.0, t::TEXT_MUTED)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_branch(key, cx))),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .font_family(self.serif_family())
                            .font_weight(W_SEMI)
                            .text_size(px(if subgroup { 12.5 } else { 13. }))
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(s2(label)),
                    )
                    .child(
                        div()
                            .text_size(px(t::TEXT_11_5.size))
                            .font_family(t::FONT_MONO)
                            .text_color(t::ACCENT)
                            .font_weight(W_SEMI)
                            .child(format!("{on}/{total}")),
                    ),
            )
            .child(
                div()
                    .id(SharedString::from(format!("branch-switch-{key}")))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let (on, total) = this.branch_state(key);
                        this.set_branch_enabled(key, on != total, cx);
                    }))
                    .child(switch(state_on, mixed, true)),
            );
        row.into_any_element()
    }

    fn leaf_row(&mut self, id: &'static str, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let locale = self.locale;
        let enabled = self.is_enabled(id);
        let category = COMPONENTS
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.category)
            .unwrap_or("");
        div()
            .id(SharedString::from(format!("leaf-{id}")))
            .flex()
            .items_center()
            .gap_2()
            .h(px(48.))
            .pl(px(42.))
            .pr(px(12.))
            .bg(if selected {
                t::ACCENT_TINT
            } else {
                t::TRANSPARENT
            })
            .when(selected, |el| el.border_l_2().border_color(t::ACCENT))
            .cursor_pointer()
            .when(!selected, |el| el.hover(|s| s.bg(t::SURFACE_2)))
            .on_click(cx.listener(move |this, _, _, cx| this.select_component(id, cx)))
            .child(
                div()
                    .size(px(30.))
                    .rounded(px(8.))
                    .bg(t::ACCENT_SOFT)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(t::TEXT_14.size))
                    .text_color(t::ACCENT)
                    .child(icon_el(data::category_icon(category), 14.0, t::ACCENT)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .text_size(px(t::TEXT_13.size))
                            .font_weight(W_MED)
                            .text_color(if enabled { t::TEXT } else { t::TEXT_2 })
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(s2(locale.comp_name(id))),
                    )
                    .child(
                        div()
                            .text_size(px(t::TEXT_11_5.size))
                            .text_color(t::TEXT_MUTED)
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(s2(locale.comp_desc(id))),
                    ),
            )
            .child(
                div()
                    .id(SharedString::from(format!("leaf-switch-{id}")))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_component(id, cx)))
                    .child(switch(enabled, false, false)),
            )
            .into_any_element()
    }

    fn render_detail(
        &mut self,
        cx: &mut Context<Self>,
        bp: t::Breakpoint,
    ) -> impl IntoElement + use<> {
        let locale = self.locale;
        let Some(id) = self.selected else {
            return card()
                .id("detail-empty")
                .w(px(280.))
                .flex_none()
                .items_center()
                .justify_center()
                .gap_3()
                .p(px(20.))
                .child(
                    div()
                        .size(px(64.))
                        .rounded(px(16.))
                        .bg(t::FIELD_INSET)
                        .border_1()
                        .border_color(t::LINE)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(t::TEXT_MUTED)
                        .child(icon_el("grid", 24.0, t::TEXT_MUTED)),
                )
                .child(
                    div()
                        .text_size(px(t::TEXT_13_5.size))
                        .font_weight(W_SEMI)
                        .child(locale.tr("wizard.pickComponent")),
                )
                .child(
                    div()
                        .text_size(px(t::TEXT_12.size))
                        .text_color(t::TEXT_MUTED)
                        .text_center()
                        .child(locale.tr("wizard.pickComponentDesc")),
                );
        };
        let def = COMPONENTS.iter().find(|c| c.id == id).unwrap();
        let enabled = self.is_enabled(id);
        let sub = data::subgroup_of(def.category, id);
        let features: Vec<String> = match data::features_for(id) {
            Some(list) => list.iter().map(|s| s.to_string()).collect(),
            None => vec![locale.comp_desc(id)],
        };

        card()
            .w(px(match bp {
                t::Breakpoint::Wide => 340.,
                t::Breakpoint::Compact => 300.,
                t::Breakpoint::Narrow => 224.,
            }))
            .flex_none()
            .min_h_0()
            .id("detail-scroll")
            .overflow_y_scroll()
            .p(px(16.))
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(t::TEXT_11.size))
                    .text_color(t::TEXT_MUTED)
                    .child(s2(locale.cat_name(def.category)))
                    .when(sub.is_some(), |el| {
                        el.child("›").child(s2(locale.sub_name(sub.unwrap())))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .size(px(48.))
                            .rounded(px(12.))
                            .bg(t::ACCENT_SOFT)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(t::ACCENT)
                            .child(icon_el(data::category_icon(def.category), 22.0, t::ACCENT)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .font_family(self.serif_family())
                                    .font_weight(W_SEMI)
                                    .text_size(px(t::detail_title_size(bp)))
                                    .child(s2(locale.comp_name(id))),
                            )
                            .child(
                                div()
                                    .px(px(8.))
                                    .h(px(18.))
                                    .rounded(px(999.))
                                    .bg(t::SURFACE_2)
                                    .text_size(px(t::TEXT_10_5.size))
                                    .text_color(t::TEXT_2)
                                    .flex()
                                    .items_center()
                                    .child(s2(locale.cat_name(def.category))),
                            ),
                    )
                    .child(
                        div()
                            .id("detail-switch")
                            .cursor_pointer()
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.toggle_component(id, cx)),
                            )
                            .child(switch(enabled, false, false)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(t::TEXT_12.size))
                    .font_weight(W_SEMI)
                    .text_color(if enabled { t::ACCENT } else { t::TEXT_MUTED })
                    .child(icon_el(
                        "dot",
                        8.0,
                        if enabled { t::ACCENT } else { t::TEXT_MUTED },
                    ))
                    .child(locale.tr(if enabled {
                        "pages.component.enabled"
                    } else {
                        "pages.component.disabled"
                    })),
            )
            .child(
                div()
                    .text_size(px(t::TEXT_12_5.size))
                    .line_height(relative(1.6))
                    .text_color(t::TEXT_2)
                    .child(s2(locale.comp_desc(id))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(t::TEXT_12_5.size))
                            .font_weight(W_SEMI)
                            .child(locale.tr("pages.component.whatItDoes")),
                    )
                    .children(features.into_iter().map(|feat| {
                        div()
                            .flex()
                            .items_start()
                            .gap_2()
                            .text_size(px(t::TEXT_12_5.size))
                            .text_color(t::TEXT_2)
                            .child(icon_el("check", 12.0, t::ACCENT))
                            .child(div().flex_1().child(s2(feat)))
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(t::LINE_SOFT)
                    .child(
                        div()
                            .text_size(px(t::TEXT_12_5.size))
                            .font_weight(W_SEMI)
                            .child(locale.tr("pages.component.infoTitle")),
                    )
                    .child(kv_line(
                        locale.tr("pages.component.idLabel"),
                        id.to_string(),
                        true,
                    ))
                    .child(kv_line(
                        locale.tr("pages.component.categoryLabel"),
                        locale.cat_name(def.category),
                        false,
                    ))
                    .child(kv_line(
                        locale.tr("pages.component.wimSource"),
                        data::wim_source(def.category).to_string(),
                        true,
                    )),
            )
    }

    // ======================================================================
    // Step 3 — review and output
    // ======================================================================

    fn render_review(&mut self, cx: &mut Context<Self>, narrow: bool) -> impl IntoElement + use<> {
        let locale = self.locale;
        let change = locale.tr("wizard.change");
        let src_value = match self.wim.as_ref() {
            Some(w) => format!("{} · {} · {}", w.version, w.size, w.filename),
            None => locale.tr("status.notSet"),
        };
        let feature_value = format!(
            "{} · {}",
            self.plan_label(),
            locale.trf(
                "wizard.planMeta",
                &[
                    ("count", &self.enabled_count().to_string()),
                    ("size", &self.estimated_mb().to_string())
                ]
            )
        );
        let iso = self.output_mode == OutputMode::Iso;
        let mode_desc = locale.tr(if iso {
            "wizard.mode_isoDesc"
        } else {
            "wizard.mode_usbDesc"
        });

        let row =
            |idx: &'static str, icon: &'static str, label: String, value: String, target: usize| {
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px(px(22.))
                    .py(px(16.))
                    .border_b_1()
                    .border_color(t::LINE_SOFT)
                    .child(
                        div()
                            .font_family(self.serif_family())
                            .font_weight(W_BOLD)
                            .text_size(px(t::TEXT_12_5.size))
                            .text_color(t::ACCENT)
                            .child(idx),
                    )
                    .child(
                        div()
                            .size(px(32.))
                            .rounded(px(10.))
                            .bg(t::ACCENT_SOFT)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(t::TEXT_15.size))
                            .text_color(t::ACCENT)
                            .child(icon_el(icon, 15.0, t::ACCENT)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(t::TEXT_11_5.size))
                                    .text_color(t::TEXT_MUTED)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .text_size(px(t::TEXT_14.size))
                                    .font_weight(W_MED)
                                    .child(s2(value)),
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("review-change-{target}")))
                            // `.change{margin-left:auto;font-size:12px;font-weight:600;
                            // color:var(--accent);flex:none}` (`a08-review.html:111` and
                            // `b03-review.html:111`, the two byte-identical review shells).
                            .ml_auto()
                            .flex_none()
                            .text_size(px(t::TEXT_12.size))
                            .font_weight(W_SEMI)
                            .text_color(t::ACCENT)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| this.go_step(target, cx)))
                            .child(s2(change.clone())),
                    )
            };

        let segment_btn = |label: String, icon: &'static str, active: bool, mode: OutputMode| {
            div()
                .id(SharedString::from(format!(
                    "seg-{}",
                    if active { "on" } else { "off" }
                )))
                .h(px(32.))
                .px(px(12.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap_2()
                .bg(if active { t::ACCENT } else { t::TRANSPARENT })
                .text_color(if active { t::ON_ACCENT } else { t::TEXT_2 })
                .text_size(px(t::TEXT_12_5.size))
                .font_weight(W_SEMI)
                .cursor_pointer()
                .child(icon_el(
                    icon,
                    13.0,
                    if active { t::ON_ACCENT } else { t::TEXT_2 },
                ))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.output_mode = mode;
                    cx.notify();
                }))
        };

        let path_display = if self.output_path.is_empty() {
            div()
                .text_color(t::TEXT_MUTED)
                .child(locale.tr("wizard.pathPlaceholder"))
                .into_any_element()
        } else {
            div()
                .text_color(t::TEXT)
                .child(s2(self.output_path.clone()))
                .into_any_element()
        };

        let card_el = card()
            .w_full()
            .child(
                div()
                    .px(px(22.))
                    .py(px(14.))
                    .border_b_1()
                    .border_color(t::LINE_SOFT)
                    .child(
                        div()
                            .text_size(px(t::TEXT_15.size))
                            .font_weight(W_SEMI)
                            .child(locale.tr("wizard.reviewTitle")),
                    ),
            )
            .child(row(
                "01",
                "folder",
                locale.tr("wizard.reviewSource"),
                src_value,
                0,
            ))
            .child(row(
                "02",
                "grid",
                locale.tr("wizard.reviewFeatures"),
                feature_value,
                1,
            ))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_3()
                    .px(px(22.))
                    .py(px(16.))
                    .child(
                        div()
                            .font_family(self.serif_family())
                            .font_weight(W_BOLD)
                            .text_size(px(t::TEXT_12_5.size))
                            .text_color(t::ACCENT)
                            .child("03"),
                    )
                    .child(
                        div()
                            .size(px(32.))
                            .rounded(px(10.))
                            .bg(t::ACCENT_SOFT)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon_el("disc", 15.0, t::ACCENT)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .child(
                                        div()
                                            .text_size(px(t::TEXT_11_5.size))
                                            .text_color(t::TEXT_MUTED)
                                            .child(locale.tr("wizard.reviewOutput")),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .p(px(3.))
                                            .rounded(px(10.))
                                            .bg(t::SURFACE_2)
                                            .border_1()
                                            .border_color(t::LINE_SOFT)
                                            .child(segment_btn(
                                                locale.tr("wizard.mode_iso"),
                                                "disc",
                                                iso,
                                                OutputMode::Iso,
                                            ))
                                            .child(segment_btn(
                                                locale.tr("wizard.mode_usb"),
                                                "usb",
                                                !iso,
                                                OutputMode::Usb,
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(t::TEXT_12_5.size))
                                    .text_color(t::TEXT_2)
                                    .child(s2(mode_desc)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .h(px(if narrow {
                                                t::INPUT_H_NARROW
                                            } else {
                                                t::INPUT_H
                                            }))
                                            .px(px(12.))
                                            .rounded(px(10.))
                                            .border_1()
                                            .border_color(t::LINE_INPUT)
                                            .bg(t::SURFACE)
                                            .flex()
                                            .items_center()
                                            .font_family(t::FONT_MONO)
                                            .text_size(px(t::TEXT_12_5.size))
                                            .child(path_display),
                                    )
                                    .child(
                                        div()
                                            .id("browse-output")
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.pick_output_folder(cx)
                                            }))
                                            .child(secondary_btn(
                                                s2(locale.tr("pages.source.browse")),
                                                // `.browse` is 34 px wide-shell and `b03-review.html`
                                                // overrides only the height to 30; its `0 14px` padding
                                                // stays at both heights (`a08-review.html`).
                                                if narrow { 30. } else { 34. },
                                                14.,
                                                12.5,
                                                8.,
                                            )),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(22.))
                    .py(px(12.))
                    .bg(t::FIELD_INSET)
                    .rounded_b(px(16.))
                    .text_size(px(t::TEXT_12.size))
                    .text_color(t::TEXT_MUTED)
                    .child(icon_el("info", 13.0, t::TEXT_MUTED))
                    .child(locale.tr("wizard.reviewHint")),
            );

        self.spread(
            cx,
            narrow,
            false,
            "03",
            3,
            "wizard.outputTitle",
            locale.tr("wizard.outputDesc"),
            Self::centered(card_el.into_any_element(), narrow),
        )
    }

    // ======================================================================
    // Step 4 — build
    // ======================================================================

    fn render_build(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        narrow: bool,
        bp: t::Breakpoint,
    ) -> impl IntoElement + use<> {
        if self.build_log_focus_pending {
            self.build_log_focus_pending = false;
            cx.defer_in(window, |this, window, cx| {
                window.focus(&this.build_log_focus, cx);
                this.build_log_scroll.scroll_to_bottom();
                cx.notify();
            });
        }
        let locale = self.locale;
        let dial = t::build_dial(bp);
        let idle = self.build_idle();
        let building = self.building;
        let done = self.build_done;
        let failed = !building && !done && self.build_failure.is_some();

        // ---- progress card ----
        let fg = if done { t::ON_ACCENT } else { t::TEXT };
        let sub = if done { t::NAV_CURRENT_HINT } else { t::TEXT_2 };
        let status_text = if building || (failed && self.build_step >= 0) {
            locale.step_name(self.build_step.max(0) as usize)
        } else if done {
            locale.tr("wizard.buildDone")
        } else {
            locale.tr("wizard.buildIdle")
        };
        let ring_color = if done {
            t::ON_ACCENT
        } else if building || failed {
            t::ACCENT
        } else {
            t::LINE_INPUT
        };
        let figure: AnyElement = if idle {
            div()
                .font_family(self.serif_family())
                .font_weight(W_SEMI)
                .text_size(px(t::TEXT_20.size))
                .text_color(t::TEXT_2)
                .child(locale.tr("wizard.readyFigure"))
                .into_any_element()
        } else {
            div()
                .flex()
                .items_baseline()
                .child(
                    div()
                        .font_family(self.serif_family())
                        .font_weight(W_SEMI)
                        .text_size(px(t::TEXT_40.size))
                        .text_color(fg)
                        .child(self.progress.to_string()),
                )
                .child(
                    div()
                        .text_size(px(t::TEXT_12.size))
                        .font_weight(W_SEMI)
                        .text_color(sub)
                        .child("%"),
                )
                .into_any_element()
        };

        let hint = if failed {
            String::new()
        } else {
            self.build_hint()
        };
        // Eleven engine steps: four columns on every tier (4 / 4 / 3 with the trailing slot
        // empty, SPEC 6.4). Each cell stacks its mark above its name (v14); fixed 60 / 40 px
        // cell heights set the row pitch with no row-gap, and both the hairline and the right
        // pad stop at the end of a row.
        let step_cols = t::build_step_cols();
        let step_cell_gap = t::build_step_gap(bp);
        let step_cell_height = t::build_step_cell_height(bp);
        let step_mark = t::build_step_mark(bp);
        let steps_el = div()
            .flex()
            .flex_col()
            .pt(px(t::build_steps_pad_top(bp)))
            .mt(px(t::build_steps_margin_top(bp)))
            .border_t_1()
            .border_color(if done { t::ON_ACCENT_28 } else { t::LINE_SOFT })
            .children(
                (0..t::BUILD_STEPS)
                    .collect::<Vec<_>>()
                    .chunks(step_cols)
                    .map(|chunk| {
                        div().flex().children(chunk.iter().map(|&idx| {
                            let step_done =
                                done || (self.build_step >= 0 && idx < self.build_step as usize);
                            let active = building && idx == self.build_step as usize;
                            let failed_step =
                                failed && self.build_step >= 0 && idx == self.build_step as usize;
                            let row_end = (idx + 1) % step_cols == 0;
                            let last = idx + 1 == t::BUILD_STEPS;
                            // The last cell of a row (and the eleventh) drops both the hairline
                            // and its right pad, so every row ends flush with the card edge.
                            let pad_right = if row_end || last {
                                0.0
                            } else {
                                t::build_step_pad_right(bp)
                            };
                            let mark_color = if done && step_done {
                                t::ACCENT
                            } else if failed_step {
                                t::ON_ACCENT
                            } else if step_done {
                                t::SUCCESS_TEXT
                            } else if active {
                                t::ON_ACCENT
                            } else {
                                t::TEXT_MUTED
                            };
                            let name_color = if done {
                                t::ON_ACCENT
                            } else if step_done || active || failed_step {
                                t::TEXT
                            } else {
                                t::TEXT_MUTED
                            };
                            let phase = if step_done {
                                crate::i18n::StepsPhase::Done
                            } else if active {
                                crate::i18n::StepsPhase::Active
                            } else {
                                crate::i18n::StepsPhase::Pending
                            };
                            div()
                                .id(SharedString::from(format!("build-step-{idx}")))
                                // Each cell announces itself as a list item with its name and its
                                // three-state sentence, so a screen reader reads the same state a
                                // sighted reader sees.
                                .role(Role::ListItem)
                                .aria_label(format!(
                                    "{} — {}",
                                    locale.step_name(idx),
                                    locale.build_step_text(idx, phase)
                                ))
                                .flex_1()
                                .min_w_0()
                                .h(px(step_cell_height))
                                .flex()
                                .flex_col()
                                .items_start()
                                .gap(px(step_cell_gap))
                                .pr(px(pad_right))
                                .when(!row_end && !last, |el| {
                                    el.border_r_1().border_color(if done {
                                        t::ON_ACCENT_28
                                    } else {
                                        t::LINE_SOFT
                                    })
                                })
                                .child(
                                    div()
                                        .size(px(step_mark))
                                        .flex_none()
                                        .rounded(px(999.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .border_1()
                                        .border_color(if done && step_done {
                                            t::ON_ACCENT
                                        } else if failed_step {
                                            t::ERROR
                                        } else if step_done {
                                            t::SUCCESS_BORDER
                                        } else if active {
                                            t::ACCENT
                                        } else {
                                            t::LINE
                                        })
                                        .bg(if done && step_done {
                                            t::ON_ACCENT
                                        } else if failed_step {
                                            t::ERROR
                                        } else if step_done {
                                            t::SUCCESS_BG
                                        } else if active {
                                            t::ACCENT
                                        } else {
                                            t::SURFACE
                                        })
                                        // Running keeps its index inside the accent disc: SPEC 6.4
                                        // specifies this disc and the index as the running mark,
                                        // because a static arc reads as a finished dot.
                                        .child(if step_done {
                                            icon_el("check", 14.0, mark_color).into_any_element()
                                        } else if failed_step {
                                            icon_el("x", 14.0, mark_color).into_any_element()
                                        } else {
                                            div()
                                                .text_size(px(t::TEXT_10_5.size))
                                                .font_weight(W_SEMI)
                                                .text_color(mark_color)
                                                .child((idx + 1).to_string())
                                                .into_any_element()
                                        }),
                                )
                                .child(
                                    div().flex().flex_col().min_w_0().w_full().child(
                                        div()
                                            .text_size(px(t::BUILD_STEP_NAME_SIZE))
                                            .font_weight(W_SEMI)
                                            .line_height(relative(t::BUILD_STEP_NAME_LINE_HEIGHT))
                                            .text_color(name_color)
                                            // Names wrap on every tier instead of truncating.
                                            // The Wide slot is 136 px: 596 px of content
                                            // (628 px card minus 2 px border and 30 px padding),
                                            // 149 px per column, minus 12 px right pad and 1 px
                                            // hairline. The widest bundled name, ru
                                            // "Копирование boot.wim", is about 175 px, so it
                                            // takes two lines.
                                            .whitespace_normal()
                                            .child(s2(locale.step_name(idx))),
                                    ),
                                )
                        }))
                    }),
            )
            .into_any_element();

        let progress_card = div()
            .flex()
            .flex_col()
            .gap_3()
            .pt(px(t::build_card_pad_top(bp)))
            .px(px(t::build_card_pad_x(bp)))
            .pb(px(t::build_card_pad_bottom(bp)))
            .rounded(px(16.))
            .border_1()
            .border_color(if done { t::ACCENT } else { t::LINE })
            .bg(if done { t::ACCENT } else { t::SURFACE })
            .warm_shadow(t::SHADOW_CARD)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_5()
                    .child(
                        div()
                            .size(px(dial))
                            .flex_none()
                            .relative()
                            .child(
                                div()
                                    .absolute()
                                    .top(px(0.))
                                    .left(px(0.))
                                    .size(px(dial))
                                    .child(progress_ring(
                                        self.progress as f32 / 100.0,
                                        if done {
                                            t::ON_ACCENT_20
                                        } else {
                                            t::FIELD_INSET
                                        },
                                        ring_color,
                                    )),
                            )
                            .child(
                                div()
                                    .size(px(dial))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(figure),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(status_dot(if done {
                                        t::ON_ACCENT
                                    } else if building {
                                        t::ACCENT
                                    } else if failed {
                                        t::ERROR
                                    } else {
                                        t::TEXT_MUTED
                                    }))
                                    .child(
                                        div()
                                            .text_size(px(t::TEXT_15.size))
                                            .font_weight(W_SEMI)
                                            .text_color(fg)
                                            .child(s2(status_text)),
                                    ),
                            )
                            .when(!hint.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(px(t::TEXT_12_5.size))
                                        .text_color(sub)
                                        .child(s2(hint)),
                                )
                            }),
                    ),
            )
            .child(steps_el);

        // ---- log card ----
        let log_lines: Vec<AnyElement> = if self.logs.is_empty() {
            vec![
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .py(px(36.))
                    .flex_1()
                    .child(
                        div()
                            // 44 px by design; unrelated to BUTTON_H — do not couple it.
                            .size(px(44.))
                            .rounded(px(12.))
                            .bg(t::SURFACE)
                            .border_1()
                            .border_color(t::LINE)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(t::TEXT_20.size))
                            .text_color(t::TEXT_2)
                            .child(icon_el("folder", 20.0, t::TEXT_2)),
                    )
                    .child(
                        div()
                            .font_family(self.serif_family())
                            .font_weight(W_SEMI)
                            .text_size(px(t::TEXT_16.size))
                            .child(locale.tr("pages.build.noLog")),
                    )
                    .child(
                        div()
                            .max_w(px(260.))
                            .text_center()
                            .text_size(px(t::TEXT_12_5.size))
                            .text_color(t::TEXT_MUTED)
                            .child(locale.tr("pages.build.logEmptyHint")),
                    )
                    .into_any_element(),
            ]
        } else {
            self.logs
                .iter()
                .map(|l| {
                    let color = match l.kind {
                        LogKind::Info => t::TEXT_2,
                        LogKind::Success => t::SUCCESS_TEXT,
                        LogKind::Error => t::ERROR_TEXT,
                    };
                    div()
                        .flex()
                        .gap_3()
                        .font_family(t::FONT_MONO)
                        .text_size(px(t::TEXT_11_5.size))
                        .line_height(px(21.))
                        .child(
                            div()
                                .flex_none()
                                .text_color(t::TEXT_MUTED)
                                .child(s2(l.time.clone())),
                        )
                        .child(div().flex_1().text_color(color).child(s2(l.text.clone())))
                        .into_any_element()
                })
                .collect()
        };

        let log_card = card()
            .flex_1()
            .min_h(px(160.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .min_h(px(t::BUILD_LOG_HEAD_MIN_H))
                    .py(px(8.))
                    .px(px(18.))
                    .border_b_1()
                    .border_color(t::LINE_SOFT)
                    .child(
                        div()
                            .text_size(px(t::TEXT_15.size))
                            .font_weight(W_SEMI)
                            .child(locale.tr("pages.build.logTitle")),
                    )
                    .when(!self.logs.is_empty(), |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                // `.log-acts` carries `gap:16px` (`a10-building.html`, `b04-building.html`),
                                // so the two log actions stand 16 px apart, not the 8 px `gap_2` gives.
                                .gap(px(16.))
                                .child(
                                    div()
                                        .id("log-copy")
                                        .role(Role::Button)
                                        .aria_label(locale.tr("pages.build.copy"))
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| this.copy_log(cx)))
                                        .child(text_action(s2(locale.tr("pages.build.copy")), 12.)),
                                )
                                .child(
                                    div()
                                        .id("log-clear")
                                        .role(Role::Button)
                                        .aria_label(locale.tr("pages.build.clear"))
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| this.clear_log(cx)))
                                        .child(text_action(
                                            s2(locale.tr("pages.build.clear")),
                                            12.,
                                        )),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .id("build-log")
                    .track_focus(&self.build_log_focus)
                    .track_scroll(&self.build_log_scroll)
                    .flex_1()
                    .min_h_0()
                    .m(px(12.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(t::LINE_SOFT)
                    .bg(t::FIELD_INSET)
                    .overflow_y_scroll()
                    .p(px(14.))
                    .flex()
                    .flex_col()
                    .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                        this.scroll_build_log_key(ev, cx);
                    }))
                    .children(log_lines),
            );

        let stage = div()
            .flex()
            .flex_col()
            .gap(px(if narrow {
                t::BUILD_STAGE_GAP_NARROW
            } else {
                t::BUILD_STAGE_GAP
            }))
            .size_full()
            .child(progress_card)
            .child(log_card)
            .into_any_element();

        self.spread(
            cx,
            narrow,
            false,
            "04",
            4,
            "wizard.stepBuild",
            self.build_desc(),
            stage,
        )
    }

    // ======================================================================
    // Secondary views
    // ======================================================================

    fn aux_page(
        &self,
        title_key: &'static str,
        desc_key: &'static str,
        body: AnyElement,
    ) -> impl IntoElement + use<> {
        let locale = self.locale;
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(t::BG)
            .px(px(40.))
            .py(px(28.))
            .id(SharedString::from(format!("aux-{}", title_key)))
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .max_w(px(840.))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .font_family(self.serif_family())
                                    .font_weight(W_SEMI)
                                    .text_size(px(t::TEXT_36.size))
                                    .child(self.headline(title_key)),
                            )
                            .child(
                                div()
                                    .text_size(px(t::TEXT_13_5.size))
                                    .text_color(t::TEXT_2)
                                    .child(locale.tr(desc_key)),
                            ),
                    )
                    .child(body),
            )
    }

    /// One `.card-head` row: mono numeral in cobalt, an 18 px gap, then the title. The shells
    /// give the row a fixed height (43 wide / 34 narrow) and centre their children, so there is
    /// no vertical padding. The 16x1 `LINE_STRONG` tick that used to sit between them has no
    /// element in any of the 45 shells and is gone.
    fn section_head(&self, index: &'static str, title_key: &'static str, narrow: bool) -> Div {
        div()
            .flex()
            .items_center()
            .h(px(if narrow {
                t::SECTION_HEAD_H_NARROW
            } else {
                t::SECTION_HEAD_H
            }))
            .gap(px(t::SECTION_HEAD_GAP))
            .px(px(if narrow {
                t::SECTION_HEAD_PAD_X_NARROW
            } else {
                t::SECTION_HEAD_PAD_X
            }))
            .border_b_1()
            .border_color(t::LINE_SOFT)
            .child(
                div()
                    .font_family(t::FONT_MONO)
                    .font_weight(W_SEMI)
                    .text_size(px(t::TEXT_11.size))
                    .text_color(t::ACCENT)
                    .child(index),
            )
            .child(
                div()
                    .text_size(px(if narrow {
                        t::TEXT_12_5.size
                    } else {
                        t::TEXT_13_5.size
                    }))
                    .font_weight(W_BOLD)
                    .child(self.locale.tr(title_key)),
            )
    }

    fn render_settings(
        &mut self,
        cx: &mut Context<Self>,
        narrow: bool,
    ) -> impl IntoElement + use<> {
        let locale = self.locale;
        let adk = if self.adk_path.is_empty() {
            div()
                .text_color(t::TEXT_MUTED)
                .child(locale.tr("pages.source.adkPlaceholder"))
                .into_any_element()
        } else {
            div().child(s2(self.adk_path.clone())).into_any_element()
        };

        let body = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                card()
                    .child(self.section_head("01", "wizard.sectionEnvironment", narrow))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .px(px(20.))
                            .py(px(18.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .flex_1()
                                    .child(
                                        div()
                                            .text_size(px(t::TEXT_13_5.size))
                                            .font_weight(W_SEMI)
                                            .child(locale.tr("pages.source.adkPathLabel")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(t::TEXT_12.size))
                                            .text_color(t::TEXT_MUTED)
                                            .child(locale.tr("wizard.adkSettingDesc")),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .w(px(340.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .h(px(if narrow {
                                                t::INPUT_H_NARROW
                                            } else {
                                                t::INPUT_H
                                            }))
                                            .px(px(12.))
                                            .rounded(px(10.))
                                            .border_1()
                                            .border_color(t::LINE_INPUT)
                                            .bg(t::SURFACE)
                                            .flex()
                                            .items_center()
                                            .font_family(t::FONT_MONO)
                                            .text_size(px(t::TEXT_12_5.size))
                                            .child(adk),
                                    )
                                    .child(
                                        div()
                                            .id("browse-adk")
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.pick_adk_folder(cx)
                                            }))
                                            .child(secondary_btn(
                                                s2(locale.tr("pages.source.browse")),
                                                t::SECONDARY_BTN_H,
                                                16.,
                                                12.5,
                                                10.,
                                            )),
                                    ),
                            ),
                    ),
            )
            .child(
                card()
                    .child(self.section_head("02", "wizard.sectionDiagnostics", narrow))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .px(px(20.))
                            .py(px(18.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .flex_1()
                                    .child(
                                        div()
                                            .text_size(px(t::TEXT_13_5.size))
                                            .font_weight(W_SEMI)
                                            .child(locale.tr("wizard.testEntryTitle")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(t::TEXT_12.size))
                                            .text_color(t::TEXT_MUTED)
                                            .child(locale.tr("wizard.testEntryDesc")),
                                    ),
                            )
                            .child(
                                div()
                                    .id("open-test")
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| this.open_test(cx)))
                                    .child(secondary_btn(
                                        s2(locale.tr("wizard.openTest")),
                                        t::SECONDARY_BTN_H,
                                        16.,
                                        12.5,
                                        10.,
                                    )),
                            ),
                    ),
            )
            .into_any_element();

        self.aux_page("toolbar.settings", "wizard.settingsDesc", body)
    }

    fn render_about(&mut self, _cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let locale = self.locale;
        let body = card()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .px(px(22.))
                    .py(px(22.))
                    .border_t_3()
                    .border_color(t::ACCENT)
                    .child(
                        div()
                            .size(px(56.))
                            .rounded(px(14.))
                            .bg(t::ACCENT)
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(self.serif_family())
                            .font_weight(W_BOLD)
                            .text_size(px(t::TEXT_28.size))
                            .text_color(t::ON_ACCENT)
                            .child("B"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .font_family(self.serif_family())
                                            .font_weight(W_SEMI)
                                            .text_size(px(t::TEXT_27.size))
                                            .child(locale.tr("app.name")),
                                    )
                                    .child(
                                        div()
                                            .px(px(6.))
                                            .h(px(16.))
                                            .rounded(px(999.))
                                            .bg(t::SURFACE_3)
                                            .text_size(px(t::TEXT_10_5.size))
                                            .font_family(t::FONT_MONO)
                                            .flex()
                                            .items_center()
                                            .child(SharedString::from(self.version.clone())),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(t::TEXT_12_5.size))
                                    .text_color(t::TEXT_MUTED)
                                    .child(locale.tr("app.subtitle")),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px(px(22.))
                    .py(px(8.))
                    .child(kv_line(
                        locale.tr("status.components"),
                        self.total_count().to_string(),
                        false,
                    ))
                    .child(kv_line(
                        locale.tr("wizard.languages"),
                        Locale::ALL.len().to_string(),
                        false,
                    ))
                    .child(kv_line(
                        locale.tr("wizard.basedOn"),
                        "WimBuilder2 WIN10XPE".to_string(),
                        false,
                    )),
            )
            .into_any_element();

        self.aux_page("toolbar.about", "wizard.aboutDesc", body)
    }

    fn render_test(&mut self, cx: &mut Context<Self>, narrow: bool) -> impl IntoElement + use<> {
        let locale = self.locale;
        let running = self.test_running;

        let params = if self.test_params_open {
            div()
                .flex()
                .gap_4()
                .px(px(20.))
                .py(px(14.))
                .border_t_1()
                .border_color(t::LINE_SOFT)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(t::TEXT_11_5.size))
                                .text_color(t::TEXT_MUTED)
                                .child(locale.tr("pages.test.bootIndex")),
                        )
                        .child(
                            div()
                                .id("test-boot")
                                .h(px(t::SELECT_H))
                                .w(px(122.))
                                .px(px(12.))
                                .rounded(px(10.))
                                .border_1()
                                .border_color(t::LINE_INPUT)
                                .bg(t::SURFACE)
                                .flex()
                                .items_center()
                                // `.sel` is `gap:10px` with no `justify-content` (`a12-settings.html:127`):
                                // the label sits left and the chevron follows right after it, so the two
                                // are 10 px apart instead of being pushed to opposite ends.
                                .gap(px(10.))
                                .font_family(t::FONT_MONO)
                                .text_size(px(t::TEXT_12_5.size))
                                .cursor_pointer()
                                .child(self.test_boot.to_string())
                                .child(icon_el("chevron", 12.0, t::TEXT_2))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.test_boot = if this.test_boot == 1 { 2 } else { 1 };
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(t::TEXT_11_5.size))
                                .text_color(t::TEXT_MUTED)
                                .child(locale.tr("pages.test.timeout")),
                        )
                        .child(
                            div()
                                .h(px(if narrow {
                                    t::INPUT_H_NARROW
                                } else {
                                    t::INPUT_H
                                }))
                                .w(px(118.))
                                .px(px(14.))
                                .rounded(px(10.))
                                .border_1()
                                .border_color(t::LINE_INPUT)
                                .bg(t::SURFACE)
                                .flex()
                                .items_center()
                                .font_family(t::FONT_MONO)
                                .text_size(px(t::TEXT_12_5.size))
                                .child(s2(self.test_timeout.clone())),
                        ),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let mut body = div().flex().flex_col().gap_4();
        body = body.child(
            card()
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap_3()
                        .p(px(20.))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(t::TEXT_11_5.size))
                                        .text_color(t::TEXT_MUTED)
                                        .child(locale.tr("pages.test.isoPath")),
                                )
                                .child(
                                    div()
                                        .h(px(40.))
                                        .px(px(12.))
                                        .rounded(px(10.))
                                        .border_1()
                                        .border_color(t::LINE_INPUT)
                                        .bg(t::SURFACE)
                                        .flex()
                                        .items_center()
                                        .font_family(t::FONT_MONO)
                                        .text_size(px(t::TEXT_12_5.size))
                                        .child(s2(self.test_iso.clone())),
                                ),
                        )
                        .child(
                            div()
                                .id("run-tests")
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| this.run_tests(cx)))
                                .child(primary_btn(
                                    s2(locale.tr(if running {
                                        "pages.test.running"
                                    } else {
                                        "pages.test.runBtn"
                                    })),
                                    narrow,
                                    true,
                                )),
                        ),
                )
                .child(
                    div()
                        .id("test-params-toggle")
                        .flex()
                        .items_center()
                        .gap_2()
                        .px(px(20.))
                        .py(px(12.))
                        .border_t_1()
                        .border_color(t::LINE_SOFT)
                        .cursor_pointer()
                        .text_size(px(t::TEXT_13.size))
                        .font_weight(W_SEMI)
                        .child(icon_el("list", 14.0, t::TEXT_2))
                        .child(locale.tr("wizard.testParams"))
                        .child(div().ml_auto().text_color(t::TEXT_MUTED).child(
                            if self.test_params_open {
                                icon_el("chevron", 12.0, t::TEXT_MUTED)
                            } else {
                                icon_el("chevronRight", 12.0, t::TEXT_MUTED)
                            },
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.test_params_open = !this.test_params_open;
                            cx.notify();
                        })),
                )
                .child(params),
        );

        if !self.test_logs.is_empty() {
            body = body.child(
                card()
                    .child(
                        div()
                            .px(px(20.))
                            .h(px(48.))
                            .flex()
                            .items_center()
                            .border_b_1()
                            .border_color(t::LINE_SOFT)
                            .text_size(px(t::TEXT_15.size))
                            .font_weight(W_SEMI)
                            .child(locale.tr("pages.test.logTitle")),
                    )
                    .child(
                        div()
                            .m(px(12.))
                            .p(px(14.))
                            .rounded(px(12.))
                            .bg(t::FIELD_INSET)
                            .flex()
                            .flex_col()
                            .children(self.test_logs.iter().map(|l| {
                                div()
                                    .flex()
                                    .gap_3()
                                    .font_family(t::FONT_MONO)
                                    .text_size(px(t::TEXT_11_5.size))
                                    .line_height(px(21.))
                                    .child(
                                        div().text_color(t::TEXT_MUTED).child(s2(l.time.clone())),
                                    )
                                    .child(
                                        div()
                                            .text_color(if l.kind == LogKind::Error {
                                                t::ERROR_TEXT
                                            } else {
                                                t::TEXT_2
                                            })
                                            .child(s2(l.text.clone())),
                                    )
                            })),
                    ),
            );
        }

        self.aux_page(
            "pages.test.title",
            "wizard.testDesc",
            body.into_any_element(),
        )
    }

    // ======================================================================
    // Command tray
    // ======================================================================

    fn render_command_bar(
        &mut self,
        cx: &mut Context<Self>,
        narrow: bool,
        bp: t::Breakpoint,
    ) -> impl IntoElement + use<> {
        let _ = narrow;
        let inset = t::cmd_inset(bp);
        let bottom = t::cmd_bottom(bp);
        let locale = self.locale;
        let hint = self.cmd_hint();
        let status = self.command_status();
        let failure = self.aux.is_none()
            && self.step == 3
            && !self.building
            && !self.build_done
            && self.build_failure.is_some();
        let dot_color = if failure || self.wim_error {
            t::ERROR
        } else if self.building {
            t::ACCENT
        } else if self.wim.is_some() {
            t::SUCCESS
        } else {
            t::TEXT_MUTED
        };
        let status_color = if failure { t::ERROR_TEXT } else { t::TEXT_2 };

        let actions: AnyElement = if self.aux.is_some() {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .id("cmd-back")
                        .role(Role::Button)
                        .aria_label(locale.tr("wizard.back"))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.close_aux(cx)))
                        .child(ghost_btn(s2(locale.tr("wizard.back")), true)),
                )
                .into_any_element()
        } else {
            let can_prev = self.step > 0 && !self.building;
            let can_advance = self.can_advance() && !self.building;
            let can_build = self.can_build() && !self.building;
            let primary: AnyElement = match self.step {
                0 | 1 => {
                    let key = if self.step == 0 {
                        "wizard.nextFeatures"
                    } else {
                        "wizard.nextReview"
                    };
                    div()
                        .id("cmd-next")
                        .role(Role::Button)
                        .aria_label(locale.tr(key))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.next_step(cx)))
                        .child(primary_btn(s2(locale.tr(key)), narrow, can_advance))
                        .into_any_element()
                }
                _ => {
                    let label = self.build_action_label();
                    let enabled = can_build;
                    div()
                        .id("cmd-build")
                        .role(Role::Button)
                        .aria_label(label.clone())
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.primary_build_action(cx)))
                        .child(primary_btn(s2(label), narrow, enabled))
                        .into_any_element()
                }
            };
            div()
                .flex()
                .items_center()
                .gap_2()
                .when(!hint.is_empty(), |el| {
                    el.child(
                        div()
                            .mr(px(4.))
                            .text_size(px(t::TEXT_12.size))
                            .text_color(t::TEXT_MUTED)
                            .child(s2(hint.clone())),
                    )
                })
                .child(
                    div()
                        .id("cmd-prev")
                        .role(Role::Button)
                        .aria_label(locale.tr("wizard.prev"))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.prev_step(cx)))
                        .child(ghost_btn(s2(locale.tr("wizard.prev")), can_prev)),
                )
                .child(primary)
                .into_any_element()
        };

        div()
            .pl(px(inset))
            .pr(px(inset))
            .pb(px(bottom))
            .pt(px(0.))
            .child(
                div()
                    .h(px(t::cmd_height(bp)))
                    .px(px(14.))
                    .rounded(px(t::cmd_radius(bp)))
                    .border_1()
                    .border_color(t::LINE)
                    .bg(t::SURFACE)
                    .warm_shadow(t::SHADOW_DOCK)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .px(px(8.))
                            .child(status_dot(dot_color))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(t::TEXT_12_5.size))
                                    .font_weight(W_MED)
                                    .text_color(status_color)
                                    .child(s2(status)),
                            ),
                    )
                    .child(div().flex_none().child(actions)),
            )
    }
}

fn kv_line(label: String, value: String, mono: bool) -> Div {
    let mut v = div()
        .flex_1()
        .text_size(px(t::TEXT_12_5.size))
        .text_color(t::TEXT)
        .child(s2(value));
    if mono {
        v = v.font_family(t::FONT_MONO).text_size(px(t::TEXT_11_5.size));
    }
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .py(px(9.))
        .border_b_1()
        .border_color(t::LINE_SOFT)
        .child(
            div()
                .text_size(px(t::TEXT_12_5.size))
                .text_color(t::TEXT_MUTED)
                .child(s2(label)),
        )
        .child(v)
}

#[cfg(test)]
mod tests {
    // `use gpui::*` re-exports the attribute macro `gpui::test`, which shadows the built-in
    // `#[test]` (docs/mistakes.md M30), so the built-in is named explicitly.
    use super::*;
    use std::prelude::v1::test;

    /// `Rgba` derives `PartialEq` but not `Debug`, so `assert_eq!` cannot print it; render the
    /// channels for the failure message instead of adding a trait to gpui. The text is built
    /// from `#{:02x}` placeholders and never an `rgba(` call shape, because `token guard` reads
    /// that shape as a literal colour outside the theme module.
    fn hex(c: Rgba) -> String {
        format!(
            "#{:02x}{:02x}{:02x} at a={:.2}",
            (c.r * 255.0).round() as u8,
            (c.g * 255.0).round() as u8,
            (c.b * 255.0).round() as u8,
            c.a
        )
    }

    #[test]
    fn the_primary_button_keeps_its_disabled_colours() {
        // Premise: `.btn-primary` is the only control whose fill follows the enabled state, and
        // both pairs now live in `primary_btn_colors`.
        // Expect: enabled is cobalt on white; disabled is warm grey with muted ink.
        // A failure means someone put the cobalt back on the disabled button, so the user
        // cannot tell the button will not move the wizard on.
        let (on_fill, on_ink) = primary_btn_colors(true);
        let (off_fill, off_ink) = primary_btn_colors(false);
        assert!(
            (on_fill, on_ink) == (t::ACCENT, t::ON_ACCENT),
            "enabled fill/ink is {} / {}, expected {} / {}",
            hex(on_fill),
            hex(on_ink),
            hex(t::ACCENT),
            hex(t::ON_ACCENT)
        );
        assert!(
            (off_fill, off_ink) == (t::SURFACE_3, t::TEXT_MUTED),
            "disabled fill/ink is {} / {}, expected {} / {}",
            hex(off_fill),
            hex(off_ink),
            hex(t::SURFACE_3),
            hex(t::TEXT_MUTED)
        );
    }

    #[test]
    fn a_missing_source_still_reads_as_an_error_notice() {
        // Premise: this UI has one notice shape, the error bar; `wim_error` and the detach
        // notice both draw it from `notice_colors`.
        // Expect: the pair stays ERROR_BG / ERROR_TEXT.
        // A failure means the missing-source bar was recoloured to a success or neutral token,
        // so a folder without install.wim reads as good news.
        // This asserts the token pair, not a rendered frame: no window is opened here.
        let (bg, ink) = notice_colors();
        assert!(
            (bg, ink) == (t::ERROR_BG, t::ERROR_TEXT),
            "notice pair is {} / {}, expected {} / {}",
            hex(bg),
            hex(ink),
            hex(t::ERROR_BG),
            hex(t::ERROR_TEXT)
        );
    }
}
