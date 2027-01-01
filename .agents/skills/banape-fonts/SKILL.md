---
name: banape-fonts
description: Bundled font subsets, glyph coverage and the order for re-cutting fonts. Use when changing copy, component data or engine log text, when the interface shows empty boxes, or when adding a font file.
---

# Bundled fonts

## Order — there is only one

1. Finalise every string that reaches the screen: `app/assets/i18n/*.json`, `app/assets/icons.json`,
   `app/assets/build-steps-three-state.json`, the catalogue in `app/src/data/catalog.rs`, the rest of
   `src/**/*.rs` and `app/src/**/*.rs`, and the engine crate's literals.
2. Then run the subset tools from the repository root: `python scripts/subset_fonts.py`, then
   `python scripts/static_weights.py` (fonttools `4.69.1`; inputs, outputs and the static-instance
   caveat are in `docs/fonts.md`).
3. Then rebuild: `include_bytes!` bakes the bytes, so an old binary keeps the old subset.

Cutting fonts before the data is written loses every character added later — that is M3.

## Rules

- Coverage is the union of every bundled cmap: `zh-CN`/`ja`/`en`/`ru` use the SC subsets, `ko` needs
  the KR subsets with SC behind them as fallback.
- No emoji and no private-use symbols in shipped text. `✅ ❌ ✗ − ⌄` are in none of the subsets; draw
  status from `level` instead of from a character.
- Font files are `.ttf` or `.otf`. `add_fonts` does not take woff2.
- Resolve families through nameID 16; nameID 1 carries `Thin` / `ExtraLight` suffixes for the
  variable fonts and must not be used as the family name.
- One file per family and weight. Four statics of one family at 400/500/600/700 are normal; a
  variable font and a static instance that both claim weight 400 collide, and DirectWrite then picks
  one arbitrarily, so the weight asked for may not be the weight drawn.

## Guard

`check_fonts` and `check_glyphs` in `scripts/gate.py`. When either is red there really is a missing
glyph or an ambiguous family; it is not a false positive.
