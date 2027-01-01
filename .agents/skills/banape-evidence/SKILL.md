---
name: banape-evidence
description: How to report a result in this repository. Use before writing "passes", "fixed", "ready to release", or when correcting an earlier claim.
---

# Evidence

## One claim, one command

- Run it, then quote it: `cargo build`, `cargo test`, `python scripts/gate.py --level ...`, with the
  exit code.
- What cannot be run is written as "not verified" plus the reason. Never "should be fine".
- Correcting an earlier claim says so explicitly and brings new evidence. That is what M1 looks like
  after the fact.
- Timing out is a result: bound the timeout, report the exit code, do not sit for minutes and then
  call it a hang.

## Never

- Call a skip a pass.
- Replace test-framework output with a hand-written HTML report.
- Commit, push, or edit another agent's crate unless asked.
- Touch two agents' worth of the same destructive operation: one directory, one executing agent (M10).
