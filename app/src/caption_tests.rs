//! SPEC 5.2: the language pill keeps the press that opens and closes its own menu.
//!
//! The menu dismisser and the pill's toggle see the same press. If the dismisser claimed that
//! press, the menu would close and the toggle would immediately re-open it, so the pill could
//! never close its own menu. These cases pin the strip that belongs to the pill.
//!
//! Each case states its precondition, what it expects and what breaks if it flips:
//! `on_pill` has to hold for the pill's own press, and has to be false everywhere else, or a
//! press on the page can no longer dismiss the menu.

use crate::app::{LOCALE_MENU_ROWS, LocaleMenuAction, locale_menu_action, locale_row_a11y};
use crate::theme as t;
use crate::view::{pill_after_click, press_is_on_locale_pill};
use gpui::{AccessibleAction, Role, Toggled, point, px};

/// A window wide enough for the full tier: 1148 x 744, the size the manual checklist uses.
const WIDE: f32 = 1148.;
/// The narrow tier, 816 x 744.
const NARROW: f32 = 816.;

fn press(x: f32, y: f32) -> gpui::Point<gpui::Pixels> {
    point(px(x), px(y))
}

#[test]
fn the_widescreen_pill_keeps_a_press_on_its_own_label() {
    // Precondition: 1148 px wide, so the three window buttons take 3 x 46 + 10 px on the right.
    // Expectation: the pill sits around x 1000 and a press there belongs to the pill.
    // If this fails, tapping the pill closes-then-reopens the menu and it never shuts.
    assert!(press_is_on_locale_pill(
        press(970., 24.),
        WIDE,
        t::CAPTION_BTN_W
    ));
}

#[test]
fn the_narrow_pill_keeps_a_press_on_its_own_label() {
    // Precondition: 816 px wide, narrower window buttons (42 px each).
    // Expectation: the strip moves with the button width, so a press on the pill still holds.
    // If this fails, the strip is pinned to the wide geometry and the narrow tier loses its pill.
    assert!(press_is_on_locale_pill(
        press(640., 24.),
        NARROW,
        t::CAPTION_BTN_W_NARROW
    ));
}

#[test]
fn a_press_just_left_of_the_pill_strip_dismisses() {
    // Precondition: same window, a press on the caption to the left of the pill's strip.
    // Expectation: not ours, so the dismisser closes the menu.
    // If this fails, a 200 px band of empty caption stops dismissing the menu.
    assert!(!press_is_on_locale_pill(
        press(780., 24.),
        WIDE,
        t::CAPTION_BTN_W
    ));
}

#[test]
fn a_press_on_the_page_dismisses() {
    // Precondition: the menu is open and the user clicks the work area.
    // Expectation: not the pill, so the menu closes.
    // If this fails, clicking the page leaves the menu hanging open.
    assert!(!press_is_on_locale_pill(
        press(500., 400.),
        WIDE,
        t::CAPTION_BTN_W
    ));
}

#[test]
fn a_press_on_the_window_buttons_dismisses() {
    // Precondition: the press lands on minimise, maximise or close.
    // Expectation: those sit right of the pill's strip, so the menu also closes there.
    // If this fails, the strip swallows presses meant for the window controls.
    assert!(!press_is_on_locale_pill(
        press(1090., 24.),
        WIDE,
        t::CAPTION_BTN_W
    ));
}

#[test]
fn a_press_below_the_caption_row_dismisses() {
    // Precondition: the same column as the pill, but below the 48 px caption.
    // Expectation: the pill only owns its row, so this press dismisses.
    // If this fails, a vertical band under the pill can never close the menu.
    assert!(!press_is_on_locale_pill(
        press(970., t::CAPTION_H + 40.),
        WIDE,
        t::CAPTION_BTN_W
    ));
}

#[test]
fn the_click_after_an_opening_press_keeps_the_menu_open() {
    // Precondition: the press on the pill opened the menu, and the release lands on the pill.
    // Expectation: the opening state survives and the press is spent.
    // If this fails, every press opens and then instantly closes the menu, which reads as a
    // pill that cannot be opened at all.
    assert_eq!(pill_after_click(true, true), (true, false));
}

#[test]
fn the_click_after_a_closing_press_keeps_the_menu_closed() {
    // Precondition: the menu was open, the press on the pill closed it, and the release lands.
    // Expectation: still closed, press spent: the pill can close its own menu.
    // If this fails, closing the menu always re-opens it and the menu can never shut.
    assert_eq!(pill_after_click(false, true), (false, false));
}

#[test]
fn a_click_without_a_press_still_opens_the_menu() {
    // Precondition: no press reached the pill (`press_opened` false): an assistive action, or a
    // press the caption drag area swallowed.
    // Expectation: the click opens the menu and spends nothing.
    // If this fails, the only way to reach the menu is the press, so a swallowed press leaves
    // the language unselectable.
    assert_eq!(pill_after_click(false, false), (true, false));
}

#[test]
fn each_locale_row_is_a_button_with_an_invoke_action_and_selected_state() {
    // Precondition: the menu builds every row through the same accessibility descriptor.
    // Expectation: the role is Button, the invoke action is Click (gpui maps click listeners to
    // AccessKit Click, which Windows exposes as InvokePattern), and the label names the language.
    // Selected/toggled state distinguishes the current row from the other rows.
    // If this fails, a screen reader can open the menu but cannot invoke or tell which row is
    // selected (ledger 131's "can open, cannot choose" gap).
    let current = locale_row_a11y("Language", "English", true);
    assert_eq!(current.role, Role::Button);
    assert_eq!(current.invoke, AccessibleAction::Click);
    assert_eq!(current.label, "Language: English");
    assert!(current.selected);
    assert_eq!(current.toggled, Toggled::True);

    let other = locale_row_a11y("Language", "日本語", false);
    assert_eq!(other.role, Role::Button);
    assert_eq!(other.invoke, AccessibleAction::Click);
    assert!(!other.selected);
    assert_eq!(other.toggled, Toggled::False);
}

#[test]
fn enter_and_space_both_choose_the_highlighted_row() {
    // Precondition: the menu is open with highlight on row 3 (日本語).
    // Expectation: both Enter and Space produce the same Choose(3) action.
    // If this fails, one of the two activation keys stops selecting the highlighted language.
    assert_eq!(
        locale_menu_action(true, 3, "enter", false, false, false),
        LocaleMenuAction::Choose(3)
    );
    assert_eq!(
        locale_menu_action(true, 3, "space", false, false, false),
        LocaleMenuAction::Choose(3)
    );
}

#[test]
fn escape_closes_the_menu_and_returns_focus_to_the_pill() {
    // Precondition: the menu is open with keyboard focus on a row.
    // Expectation: Esc yields CloseAndFocusPill (the app handler focuses `locale_pill_focus`),
    // and Alt+Down on the closed pill opens with focus entering the current row.
    // If this fails, Esc strands focus on a removed row and the pill loses keyboard access.
    assert_eq!(
        locale_menu_action(true, 4, "escape", false, false, false),
        LocaleMenuAction::CloseAndFocusPill
    );
    assert_eq!(
        locale_menu_action(false, 0, "down", true, false, true),
        LocaleMenuAction::Open
    );
}

#[test]
fn the_menu_key_table_moves_wraps_and_closes_before_tab() {
    // Precondition: six rows (follow system plus five languages); open and closed menu states.
    // Expectation: Up/Down wrap over all six, Home/End jump to the ends, closed Up/Down cycles
    // languages without opening, and Tab closes the menu before passing focus along.
    // If this fails, keyboard users get stuck on a row, wrap past an end, or Tab leaves the
    // popup open over the next control.
    assert_eq!(
        locale_menu_action(true, 0, "up", false, false, false),
        LocaleMenuAction::Move(LOCALE_MENU_ROWS - 1)
    );
    assert_eq!(
        locale_menu_action(true, LOCALE_MENU_ROWS - 1, "down", false, false, false),
        LocaleMenuAction::Move(0)
    );
    assert_eq!(
        locale_menu_action(true, 2, "home", false, false, false),
        LocaleMenuAction::Move(0)
    );
    assert_eq!(
        locale_menu_action(true, 1, "end", false, false, false),
        LocaleMenuAction::Move(LOCALE_MENU_ROWS - 1)
    );
    assert_eq!(
        locale_menu_action(false, 0, "down", false, false, false),
        LocaleMenuAction::Cycle(1)
    );
    assert_eq!(
        locale_menu_action(false, 0, "up", false, false, false),
        LocaleMenuAction::Cycle(-1)
    );
    assert_eq!(
        locale_menu_action(true, 2, "tab", false, false, false),
        LocaleMenuAction::CloseAndPassTab
    );
    assert_eq!(
        locale_menu_action(false, 2, "tab", false, true, true),
        LocaleMenuAction::Ignore
    );
}
