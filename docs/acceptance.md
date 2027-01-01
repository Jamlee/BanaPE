# Manual acceptance

One checked line per id, per released version. `check_acceptance` reads the `## <version>` section
for the version in the workspace `Cargo.toml`; a missing section or an unchecked id fails the release
gate. A tick alone is not enough for a human reader either: write who saw it and on which machine.

The ids below are manual observations only. A pixel item is quoted with the `baseline:` prefix —
`baseline:A05` — and `design/gpui/screenshot-baseline.md` defines it; this file never
restates a shot. That list's A02 and A04 have no v14 reference by design: they are SPEC self-proofs,
not missing baselines.

Four judging rules a reviewer and the gate share:

1. Text level (T): line count, family, size and folded weight must match; the break must fall on the
   same phrase boundary, one CJK glyph of drift allowed; one glyph width within 1px, a whole line
   within 2%. `SPEC.md` section 9 and the shot list say the same thing in the same words.
2. Chapter number: judged by the rule value of `SPEC.md` 3.3 — 185px at 1120 — with the rendered ink
   allowed 8px; never judged by its position in a v14 frame.
3. `SURFACE_DROP` is `#FCFBF8` and belongs to the empty drop card alone: one definition in the theme
   modules, one consumer. A second consumer fails the gate.
4. The empty drop card border is 1px dashed `ACCENT_SOFT_BORDER` (`#c3cff5`, 3 on / 1 off) in both
   `baseline:A01` and `baseline:A02`; hover changes the fill to `ACCENT_SOFT` only, never the border
   width or the dash rhythm.

## 0.1.0

- [ ] window-drag: drag a real window and move it between monitors
- [ ] min-max-close: minimise / maximise / close on the real shell
- [ ] snap-edge: snap to screen edge
- [ ] scaling-125-150: 125% and 150% display scaling
- [ ] ime-zh: Chinese IME composition inside inputs
- [ ] narrator: screen reader (Narrator) reads the status changes
- [ ] clean-windows: clean Windows without Noto installed
- [ ] disabled-prompts: disabled-state prompts and three-state step captions
- [ ] locale-pill: the language pill opens, selects and closes, and the choice survives a restart

`locale-pill` is the item the owner hit three times, so it is stated in full, in three steps that are
each checked on their own. Precondition: the app runs in a real window, the pill shows some language,
and the pointer is over the pill.

1. Open: one press opens the six-item menu under the pill, and **every row is readable** — no card,
   panel or scroll area is drawn over it. Failure: the pill border turns cobalt (the open flag is set)
   but the list is hidden or unclickable. That means the menu is painted in the caption, or behind a
   sibling that lays out later — see `docs/mistakes.md` M32. A menu rendered under
   `BANAPE_DEV_LOCALE_OPEN=1` does not prove this step, because forcing the flag skips the press.
2. Select: pressing 简体中文 switches the interface immediately and the menu closes. Failure: the label
   keeps its old value and no menu appears — the press was taken by the title bar's drag handler, which
   is `docs/mistakes.md` M31.
3. Dismiss: `Esc` and a press anywhere outside the menu both close it and leave the language alone.
   Failure: the menu stays open, or the language changes although no row was pressed.

While the menu is open the window root holds the focus (the pill is a caption control, not a focusable
field), so `Esc` always has a receiver. Across a restart the chosen language is still in place.

`narrator` covers every control that changes the state of the build. Precondition: the app is running
in a real window and Narrator is on. Expectation: the caption controls announce themselves
(`Language: English`, `Minimize`, `Maximize`, `Close`), the four workflow steps announce as tab items
(`1 Source` … `4 Build`), and on the build screen each of the eleven steps announces its own name with
its three-state sentence (`Prepare work dirs — Creating work dirs...`, `Apply patches — Waiting`).
Failure: a control announces only its glyph, or a step announces nothing, so a screen-reader user
cannot tell which step is running. `scripts/a11y_probe.ps1` reads the same tree without a screen
reader and names every control it finds; it exits 1 when no control carries a name.
