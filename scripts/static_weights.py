#!/usr/bin/env python3
"""Freeze the static weight instances (500 / 600 / 700) from the bundled subset variable fonts.

Fallback for text backends that do not drive the `wght` axis: each family is cut into
three static TTFs whose OS/2 usWeightClass and name table match the weight, so the
backend's ordinary weight matching picks the right file.

Usage (fonttools on PYTHONPATH):

    python scripts/static_weights.py

Reads `app/assets/fonts/BanaPE-*-VF.ttf` (cut first by `scripts/subset_fonts.py`), writes
`app/assets/fonts/static/BanaPE-<role>-<weight>.ttf`.

The saved files carry the moment they were written in `head.modified` (fontTools stamps it
on save), so two runs on the same inputs differ in that table's 8 bytes and in
`checkSumAdjustment`, never in the glyph data.
"""

from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

ROOT = Path(__file__).resolve().parent.parent
WEIGHTS = {500: "Medium", 600: "SemiBold", 700: "Bold"}

# role -> (variable font file, typographic family, PostScript name stem)
FAMILIES = {
    "NotoSerifSC": ("BanaPE-NotoSerifSC-VF.ttf", "Noto Serif SC", "NotoSerifSC"),
    "NotoSansSC": ("BanaPE-NotoSansSC-VF.ttf", "Noto Sans SC", "NotoSansSC"),
    "NotoSerifKR": ("BanaPE-NotoSerifKR-VF.ttf", "Noto Serif KR", "NotoSerifKR"),
    "NotoSansKR": ("BanaPE-NotoSansKR-VF.ttf", "Noto Sans KR", "NotoSansKR"),
}


def set_name(font: TTFont, name_id: int, text: str) -> None:
    font["name"].setName(text, name_id, 3, 1, 0x409)
    font["name"].setName(text, name_id, 1, 1, 0)


def drop_name(font: TTFont, name_id: int) -> None:
    font["name"].names = [n for n in font["name"].names if n.nameID != name_id]


def main() -> int:
    base = ROOT / "app" / "assets" / "fonts"
    out_dir = base / "static"
    out_dir.mkdir(exist_ok=True)

    ok = True
    for role, (src_name, family, ps_stem) in FAMILIES.items():
        src = base / src_name
        if not src.exists():
            print(f"{role}: missing {src}")
            ok = False
            continue
        for weight, style in WEIGHTS.items():
            font = TTFont(src)
            instance = instancer.instantiateVariableFont(
                font, {"wght": weight}, updateFontNames=False
            )
            # Legacy family = "<family> <style>" with Regular subfamily keeps older
            # matchers working; nameID 16/17 carry the typographic family so
            # DirectWrite groups all weights under one family.
            legacy_family = f"{family} {style}"
            ps_name = f"{ps_stem}-{style}"
            set_name(instance, 1, legacy_family)
            set_name(instance, 2, "Regular")
            set_name(instance, 3, f"{ps_name};subset")
            set_name(instance, 4, legacy_family)
            set_name(instance, 6, ps_name)
            set_name(instance, 16, family)
            set_name(instance, 17, style)
            drop_name(instance, 21)
            drop_name(instance, 22)
            set_name(instance, 25, ps_stem)

            os2 = instance["OS/2"]
            os2.usWeightClass = weight
            if weight == 700:
                os2.fsSelection = (os2.fsSelection & ~0x40) | 0x20  # BOLD, not REGULAR
                instance["head"].macStyle |= 0x1
            else:
                os2.fsSelection = (os2.fsSelection & ~0x20) | 0x40  # REGULAR, not BOLD
                instance["head"].macStyle &= ~0x1
            if "STAT" in instance:
                del instance["STAT"]

            out = out_dir / f"BanaPE-{role}-{weight}.ttf"
            instance.save(out)
            print(f"{role} {weight} {style} -> {out.name} ({out.stat().st_size // 1024} KB)")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
