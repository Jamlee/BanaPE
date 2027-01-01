---
name: empirical-research
description: How to test an idea before building it. Use before starting work that rests on an assumption nobody has run yet.
---

# Empirical research

## One line

Spend one real execution on the assumption that would otherwise void the whole plan, then decide.

## Three steps

1. Name the biggest assumption: which one, if wrong, makes the rest worthless?
2. Hit it with the smallest action that can fail: one compile, one window, one unit test, one
   measurement, one real file read.
3. Write the result down at once, failures included, in the project's decision record.

## Cases that produced this

| Assumption | Smallest action | What it changed |
|-|-|-|
| gpui 0.3.0 compiles on this machine | one `cargo build` on stable 1.99 | E0658; the toolchain pin `nightly-2026-11-03` came before any UI work |
| The v14 empty card is about 840 wide | PIL row scan of `1-empty.png` | measured 628; the guess would have shifted every baseline entry |
| Each locale holds 392 string leaves | leaf count over the five JSON files | really 398 = 376 interface keys + 11 steps × 2 at that moment (401 after the three source-missing keys, more whenever copy is added); 392 was a miscount, two seats edited docs on it. The count is computed from the copy in `app/src/i18n.rs` and never written down, because a pinned literal is only correct until the next key |
| Where the CRLF in `en.json` came from | count `\r\n`, normalize, compare hashes | `build_steps.py` used `write_text`, which translates on Windows; fixed with `newline="\n"` |

## When skipping is allowed

All three must hold, otherwise verify first:

- the change is reversible and costs under half an hour;
- verification costs more than the risk (wording, comments, docs);
- an existing check of the same shape already covers it.

## Never

- Answer with "should be fine".
- Quote a remembered number as a measurement. 392 versus 398 is exactly that mistake.
- Present reasoning as a run. Say what was executed.
- Retry a failed check under another name instead of recording why it failed.

## Use

Before writing "I verified", be able to give the command, its exit code, and the raw output. Without
those three it was not verified. Reporting rules live in `banape-evidence`.
