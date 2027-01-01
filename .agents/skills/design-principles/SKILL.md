---
name: design-principles
description: Priority order, current measured defaults and the never list for anything visible — geometry, color, spacing, type, a token. Use before changing a pixel value. For who decides, how a decision is recorded, or where a lesson goes, use banape-decisions.
---

# Design principles

## One line

Match what was already approved before arguing for something prettier, and write down what you decided
so the next person does not decide it again.

## Order of precedence

When two options both look fine, the earlier rule wins:

1. Approved reference or a written invariant. Changing it voids every baseline that depends on it.
2. One accent color per screen. A second blue is a defect, not a style.
3. Fewer values: fewer colors, fewer sizes, fewer rules. A new color for a single state needs the
   owner's yes.
4. Numbers come from measurement, not from looking. The card is 628 because it was measured; 840 was
   guessed and moved every baseline entry by 70 px.
5. Fixed geometry of the shell (`CAPTION_H 48`, rail `0–92`, command bar `x 108–1104 / y 662–726`)
   holds before any spacing taste.
6. Between two acceptable options, take the reversible one with the smaller blast radius.

## Defaults (current values, 1120×740)

- Radii only `0 / 7 / 8 / 9 / 10 / 14 / 16 / 18 / 999 / 50%`.
- Colors only from `theme.rs` (one-way from `tokens.rs`); no literal color in call sites.
- Type through `Role::size_at(width)`, never a literal px size.
- Content text `x 127–1088`, left column 309, column gap 25, card 628, card top 172, card height 368.
- Truncation always ellipsized, line count fixed; never shrink type to make a string fit.

## Never

| Never | Case that produced the rule |
|-|-|
| Invent a second content width | Content pressed to 840 / card 536 shifted every entry by 70 px and voided 14 pixel judgments |
| Shrink type or clip to fit | Narrow plan row: widen a sibling or ellipsize, never cover the command bar |
| Mix two granularities in one place | Build has 11 steps, the wizard has 4 screens; mixing brought back a phantom "done" step |
| Treat px as device px | At 150% a 48 px caption is 72, not 48 |
| Use symbol characters as icons | `◎ ▾ ✕ □ ⚙ ⓘ` become path data; glyphs shift between fonts |
| Tint `ACCENT` for a disabled state | A disabled primary button is not blue at all: fill `SURFACE_3` `#EFEBE4`, label `TEXT_MUTED` `#6E685C`, `LINE_STRONG` border, no shadow; cobalt is reserved for the executable step. White on `#9CB0E6` was 2.1:1; `ACCENT_DISABLED` is deleted. Applies to `view.rs` `primary_btn` (entry 85, SPEC 2.2) |
| Fade a disabled control | Never `opacity` on the whole button: it pushed the white label to 1.45:1. Ghost buttons fade the label colour only. The one control that fades whole is a locked nav step: `.nav-step.locked{opacity:.5}`, value 0.5, never 0.45 (entry 26) |
| Use gpui's built-in shadows | `shadow_sm()` / `shadow_lg()` are Tailwind neutral black and halo the warm paper above the tray and in the 16 px gaps; only the four warm `#3c2d19` tokens: `SHADOW_DOCK` (tray; `spread -20` keeps it below the tray), `SHADOW_CARD`, `SHADOW_RAISE`, `SHADOW_BTN` (entry 26) |
| Narrow a check to make it green | Fix the code, not the ruler; a skip is not a pass (see `banape-gate`) |
| Keep two parallel sources | One asset tree, `app/assets/`; a second tree is a failure (`asset root`) |
| Leave build output in the repo | `CARGO_TARGET_DIR=A:\tmp\...` always |
| Declare your own difference approved | New differences go to the owner; an approval is written into this file with its date |

## Deciding

Who decides, the two-way / one-way door split, the ledger at `A:\code\BanaPE-gpui\design\decisions.md`
and the lesson ledger live in `banape-decisions` (`.agents/skills/banape-decisions/SKILL.md`). Two of
those rules matter here because they are about pixels:

- Changing an approved baseline (`A:\code\BanaPE-design\assets\v14\*.png`), a screenshot the design
  list defines, or a published number needs the owner's yes before the change, not after.
- Between two acceptable options take the reversible one with the smaller blast radius (rule 6 above).

A lesson about a value lands in the Never table above with its ledger number; the row itself goes to
`.agents/skills/banape-decisions/lessons.md`. Baselines are cited by absolute path, because the code
repository does not contain them.

## Use

Before editing, answer three questions: is this a shape that was already approved? does it add a
color, a size, or a granularity? can it be undone in one step?

One yes means: state the trade-off first, then change.
