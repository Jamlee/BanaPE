# BanaPE GPUI workspace

The Windows build tool BanaPE, rebuilt on GPUI 0.3.0. The workspace root is a virtual manifest with two
members: the desktop application in `app/` and the build engine in `core/`. `design/` holds the design
sources and the decision ledger.

## 1. Members

| Path | Package | What it is |
|-|-|-|
| `app/`, `app/assets/` | `banape` 0.1.0 | the shipped interface: 11 screens (`view.rs`, `app.rs`), the 87-component catalogue (`data/`), glyph outlines, bundled font subsets |
| `core` | `banape-core` | engine: WIM pipeline, patch definitions, self-check, UI API |
| `design` | — | `gpui/` sources (`SPEC.md`, tokens, templates, the shipped v15 shots), `decisions.md`, the design-side `gate-baseline.md` |

`app/assets/` is the only asset tree: `include_str!` and `include_bytes!` resolve next to the source
file, so the data sits beside the code that embeds it, and a second copy anywhere in the repository is
a gate failure.

## 2. Requirements

- Windows 10/11 x64
- Rust: `rust-toolchain.toml` pins `nightly-2026-11-03` (needed because `gpui-macros` uses
  `trim_prefix_suffix`, unstable on stable 1.99.0)
- Windows ADK, only for builds that need it

## 3. Build

```bash
cargo build --workspace
cargo test  --workspace
```

Output goes to `target/`, which is git-ignored. To keep it off this disk, set
`CARGO_TARGET_DIR=A:\tmp\banape-gpui-target`. Nothing builds into `C:`.

## 4. Gate

```bash
python scripts/gate.py --level pre-commit     # seconds
python scripts/gate.py --level pre-push       # minutes
python scripts/gate.py --level pre-release    # hours, needs human sign-off
```

`docs/gate-baseline.md` lists the checks per tier, `docs/mistakes.md` records the defects those checks
exist for, `docs/acceptance.md` carries the manual sign-off. Exit codes: `0` pass, `1` fail, `2` pass
with skips — a skip is never a pass.

`.github/workflows/gate.yml` and `release.yml` wrap that same entry for CI. This directory is a git
repository as of 2027-01-01; the workflows stay inert until a remote is configured.

## 5. Layout

```
BanaPE-gpui/
├── Cargo.toml / Cargo.lock / rust-toolchain.toml   # workspace manifest (virtual), lock, toolchain pin
├── app/                    # the shipped binary `banape`
│   ├── src/main.rs         # window, font registration, locale, engine pump
│   ├── src/app.rs          # wizard state machine, engine bridge
│   ├── src/view.rs         # 11 screens
│   ├── src/data/           # component catalogue, glyph outlines
│   └── assets/             # the only asset tree: components.json, icons.json, i18n/, captions, fonts/
├── scripts/gate.py         # the only test and quality entry point
├── docs/                   # gate baseline, mistakes, acceptance
├── .agents/skills/         # project rules for agents, versioned with the code
└── .github/workflows/      # gate and release pipelines
```

`.claude/skills/` is a Windows junction to `.agents/skills/`, so it is git-ignored rather than
committed twice; recreate it on a fresh clone with
`cmd /c mklink /J .claude\skills .agents\skills`.

## 6. Components

87 components in 9 categories. `app/src/data/catalog.rs` holds the catalogue as Rust data, and
`app/assets/components.json` keeps the exported source it was written from.

| Category | ID | Count |
|-|-|-|
| Configures | `configures` | 10 |
| ADK options | `adk_ocs` | 6 |
| Shell | `components_shell` | 5 |
| Network | `components_network` | 5 |
| Audio | `components_audio` | 2 |
| System | `components_system` | 40 |
| Drivers | `drivers` | 1 |
| Applications | `apps` | 8 |
| PE material | `pematerial` | 10 |

## 7. Docs

- `AGENTS.md` — build, gate and commit rules for agents
- `docs/gate-baseline.md` — what each gate tier checks
- `docs/mistakes.md` — defects and the checks that now catch them
- `docs/acceptance.md` — manual items per released version

## 8. License

MIT
