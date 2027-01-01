---
name: project-goals
description: What this rewrite is chasing, in what order, and how each item is measured. Use when choosing the next thing to do or judging whether a version is finished.
---

# Project goals

## One line

Replace the Tauri + Vue + WebView2 interface with native GPUI, and make it run and be accepted, not
merely compile.

## Order and how each is measured

| # | Goal | Done means |
|-|-|-|
| 1 | The window really runs | `cargo build --workspace` exits 0; client area 1100×720, minimum 800×550 enforced; all 11 screens open by hand |
| 2 | The gate is trustworthy | `python scripts\gate.py --level pre-push` exits 0 with zero SKIP |
| 3 | Language and tokens are aligned | every locale carries the same number of string leaves, counted from the JSON and asserted against each other with no pinned number (`app/src/i18n.rs`); `theme.rs` syncs one way from `tokens.rs` |
| 4 | Real acceptance | one full build from a real install source, producing an ISO |

Why this order: without a running interface the other three have no object; with a red gate no
progress is trustworthy; language and tokens gate the screenshot baseline and every string check;
real acceptance depends on an install source we do not control yet, so it can wait.

## A version is finished when

- pre-release exits 0 with no SKIP.
- Baseline entries `baseline:A01`–`A14`, `B01`–`B05`, `C01`–`C05`, `D01`–`D04` each have a verdict;
  `R01`–`R03` are archived, not compared.
- The build-step area (`baseline:A09`, `A10`, `A11`, `B04`) is judged at existence level against
  `build-steps-three-state.json`, 11 cells, never against v14 position or row count.

## Never

- Report half-done work as done. Say which half.
- Write a skip as a pass.
- Spread work across screens while an invariant is unsettled. Building `A02`–`A14` before the width
  is fixed means redoing all of them.
- Invent surface to look complete: a phantom "done" step, a spinner over nothing.

## Where it stands

Not in this file: a status snapshot is a reading, not a rule, and it goes stale within minutes while
the tree is moving. Run `python scripts/gate.py --level pre-commit` (seconds) for the verdict now;
dated readings belong in the decision ledger. The install source is still the external blocker.

## Use

To answer "what now", walk the table from 1 and take the first unmet item. Jumping ahead needs the
cost stated out loud.
