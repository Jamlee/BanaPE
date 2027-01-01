# AGENTS.md

Rules for anything working in this workspace. Facts only: what exists, where it lives, how to prove a
change works.

## 1. Shape of the workspace

The workspace root is a virtual manifest with two members: `app/`, the shipped `banape` binary with the
11 screens, and `core/`, the engine it depends on by path. The design sources and the decision ledger
are in `design/`. `include_str!` resolves next to the source file, so `app/assets/` holds the
member's own copies and is the only asset tree: no other `assets/` directory under a workspace member
may exist, since nothing else is reachable from the binary. `design/gpui/assets/` sits outside every
member and is the rendering scripts' fixture, so it is not a second tree. The root `assets/` copy was
byte-identical duplication kept for the retired `banape-gpui` package; it left the tree with that
package, and a second tree reappearing under a member is a gate failure (`M13`, `M25`).

`A:\code\BanaPE-core` and `A:\code\BanaPE-design` are archives: the single source for code and for the
ledger is this repository.

## 2. Commands

`cargo` is the only build entry point; there is no npm, Vite or Tauri CLI.

Run every command with this directory as the working directory. The toolchain file pins by working
directory, so `cargo` started from anywhere else picks the default toolchain and `gpui-macros` fails
with `E0658`.

| What | Command |
|-|-|
| Build everything | `cargo build --workspace` |
| Test everything | `cargo test --workspace` |
| Engine tests | `cargo test` in `A:\code\BanaPE-gpui\core` |
| Gate, fast | `python scripts/gate.py --level pre-commit` |
| Gate, before pushing | `python scripts/gate.py --level pre-push --fail-on-skip` |

`gpui 0.3.0` needs `trim_prefix_suffix` through `gpui-macros`, unstable on stable 1.99.0. The workspace
`rust-toolchain.toml` pins `nightly-2026-11-03`; a member file with another channel is a gate failure,
because it silently overrides the pin for everything under it.

## 3. Constraints that are not obvious

1. Register the bundled font subsets with `cx.text_system().add_fonts(..)` before the window opens; the
   app must never depend on an installed font. Only TTF/OTF bytes work, never woff2.
2. One file per family and weight. Four statics of one family are fine; a variable font and a static
   instance claiming the same weight are not — DirectWrite picks one arbitrarily.
3. Cut font subsets only after every string is final: data first, fonts second, rebuild third.
4. Engine events arrive on the engine's own thread. The UI drains them through the queue and a
   foreground pump (`core_bridge.rs`, `app.rs`) and must not touch UI state from the callback thread.
5. Locale resolution is `BANAPE_LOCALE` → saved choice → the first supported entry of the Windows
   display-language list → `en`. The saved choice is the `language` field of
   `%APPDATA%\BanaPE\prefs.json` (`null` means follow the system); `config.json` in the working
   directory is not read for it (M6).
6. Patch definitions are TOML in `core/patches/`; the engine reads `BANAPE_PATCHES_DIR`
   first, then its own copy. The two must not drift.
7. Scratch files go to `A:\tmp\`. Never the `C:` drive. `target/` stays git-ignored.

## 4. Delivering a change

1. `python scripts/gate.py --level pre-push --fail-on-skip` must exit `0`, and that command plus its
   exit code go into the hand-off note.
2. A skip is not a pass; the gate returns `2` when something could not be proven.
3. A failing check is fixed in the code. Do not narrow the check, do not hide it with `--only`, do not
   call it a false positive.
4. New rules start in `docs/gate-baseline.md`, then `scripts/gate.py`, then the workflow. A defect that
   got through adds a row to `docs/mistakes.md` and names the check that now catches it.
5. A decision lands in two places: the entry in `design/decisions.md`, and one line in
   `.agents/skills/banape-decisions/lessons.md` — `date · entry · what happened · rule now in force`.
   Write both before the next change, not at the end of the day. The lesson carries the rule, not the
   story. `decision ledger` checks that the skill, the lesson lines, the ledger and this file's pointer
   are all still there.

## 5. Commits

English, imperative, `scope: summary`, no trailing period. Scopes in use: `ui`, `engine`, `patches`,
`gpui`, `gate`, `docs`, `build`. Commits stay local until the owner asks for a push; the repository
has no remote yet.

## 6. Docs

`README.md` (English) and everything under `docs/`. Docs state facts and rules, not how they were
discovered. Machine-specific paths and credentials belong in `AGENTS.local.md`, which `.gitignore`
covers.

`.agents/skills/` holds project rules for agents (`.claude/skills` is a junction to it, git-ignored).
Four answer "what should I do": `banape-decisions` (who decides what, when the owner must be asked,
and the lesson ledger `lessons.md`), `design-principles` (which option wins here — required reading
before a decision, not only a layout one), `project-goals` (what to do next and how it is measured),
`empirical-research` (how to test an assumption before building on it).
