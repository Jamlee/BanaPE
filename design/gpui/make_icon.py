"""Render the BanaPE app icon from the design tokens.

The icon is the porcelain seal from the title bar: a flat cobalt rounded square
with a white serif B, no gradient, no glow, no shadow (Cobalt Porcelain v8).
Geometry is derived from the 26 px in-app mark (radius 7 / size 26) so the ICO
and the title bar read as the same object.

Outputs (relative to this file):
  assets/brand/app-icon-1024.png        master, transparent corners
  assets/brand/png/app-icon-<size>.png  one PNG per size Windows asks for
  assets/brand/banape.ico              multi-size ICO (16..256)

Run: py -3 make_icon.py
"""

from __future__ import annotations

import pathlib

from PIL import Image, ImageDraw, ImageFont

HERE = pathlib.Path(__file__).resolve().parent
OUT = HERE / "assets" / "brand"
FONT_SERIF = pathlib.Path(r"A:\code\BanaPE-gpui\app\assets\fonts\BanaPE-NotoSerifSC-VF.ttf")

# tokens.rs: ACCENT / ON_ACCENT
COBALT = (0x23, 0x50, 0xC8, 255)
WHITE = (0xFF, 0xFF, 0xFF, 255)

# Title bar mark: 26 px box, radius 7 -> 0.269 of the box. Icon keeps the ratio.
RADIUS_RATIO = 7.0 / 26.0
# Ink height of the B, as a share of the square. Icons need more air around the
# letter than the 26 px title bar mark has.
GLYPH_RATIO = 0.47
# Same two ratios for 16 / 20 / 24 px: less rounding, larger letter.
SMALL_RADIUS_RATIO = 0.16
SMALL_GLYPH_RATIO = 0.66
# Noto Serif SC at wght 900 draws "B" ink at 0.743 of the font size.
INK_PER_PT = 0.747

SIZES = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
MASTER = 1024


def load_serif(size: int) -> ImageFont.FreeTypeFont:
    font = ImageFont.truetype(str(FONT_SERIF), size)
    try:
        font.set_variation_by_axes([900])  # single wght axis (200..900), default 200
    except Exception:
        pass  # static instance: the file already carries its own weight
    return font


def render(size: int) -> Image.Image:
    """Draw one square icon at `size` px with supersampling for clean edges."""
    scale = 4 if size <= 128 else 2
    box = size * scale
    img = Image.new("RGBA", (box, box), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)

    # Taskbar and tree-view sizes cannot carry the airy layout: the corners get
    # tighter and the letter bigger, otherwise the B turns to mush at 16 px.
    small = size <= 24
    radius = round(box * (SMALL_RADIUS_RATIO if small else RADIUS_RATIO))
    draw.rounded_rectangle((0, 0, box - 1, box - 1), radius=radius, fill=COBALT)

    glyph = SMALL_GLYPH_RATIO if small else GLYPH_RATIO
    font = load_serif(round(box * glyph / INK_PER_PT))
    # Optical centre: centre the ink of the B, not its advance box.
    left, top, right, bottom = draw.textbbox((0, 0), "B", font=font)
    x = (box - (right - left)) / 2 - left
    y = (box - (bottom - top)) / 2 - top
    draw.text((x, y), "B", font=font, fill=WHITE)

    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    (OUT / "png").mkdir(parents=True, exist_ok=True)
    master = render(MASTER)
    master.save(OUT / "app-icon-1024.png", optimize=True)

    frames = []
    for size in SIZES:
        icon = render(size)
        icon.save(OUT / "png" / f"app-icon-{size}.png", optimize=True)
        frames.append(icon)

    frames.sort(key=lambda im: im.size[0])
    frames[-1].save(
        OUT / "banape.ico",
        format="ICO",
        sizes=[(im.size[0], im.size[1]) for im in frames],
        append_images=frames[:-1],
    )
    print("wrote", OUT / "app-icon-1024.png")
    print("wrote", OUT / "banape.ico", "with", ", ".join(str(s) for s in SIZES))


if __name__ == "__main__":
    main()
