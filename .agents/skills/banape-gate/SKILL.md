---
name: banape-gate
description: Run and read the BanaPE quality gate. Use before claiming that a change works, is ready to commit, or is ready to release, and whenever a gate check turns red.
---

# BanaPE gate

## Entry

- One entry: `python scripts/gate.py --level pre-commit|pre-push|pre-release`. Do not write a second
  set of checks next to it.
- Exit codes: `0` pass, `1` fail, `2` pass with skips. `2` is not a pass.
- `--fail-on-skip` turns a skip into a failure. The pipeline always passes it.
- The rules behind every check are in `docs/gate-baseline.md`; the section number is printed next to
  each check name.

## Which tier

- `pre-commit`: seconds. Toolchain, fmt, `check --locked`, dependencies, tokens, i18n, docs, build
  output, lockfile.
- `pre-push`: minutes. Adds build, clippy, tests, fonts, glyphs, the `gpui` pin.
- `pre-release`: hours. Adds the release profile, the pixel baseline and the manual sign-off.

## Rules

- A claim of "it passes" carries the command and the exit code. No exit code, no result.
- Build output goes to `target/` at the workspace root (git-ignored) or `A:\tmp\`; never the `C:`
  drive.
- A red check is fixed in the code. Lowering the check, or hiding it with `--only`, is not a fix.
- Reports are the gate's `--json-out` document or native `cargo test` output. No hand-written HTML.
- Read the section number in `docs/gate-baseline.md` before changing anything near a failing check.
- A check that enforces a rule about decisions reads that rule from `banape-decisions`; the
  procedure and the lesson line live there, not here.
- The gate is workspace-scoped: `--workspace` for every cargo call, the source root (`app/src/`) and
  the one asset root (`app/assets/`) are scanned. A check that looks at one half calls the other
  half a pass.
