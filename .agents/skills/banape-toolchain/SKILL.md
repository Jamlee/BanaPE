---
name: banape-toolchain
description: Rust toolchain and gpui version rules for the BanaPE app. Use when editing Cargo.toml or rust-toolchain.toml, upgrading gpui, or when someone says another channel or version also compiles.
---

# Toolchain

## Rules

- `rust-toolchain.toml` at the workspace root pins a dated nightly: `channel = "nightly-YYYY-MM-DD"`.
  A bare `nightly` or `stable` is a defect, because the channel moves without a commit.
- The workspace root is the only toolchain file. A member that ships its own overrides the pin for
  everything under it, so a second file is allowed only when it carries the identical channel, and the
  gate fails when the two disagree.
- `gpui` and `gpui_platform` are pinned exactly: `=0.3.0`. A caret range re-resolves on the next
  `cargo update`.
- `Cargo.lock` at the workspace root is committed. `--locked` in every gate command proves it stayed current.
- Changing the channel or the `gpui` version is its own commit, updates `docs/gate-baseline.md`
  section 1, and states on which machines it was built.

## Symptoms

- `E0658` mentioning `trim_prefix_suffix`: the channel is too old or fell back to stable;
  `gpui-macros` uses an unstable API.
- `gpui` resolving to `0.3.x` instead of `0.3.0`: the `=` is missing.

## Speaking rule

A statement that something compiles needs a real build and its exit code. Inferring it from a
version number is how M1 in `docs/mistakes.md` happened.
