#!/usr/bin/env python3
"""Subset Noto Serif SC / Noto Sans SC / Noto Serif KR / Noto Sans KR to the glyphs the
BanaPE UI actually uses, and write them into `app/assets/fonts/`.

GPUI registers fonts from TTF/OTF byte slices (`cx.text_system().add_fonts`), so the four
Noto variable fonts are trimmed here and embedded into the binary with `include_bytes!`.
The kept character set is the union of every character in the five locale JSON files
under `app/assets/i18n/`, every other asset JSON under `app/assets/` (three-state build
copy, the 87-leaf component catalog, icons), printable ASCII, a small set of
punctuation/symbols that the UI may render outside the locale tables (folio digits,
chapter captions, check marks), and every non-ASCII character found in the engine
sources and patch data under `CORE_DIR` (engine log lines and patch TOML names and
descriptions are rendered verbatim in the log pane / detail panel).

Korean (Hangul) is not part of the Simplified Chinese Noto fonts, so the Korean
companions (Noto Serif KR / Noto Sans KR, also OFL) are subset with the same text and
shipped as extra families; the UI picks the KR family for the `ko` locale.

The twelve static weight instances are cut from these four files afterwards by
`scripts/static_weights.py`; run this script first.

Requires fonttools (`pip install fonttools==4.69.1`, the version `scripts/gate.py` pins).

    python scripts/subset_fonts.py [SerifSC.ttf SansSC.ttf SerifKR.ttf SansKR.ttf]

SC defaults to the Noto variable fonts installed in `C:/Windows/Fonts`, KR to the OFL
downloads under `A:/tmp/fonts-dl` (google/fonts: ofl/notoserifkr, ofl/notosanskr).
Output goes to `app/assets/fonts/` in this repository.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

from fontTools import subset

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
ASSETS_DIR = ROOT / "app" / "assets"
I18N_DIR = ASSETS_DIR / "i18n"
OUT_DIR = ASSETS_DIR / "fonts"
# Engine crate whose string literals (build log lines) and patch TOML text reach the UI.
# It is a workspace member at `core/`; the is_dir guard below keeps the script usable on a
# checkout that does not carry it.
CORE_DIR = ROOT / "core"

DEFAULTS = {
    "serif": Path("C:/Windows/Fonts/NotoSerifSC-VF.ttf"),
    "sans": Path("C:/Windows/Fonts/NotoSansSC-VF.ttf"),
    "serif_kr": Path("A:/tmp/fonts-dl/NotoSerifKR-VF.ttf"),
    "sans_kr": Path("A:/tmp/fonts-dl/NotoSansKR-VF.ttf"),
}
OUTPUT_NAMES = {
    "serif": "BanaPE-NotoSerifSC-VF.ttf",
    "sans": "BanaPE-NotoSansSC-VF.ttf",
    "serif_kr": "BanaPE-NotoSerifKR-VF.ttf",
    "sans_kr": "BanaPE-NotoSansKR-VF.ttf",
}

# Printable ASCII plus typographic marks used by the mockups and captions.
EXTRA_CHARS = (
    "".join(chr(c) for c in range(0x20, 0x7F))
    + "·—–…“”‘’«»‹›、。，：；！？（）【】《》「」『』"
    + "✓✔✕✖×÷±°→←↑↓▲▼►◄•∙◦●○◆◇■□★☆№§"
    + "CHAPTER"
)


def add_json_chars(target: set[str], path: Path) -> None:
    data = json.loads(path.read_text(encoding="utf-8"))
    stack = [data]
    while stack:
        node = stack.pop()
        if isinstance(node, dict):
            for key, value in node.items():
                target.update(str(key))
                stack.append(value)
        elif isinstance(node, list):
            stack.extend(node)
        elif isinstance(node, str):
            target.update(node)


def collect_chars() -> str:
    chars = set(EXTRA_CHARS)
    for path in sorted(I18N_DIR.glob("*.json")):
        add_json_chars(chars, path)
    # Every other asset whose text the UI renders verbatim: catalog names and feature
    # bullets, the three-state build copy, icon labels.
    for path in sorted(ASSETS_DIR.glob("*.json")):
        add_json_chars(chars, path)
    if CORE_DIR.is_dir():
        # Over-inclusive on purpose: comments cost a few glyphs, a missing log glyph costs a tofu box.
        for pattern in ("src/**/*.rs", "patches/**/*.toml"):
            for path in CORE_DIR.glob(pattern):
                for ch in path.read_text(encoding="utf-8", errors="ignore"):
                    if ord(ch) > 0x7F:
                        chars.add(ch)
    else:
        # The engine checkout is the only input that is not inside this repository; a silent
        # skip would shrink the subset and change the bytes without anyone noticing.
        print(f"warning: engine sources not found at {CORE_DIR}; charset excludes engine strings")
    return "".join(sorted(chars))


def subset_font(source: Path, target: Path, text: str) -> tuple[int, int]:
    options = subset.Options()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.name_legacy = True
    options.name_languages = ["*"]
    options.notdef_glyph = True
    options.notdef_outline = True
    options.recommended_glyphs = True
    options.glyph_names = True
    options.symbol_cmap = True
    options.legacy_cmap = True
    options.drop_tables += [
        # Not needed on Windows/DirectWrite and saves tens of KB per font.
        "BASE",
        "DSIG",
        "EBDT",
        "EBLC",
        "EBSC",
        "SVG ",
        "VORG",
    ]
    font = subset.load_font(str(source), options)
    subsetter = subset.Subsetter(options)
    subsetter.populate(text=text)
    subsetter.subset(font)
    target.parent.mkdir(parents=True, exist_ok=True)
    subset.save_font(font, str(target), options)
    font.close()
    return target.stat().st_size, len(text)


def main() -> int:
    roles = ["serif", "sans", "serif_kr", "sans_kr"]
    sources = {
        role: Path(sys.argv[i + 1]) if len(sys.argv) > i + 1 else DEFAULTS[role]
        for i, role in enumerate(roles)
    }

    text = collect_chars()
    print(f"charset: {len(text)} characters")

    ok = True
    for role, source in sources.items():
        if not source.is_file():
            print(f"missing source font for {role}: {source}")
            ok = False
            continue
        target = OUT_DIR / OUTPUT_NAMES[role]
        size, count = subset_font(source, target, text)
        print(f"{role}: {source.name} -> {target.relative_to(ROOT)} ({size / 1024:.0f} KB, {count} chars)")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
